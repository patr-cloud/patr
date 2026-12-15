import {
	test,
	expect,
	newContext,
	createUserWithWorkspace,
	loginAs,
	RunnerHandle,
} from '@/prelude';
import type { ApiClient, DockerVersion, UserHandle } from '@/prelude';
import type { Browser } from '@playwright/test';
import { seedMachineType } from '@/helpers/db';
import { createContainerRepo, pushCommandImage } from '@/helpers/registry';
import { createDeploymentAPI, externalDeploymentBody } from '@/helpers/deployment-api';
import { waitForDeploymentStatus } from '@/helpers/deployment';
import { openDeploymentDetail, detailStatus } from '@/helpers/ui/deployment';

// The statuses a real docker runner reports for a deployment that can't run.
// The runner reads them off the swarm tasks of the deployment's service, so
// each test makes Docker itself fail in that way rather than seeding a status.
// The label the dashboard shows for each status is covered without a runner in
// status.spec.ts; here it is checked once more against the real thing.

function dockerVersionOf(testInfo: {
	project: { metadata: { dockerVersion?: string } };
}): DockerVersion {
	return (testInfo.project.metadata.dockerVersion ?? '26') as DockerVersion;
}

// Wait for the deployment to report `status`. When it never does, fail with
// the status it has and the swarm tasks the runner derived it from.
async function expectStatus(
	api: ApiClient,
	user: UserHandle & { workspaceId: string },
	runner: RunnerHandle,
	deploymentId: string,
	status: string,
): Promise<void> {
	try {
		await waitForDeploymentStatus(api, user, user.workspaceId, deploymentId, status, {
			timeoutMs: 180_000,
		});
	} catch {
		const info = await api.request<{ status: string }>(
			'GET',
			`/workspace/${user.workspaceId}/deployment/${deploymentId}`,
			{ token: user.accessToken, clientIp: user.clientIp },
		);
		const tasks = await runner.docker.deploymentTasks(deploymentId);
		throw new Error(
			`deployment never became ${status}; it is ${info.status}. Swarm tasks:\n${tasks}`,
		);
	}
}

async function expectDashboardStatus(
	browser: Browser,
	user: UserHandle & { workspaceId: string },
	deploymentId: string,
	label: string,
): Promise<void> {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId: user.workspaceId });
	const page = await context.newPage();
	try {
		await openDeploymentDetail(page, deploymentId);
		await expect(detailStatus(page, label)).toBeVisible({ timeout: 15_000 });
	} finally {
		await context.close();
	}
}

test.beforeAll(async () => {
	await seedMachineType();
});

test.describe('deployment > failure status @docker', () => {
	test('a deployment whose container exits non-zero right away reads Crashing', async ({
		api,
		browser,
	}, testInfo) => {
		test.setTimeout(420_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		const repo = await createContainerRepo(api, user, user.workspaceId);
		await pushCommandImage({
			dockerHost: runner.docker.dockerHost,
			workspaceId: user.workspaceId,
			repoName: repo.name,
			tag: 'latest',
			apiToken: runner.apiToken,
			command: 'exit 1',
		});

		const dep = await createDeploymentAPI(api, user, user.workspaceId, {
			repositoryId: repo.id,
			runnerId: runner.runnerId,
			imageTag: 'latest',
			port: 80,
			deployOnCreate: true,
		});

		await expectStatus(api, user, runner, dep.id, 'crashing');
		await expectDashboardStatus(browser, user, dep.id, 'Crashing');
	});

	test('a deployment whose image tag does not exist reads Image pull failed', async ({
		api,
		browser,
	}, testInfo) => {
		test.setTimeout(420_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		// The repository exists on docker.io, the tag does not.
		const created = await api.request<{ id: string }>(
			'POST',
			`/workspace/${user.workspaceId}/deployment`,
			{
				token: user.accessToken,
				clientIp: user.clientIp,
				body: externalDeploymentBody({
					runnerId: runner.runnerId,
					imageName: 'traefik/whoami',
					imageTag: `e2e-missing-${crypto.randomUUID().slice(0, 8)}`,
					deployOnCreate: true,
				}),
			},
		);

		await expectStatus(api, user, runner, created.id, 'imagePullFailed');
		await expectDashboardStatus(browser, user, created.id, 'Image pull failed');
	});

	test('a deployment whose image is built for another architecture reads Invalid architecture', async ({
		api,
		browser,
	}, testInfo) => {
		test.setTimeout(420_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		// docker.io/s390x/busybox is published for linux/s390x only, which neither
		// an amd64 nor an arm64 DinD host can run.
		const created = await api.request<{ id: string }>(
			'POST',
			`/workspace/${user.workspaceId}/deployment`,
			{
				token: user.accessToken,
				clientIp: user.clientIp,
				body: externalDeploymentBody({
					runnerId: runner.runnerId,
					imageName: 's390x/busybox',
					imageTag: 'latest',
					deployOnCreate: true,
				}),
			},
		);

		await expectStatus(api, user, runner, created.id, 'invalidArchitecture');
		await expectDashboardStatus(browser, user, created.id, 'Invalid architecture');
	});
});
