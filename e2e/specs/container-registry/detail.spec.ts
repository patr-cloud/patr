import { test, expect, newContext, createUserWithWorkspace, loginAs } from '@/prelude';
import { createContainerRepo, randomRepoName } from '@/helpers/registry';
import {
	openRegistryDetail,
	pushInstructionsHeading,
	pushInstructionsToggle,
	openPushInstructions,
	imagesEmptyState,
	deleteRepoViaModal,
	deleteTrigger,
	pullCommandField,
	pullTagDropdown,
	noTagsAlert,
} from '@/helpers/ui/container-registry';
import { expectToast, expectUrl } from '@/helpers/ui/workspace';
import { REGISTRY_HOST } from '@/helpers/urls';

// get-info shape, anti-enum 401, and delete-already-deleted at the API layer
// live in the Rust API suite (api/tests/api/workspace/container_registry.rs).
// Here we cover only the dashboard surface.

async function withDetail(
	browser: import('@playwright/test').Browser,
	user: Awaited<ReturnType<typeof createUserWithWorkspace>>,
	id: string,
	tab: string | undefined,
	fn: (page: import('@playwright/test').Page) => Promise<void>,
): Promise<void> {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId: user.workspaceId });
	const page = await context.newPage();
	try {
		await openRegistryDetail(page, id, tab);
		await fn(page);
	} finally {
		await context.close();
	}
}

