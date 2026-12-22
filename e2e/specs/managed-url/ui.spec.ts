import { test, expect, newContext, createUserWithWorkspace, loginAs } from '@/prelude';
import type { ApiClient } from '@/prelude';
import { seedMachineType } from '@/helpers/db';
import { createContainerRepo } from '@/helpers/registry';
import { createRunnerAPI } from '@/helpers/runner-api';
import { createDeploymentAPI } from '@/helpers/deployment-api';
import {
	openDomainDetail,
	managedUrlRow,
	editManagedUrl,
	editManagedUrlForm,
	deleteManagedUrl,
} from '@/helpers/ui/domain';
import { holdRequests } from '@/helpers/ui/requests';
import { expectToast } from '@/helpers/ui/workspace';
import {
	createVerifiedDomain,
	createManagedUrlAPI,
	listManagedUrlsAPI,
	proxyDeploymentBody,
	randomSubdomain,
} from '@/helpers/managed-url-api';

// Managed URLs are managed from the domain detail page. The create form's
// target picker is a nested deployment dropdown without a stable selector, so
// creation stays API + @docker; the dashboard surfaces tested here are the
// display row, the edit form and the delete two-step. (ProxyUrl/Redirect/verify
// remain API-only.)

test.beforeAll(async () => {
	await seedMachineType();
});

async function setup(api: ApiClient) {
	const user = await createUserWithWorkspace(api);
	const domain = await createVerifiedDomain(api, user, user.workspaceId);
	const runner = await createRunnerAPI(api, user, user.workspaceId);
	const repo = await createContainerRepo(api, user, user.workspaceId);
	const dep = await createDeploymentAPI(api, user, user.workspaceId, {
		repositoryId: repo.id,
		runnerId: runner.id,
		port: 80,
	});
	return { user, domain, dep };
}

test.describe('managed-url > detail [UI]', () => {
	test('a managed URL is listed on the domain detail page', async ({ browser, api }) => {
		const { user, domain, dep } = await setup(api);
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
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDomainDetail(page, domain.id);
			// The row renders the full URL link, and a fresh URL is not yet active.
			await expect(page.getByText(`${sub}.${domain.domain}`, { exact: false })).toBeVisible({
				timeout: 15_000,
			});
		} finally {
			await context.close();
		}
	});

	test('a deployment URL links to its deployment, with no trailing slash', async ({
		browser,
		api,
	}) => {
		const { user, domain, dep } = await setup(api);
		const sub = randomSubdomain();
		// The API stores the root path as "/".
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
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDomainDetail(page, domain.id);
			await expect(
				page.getByRole('link', { name: `${sub}.${domain.domain}`, exact: true }),
			).toBeVisible({ timeout: 15_000 });
			await expect(
				page.getByRole('link', { name: `${dep.name}:80`, exact: true }),
			).toHaveAttribute('href', `/deployments/${dep.id}`);
		} finally {
			await context.close();
		}
	});

	test('delete a managed URL via the domain detail row (two-step)', async ({ browser, api }) => {
		const { user, domain, dep } = await setup(api);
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
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDomainDetail(page, domain.id);
			const url = `${sub}.${domain.domain}`;
			await deleteManagedUrl(page, url);
			await expectToast(page, /Managed URL deleted successfully/i);
			await expect(managedUrlRow(page, url)).toHaveCount(0, { timeout: 10_000 });
		} finally {
			await context.close();
		}
	});

	test('a managed URL the server refuses to delete stays usable', async ({ browser, api }) => {
		const { user, domain, dep } = await setup(api);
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
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDomainDetail(page, domain.id);
			const url = `${sub}.${domain.domain}`;
			const row = managedUrlRow(page, url);
			const deletes = await holdRequests(page, 'DELETE', /\/managed-url\//);

			// Nothing in the row can be used while it's being deleted.
			await deleteManagedUrl(page, url);
			await expect(row).toHaveAttribute('inert');

			deletes.fail();
			await expectToast(page, /Failed to delete managed URL/i);
			await expect(row).not.toHaveAttribute('inert');
			await row.getByRole('button', { name: 'Cancel', exact: true }).click();
			await editManagedUrl(page, url);
			await expect(editManagedUrlForm(page)).toBeVisible();
		} finally {
			await context.close();
		}
	});

	test('saving a new path closes the form and shows it in the row', async ({ browser, api }) => {
		const { user, domain, dep } = await setup(api);
		const sub = randomSubdomain();
		const { id } = await createManagedUrlAPI(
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
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDomainDetail(page, domain.id);
			const url = `${sub}.${domain.domain}`;
			await editManagedUrl(page, url);
			const form = editManagedUrlForm(page);
			await form.getByPlaceholder('Path').fill('/edited');
			await form.getByRole('button', { name: /^Update$/ }).click();
			await expectToast(page, /Managed URL updated successfully/i);
			await expect(form).toHaveCount(0);
			await expect(managedUrlRow(page, `${url}/edited`)).toBeVisible();
			const { urls } = await listManagedUrlsAPI(api, user, user.workspaceId);
			expect(urls.find((url) => url.id === id)?.path).toBe('/edited');
		} finally {
			await context.close();
		}
	});
});
