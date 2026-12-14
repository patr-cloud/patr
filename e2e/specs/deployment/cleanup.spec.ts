import { test, expect, createUserWithWorkspace, RunnerHandle } from '@/prelude';
import type { DockerVersion } from '@/prelude';
import { seedMachineType } from '@/helpers/db';
import { createContainerRepo, pushImageToPatrRegistry } from '@/helpers/registry';
import { waitFor } from '@/helpers/process';
import {
	createDeploymentAPI,
	deleteDeploymentAPI,
	getDeploymentInfoAPI,
	updateDeploymentAPI,
} from '@/helpers/deployment-api';
import { waitForDeploymentStatus } from '@/helpers/deployment';

// What a real docker runner leaves behind on its host. Swarm configs are
// immutable, so a changed config mount is a new config and the old one has to
// be removed; a deleted deployment has to take its service, configs and volumes
// with it. Everything the runner makes for a deployment is labelled
// `patr.owner=deployment/{id}`, which is what these list by.

function dockerVersionOf(testInfo: {
	project: { metadata: { dockerVersion?: string } };
}): DockerVersion {
	return (testInfo.project.metadata.dockerVersion ?? '26') as DockerVersion;
}

test.beforeAll(async () => {
	await seedMachineType();
});

test.describe('deployment > cleanup @docker', () => {
	test('changing a config mount leaves only the new config on the host', async ({
		api,
	}, testInfo) => {
		test.setTimeout(360_000);
		await using user = await createUserWithWorkspace(api);
		await using runner = await RunnerHandle.connect({
			api,
			user,
			workspaceId: user.workspaceId,
			dockerVersion: dockerVersionOf(testInfo),
		});

		// nginx:alpine has `cat`, to read the mounted file back.
		const repo = await createContainerRepo(api, user, user.workspaceId);
		await pushImageToPatrRegistry({
			dockerHost: runner.docker.dockerHost,
			workspaceId: user.workspaceId,
			repoName: repo.name,
			tag: 'latest',
			apiToken: runner.apiToken,
			sourceImage: 'nginx:alpine',
		});

		const mountPath = '/etc/e2e-config.txt';
		const before = `before-${crypto.randomUUID()}`;
		const after = `after-${crypto.randomUUID()}`;
		const dep = await createDeploymentAPI(api, user, user.workspaceId, {
			repositoryId: repo.id,
			runnerId: runner.runnerId,
			imageTag: 'latest',
			port: 80,
			deployOnCreate: true,
			configMounts: { [mountPath]: Buffer.from(before).toString('base64') },
		});
		await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'running', {
			timeoutMs: 180_000,
		});

		const owner = `deployment/${dep.id}`;
		const original = await runner.docker.listOwned('config', owner);
		expect(original).toHaveLength(1);
		expect(original[0]).toMatch(new RegExp(`^config-${dep.id}-0-[0-9a-f]{16}$`));

		// The update endpoint replaces the whole deployment, so send it back as it
		// is with only the mount's content changed.
		const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
		await updateDeploymentAPI(api, user, user.workspaceId, dep.id, {
			name: info.name,
			imageTag: info.imageTag,
			runner: info.runner,
			machineType: info.machineType,
			deployOnPush: info.deployOnPush,
			minHorizontalScale: info.minHorizontalScale,
			maxHorizontalScale: info.maxHorizontalScale,
			ports: info.ports,
			configMounts: { [mountPath]: Buffer.from(after).toString('base64') },
		});

		// The new content reaches the container.
		await waitFor(
			async () =>
				(await runner.docker.readDeploymentFile(dep.id, mountPath)).trim() === after,
			{ timeoutMs: 120_000, intervalMs: 2000, label: 'new config mount content served' },
		);

		// The old config goes once the old task has let go of it, leaving the
		// mount's one new config.
		let configs: string[] = [];
		await waitFor(
			async () => {
				configs = await runner.docker.listOwned('config', owner);
				return configs.length === 1 && configs[0] !== original[0];
			},
			{ timeoutMs: 120_000, intervalMs: 2000, label: 'old config removed' },
		).catch(() => {});
		expect(configs).toHaveLength(1);
		expect(configs[0]).not.toBe(original[0]);
		expect(configs[0]).toMatch(new RegExp(`^config-${dep.id}-0-[0-9a-f]{16}$`));

		expect(
			await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'running', {
				timeoutMs: 120_000,
			}),
		).toBe('running');
	});

	test('deleting a deployment removes its service, config and volume from the host', async ({
		api,
	}, testInfo) => {
		test.setTimeout(360_000);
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
			configMounts: { '/etc/e2e-config.txt': Buffer.from('e2e').toString('base64') },
			volumes: { '/data': {} },
		});
		await waitForDeploymentStatus(api, user, user.workspaceId, dep.id, 'running', {
			timeoutMs: 180_000,
		});

		// All three exist, and are found by the owner label.
		const owner = `deployment/${dep.id}`;
		expect(await runner.docker.listOwned('service', owner)).toEqual([`patr-${dep.id}`]);
		expect(await runner.docker.listOwned('config', owner)).toHaveLength(1);
		const volumes = await runner.docker.listOwned('volume', owner);
		expect(volumes).toHaveLength(1);
		expect(volumes[0]).toMatch(new RegExp(`^patr-${dep.id}-[0-9a-f]{16}$`));

		await deleteDeploymentAPI(api, user, user.workspaceId, dep.id);

		// The config and volume stay held until Swarm has reaped the stopped
		// task, so the runner comes back for them.
		let left: Record<string, string[]> = {};
		await waitFor(
			async () => {
				left = {
					service: await runner.docker.listOwned('service', owner),
					config: await runner.docker.listOwned('config', owner),
					volume: await runner.docker.listOwned('volume', owner),
				};
				return Object.values(left).every((names) => names.length === 0);
			},
			{ timeoutMs: 120_000, intervalMs: 2000, label: 'deployment objects removed' },
		).catch(() => {});
		expect(left).toEqual({ service: [], config: [], volume: [] });
	});
});
