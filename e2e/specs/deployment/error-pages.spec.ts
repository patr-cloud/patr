import { test, expect, createUserWithWorkspace, RunnerHandle } from '@/prelude';
import type { DockerVersion } from '@/prelude';
import type { IngressResponse } from '@/helpers/dind';
import { seedMachineType } from '@/helpers/db';
import { createContainerRepo, pushCommandImage, pushImageToPatrRegistry } from '@/helpers/registry';
import { createDeploymentAPI, stopDeploymentAPI } from '@/helpers/deployment-api';
import { waitForDeploymentStatus, deploymentDefaultUrlHost } from '@/helpers/deployment';
import {
	createVerifiedDomain,
	createManagedUrlAPI,
	proxyDeploymentBody,
	randomSubdomain,
} from '@/helpers/managed-url-api';

// What a visitor gets from the runner's ingress when a deployment can't answer:
// Patr's own error pages, not Caddy's empty responses. The pages are shared
// with the Cloudflare worker (assets/error-pages), and the runner signs its
// copies with a "via runner {id}" line.

// Hit a deployment through the runner's Caddy ingress, retrying while the swarm
// mesh / Caddy reload settles. Returns the last response (or undefined).
async function hitUntil(
	runner: RunnerHandle,
	host: string,
	predicate: (res: IngressResponse) => boolean,
	attempts = 30,
): Promise<IngressResponse | undefined> {
	let res: IngressResponse | undefined;
	for (let i = 0; i < attempts; i++) {
		try {
			res = await runner.docker.hitIngress(host);
			if (predicate(res)) return res;
		} catch {
			res = undefined;
		}
		await new Promise((r) => setTimeout(r, 2000));
	}
	return res;
}

function dockerVersionOf(testInfo: {
	project: { metadata: { dockerVersion?: string } };
}): DockerVersion {
	return (testInfo.project.metadata.dockerVersion ?? '26') as DockerVersion;
}

test.beforeAll(async () => {
	await seedMachineType();
});

test.describe('deployment > error pages @docker', () => {
	test('the URLs of a stopped deployment answer 503 with the deployment stopped page', async ({
		api,
	}, testInfo) => {
		test.setTimeout(300_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		const repo = await createContainerRepo(api, user, user.workspaceId);
		await pushImageToPatrRegistry({
			dockerHost: runner.docker.dockerHost,
			workspaceId: user.workspaceId,
			repoName: repo.name,
			tag: 'latest',
			apiToken: runner.apiToken,
		});

		const dep = await createDeploymentAPI(api, user, user.workspaceId, {
			repositoryId: repo.id,
			runnerId: runner.runnerId,
			imageTag: 'latest',
			port: 80,
			deployOnCreate: true,
		});
		await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'running', {
			timeoutMs: 180_000,
		});

		const domain = await createVerifiedDomain(api, user, user.workspaceId);
		const sub = randomSubdomain();
		await createManagedUrlAPI(
			api,
			user,
			user.workspaceId,
			proxyDeploymentBody({
				domainId: domain.id,
				deploymentId: dep.id,
				port: 80,
				subDomain: sub,
			}),
		);
		const hosts = [deploymentDefaultUrlHost(dep.id, 80), `${sub}.${domain.domain}`];

		// Both URLs serve while it runs.
		for (const host of hosts) {
			expect((await hitUntil(runner, host, (r) => r.status === 200))?.status).toBe(200);
		}

		await stopDeploymentAPI(api, user, user.workspaceId, dep.id);
		await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'stopped', {
			timeoutMs: 120_000,
		});

		for (const host of hosts) {
			const res = await hitUntil(runner, host, (r) => r.status === 503);
			expect(res?.status).toBe(503);
			expect(res!.body).toContain('Deployment Stopped');
			expect(res!.body).toContain(`via runner ${runner.runnerId}`);
			expect(res!.body).not.toContain('::CLOUDFLARE_');
		}
	});

	test('a running deployment nothing listens on answers 502 with the connection error page', async ({
		api,
	}, testInfo) => {
		test.setTimeout(300_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		// The container stays up but never opens the port the deployment exposes.
		const repo = await createContainerRepo(api, user, user.workspaceId);
		await pushCommandImage({
			dockerHost: runner.docker.dockerHost,
			workspaceId: user.workspaceId,
			repoName: repo.name,
			tag: 'latest',
			apiToken: runner.apiToken,
			command: 'exec sleep 3600',
		});

		const dep = await createDeploymentAPI(api, user, user.workspaceId, {
			repositoryId: repo.id,
			runnerId: runner.runnerId,
			imageTag: 'latest',
			port: 80,
			deployOnCreate: true,
		});
		await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'running', {
			timeoutMs: 180_000,
		});

		const host = deploymentDefaultUrlHost(dep.id, 80);
		const res = await hitUntil(runner, host, (r) => r.status === 502);
		expect(res?.status).toBe(502);
		expect(res!.body).toContain('Connection Error');
		expect(res!.body).toContain(`via runner ${runner.runnerId}`);
		// The page's Cloudflare-only block is dropped, not served with its
		// placeholders unfilled.
		expect(res!.body).not.toContain('::CLOUDFLARE_');
	});
});