test.describe('container registry > detail [UI]', () => {
	test('Overview tab shows push instructions with the docker login command', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const name = randomRepoName();
		const repo = await createContainerRepo(api, user, user.workspaceId, name);
		await withDetail(browser, user, repo.id, undefined, async (page) => {
			// Fresh repo size renders as "0 B".
			await expect(page.locator('input[name="repository-size"]')).toHaveValue(/0\s*B/);
			// Push instructions live behind a collapsible, which starts expanded while
			// the repository has no tags. The login command targets the registry host
			// only (not the per-repo path).
			await expect(pushInstructionsHeading(page)).toBeVisible();
			await expect(
				page.getByText('docker login registry.patr.cloud -u patr').first(),
			).toBeVisible();
		});
	});

	test('an empty repository shows no pull command, says why, and opens the push steps', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		await withDetail(browser, user, repo.id, undefined, async (page) => {
			await expect(noTagsAlert(page)).toBeVisible();
			await expect(pullCommandField(page)).toHaveCount(0);
			await expect(pullTagDropdown(page)).toBeHidden();
			await expect(pushInstructionsHeading(page)).toBeVisible();
			// A click still collapses it.
			await openPushInstructions(page);
			await expect(pushInstructionsHeading(page)).toBeHidden();
		});
	});

	test('the tag picker loads more tags as it scrolls, and a tag from a later page can be picked', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		// 25 tags, newest first, so they don't fit on the picker's first page of
		// 20. Pushing 25 images would be slow, so the tag list is faked.
		const tags = Array.from({ length: 25 }, (_, i) => `t${String(25 - i).padStart(2, '0')}`);

		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await page.route(
				new RegExp(`/container-registry/${repo.id}/tag(\\?|$)`),
				async (route) => {
					const url = new URL(route.request().url());
					const pageNo = Number(url.searchParams.get('page') ?? 0);
					const count = Number(url.searchParams.get('count') ?? 20);
					const search = url.searchParams.get('search[tag]') ?? '';
					const matching = tags.filter((tag) => tag.includes(search));
					await route.fulfill({
						status: 200,
						contentType: 'application/json',
						headers: { 'x-total-count': String(matching.length) },
						body: JSON.stringify({
							tags: matching
								.slice(pageNo * count, (pageNo + 1) * count)
								.map((tag) => ({
									tag,
									digest: `sha256:${'0'.repeat(64)}`,
									lastUpdated: new Date().toISOString(),
								})),
						}),
					});
				},
			);
			await openRegistryDetail(page, repo.id);
			const imagePath = `${REGISTRY_HOST}/${user.workspaceId}/${repo.name}`;

			// The command defaults to the newest tag.
			await expect(pullCommandField(page)).toHaveText(`docker pull ${imagePath}:t25`);

			// The first page lists the 20 newest; the oldest isn't loaded yet.
			await pullTagDropdown(page).click();
			await expect(page.getByText('t06', { exact: true })).toBeVisible();
			await expect(page.getByText('t01', { exact: true })).toHaveCount(0);

			// Scrolling to the bottom of the list loads the next page.
			await page
				.getByText('t06', { exact: true })
				.locator('xpath=..')
				.evaluate((list) => list.scrollTo(0, list.scrollHeight));
			await page.getByText('t01', { exact: true }).click();
			await expect(pullCommandField(page)).toHaveText(`docker pull ${imagePath}:t01`);
		} finally {
			await context.close();
		}
	});

	test('an image opened to its platforms stays open when the list reloads', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		// Pushing a multi-platform image needs Docker, so the images are faked. A
		// newer one shows up on the second load, above the one that is open.
		const image = (digit: string, tags: string[], kind = 'index') => ({
			digest: `sha256:${digit.repeat(64)}`,
			size: 1024,
			kind,
			platforms: [{ os: 'linux', architecture: 'amd64' }],
			artifactType: null,
			created: new Date().toISOString(),
			tags,
		});
		const older = image('1', ['v1']);
		let loads = 0;

		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await page.route(
				new RegExp(`/container-registry/${repo.id}/manifest(/[^/]+)?$`),
				async (route) => {
					const isList = route.request().url().endsWith('/manifest');
					if (isList) loads++;
					const list = { manifests: loads > 1 ? [image('2', ['v2']), older] : [older] };
					const details = {
						...older,
						referencedManifests: [image('3', [], 'image')],
						layers: [],
					};
					await route.fulfill({
						status: 200,
						contentType: 'application/json',
						body: JSON.stringify(isList ? list : details),
					});
				},
			);
			await openRegistryDetail(page, repo.id, 'images');

			await page.getByRole('row').filter({ hasText: 'v1' }).click();
			const platform = page.getByRole('button', { name: /linux\/amd64/ });
			await expect(platform).toBeVisible();
			// Opening an image mustn't go to its page: that's what the platform is for.
			await expectUrl(page, /\?tab=images$/);

			await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
			await expect(page.getByText('v2', { exact: true })).toBeVisible();
			await expect(platform).toBeVisible();
		} finally {
			await context.close();
		}
	});

	test('?tab=images shows the empty "No images yet" state', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		await withDetail(browser, user, repo.id, 'images', async (page) => {
			await expect(imagesEmptyState(page)).toBeVisible();
		});
	});

	test('?tab=garbage falls back to the Overview tab', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		await withDetail(browser, user, repo.id, 'garbage', async (page) => {
			// Overview shows the push-instructions collapsible; the Images tab's empty
			// state must not be present.
			await expect(pushInstructionsToggle(page)).toBeVisible();
			await expect(imagesEmptyState(page)).toBeHidden();
		});
	});

	test('delete via modal: success toast, redirect to list, row gone', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const name = randomRepoName();
		const repo = await createContainerRepo(api, user, user.workspaceId, name);
		await withDetail(browser, user, repo.id, undefined, async (page) => {
			await deleteRepoViaModal(page, name);
			await expectToast(page, /Repository deleted successfully/i);
			await expectUrl(page, /\/container-registry$/, { timeout: 10_000 });
			await expect(page.getByText(name, { exact: true })).toBeHidden();
		});
	});

	test('delete confirm stays disabled until the name matches exactly', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const name = randomRepoName();
		const repo = await createContainerRepo(api, user, user.workspaceId, name);
		await withDetail(browser, user, repo.id, undefined, async (page) => {
			await deleteTrigger(page).first().click();
			await page.getByText('Do You Really Want to Delete This Repository?').waitFor();
			const confirm = page.locator('button[type="submit"]', { hasText: /^Delete/ });
			await expect(confirm).toBeDisabled();
			await page.locator('input[type="text"]').last().fill('wrong-name');
			await expect(confirm).toBeDisabled();
			await page.locator('input[type="text"]').last().fill(name);
			await expect(confirm).toBeEnabled();
		});
	});
});
