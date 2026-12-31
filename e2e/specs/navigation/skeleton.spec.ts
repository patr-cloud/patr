import {
	test,
	expect,
	newContext,
	createApiTokenAPI,
	createRoleAPI,
	createUserWithWorkspace,
	getPermissionId,
	loginAs,
} from '@/prelude';
import type { ApiClient, UserHandle } from '@/prelude';
import { seedMachineType } from '@/helpers/db';
import { createDeploymentAPI } from '@/helpers/deployment-api';
import { addDomainAPI } from '@/helpers/domain-api';
import { createManagedUrlAPI, createVerifiedDomain } from '@/helpers/managed-url-api';
import { createContainerRepo, pushTinyImage } from '@/helpers/registry';
import { createRunnerAPI } from '@/helpers/runner-api';
import { createSecretAPI, randomSecretName } from '@/helpers/secret-api';
import { createServiceAccountAPI } from '@/helpers/service-account-api';
import { holdRequests } from '@/helpers/ui/requests';

// A list that's loading shows grey rows, which turn into the real ones. Nothing
// may move when they do, so each list has to be as tall as the skeleton that
// describes it (frontend/src/components/list-skeleton.tsx).

type Page = import('@playwright/test').Page;
type Browser = import('@playwright/test').Browser;
type Owner = UserHandle & { workspaceId: string };

const SCREENS = {
	desktop: { width: 1280, height: 900 },
	phone: { width: 390, height: 844 },
};

async function withPage(
	browser: Browser,
	user: Owner,
	viewport: { width: number; height: number },
	fn: (page: Page) => Promise<void>,
): Promise<void> {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId: user.workspaceId });
	const page = await context.newPage();
	await page.setViewportSize(viewport);
	try {
		await fn(page);
	} finally {
		await context.close();
	}
}

/** Two of everything that has a list, so that the space between rows counts too. */
async function seedLists(api: ApiClient, user: Owner) {
	const ws = user.workspaceId;
	await seedMachineType();
	const viewDeployments = await getPermissionId(
		api,
		user.accessToken,
		ws,
		user.clientIp,
		'deployment::view',
	);
	const runner = await createRunnerAPI(api, user, ws);
	await createRunnerAPI(api, user, ws);
	const repo = await createContainerRepo(api, user, ws);
	await createContainerRepo(api, user, ws);
	const { token } = await createApiTokenAPI(api, user, { superAdminOf: [ws] });
	await createApiTokenAPI(api, user, { superAdminOf: [ws] });
	const domain = await createVerifiedDomain(api, user, ws);
	await addDomainAPI(api, user, ws);
	for (const name of ['first', 'second']) {
		await createDeploymentAPI(api, user, ws, { repositoryId: repo.id, runnerId: runner.id });
		await pushTinyImage({ apiToken: token, workspaceId: ws, repoName: repo.name, tag: name });
		await createSecretAPI(api, user, ws, randomSecretName(), 'value');
		await createServiceAccountAPI(api, user, ws, { name, roles: [] });
		await createRoleAPI(api, user, ws, { name, permissions: [viewDeployments] });
		await createManagedUrlAPI(api, user, ws, {
			subDomain: name,
			domainId: domain.id,
			path: '/',
			type: 'redirect',
			url: 'example.com',
			permanentRedirect: false,
			httpOnly: false,
		});
	}
	return { runner, repo, domain };
}
type Seeded = Awaited<ReturnType<typeof seedLists>>;

/** Every list with a skeleton: its page, the request it waits for, and what its skeleton says. */
const LISTS: { path: (s: Seeded) => string; request: RegExp; label: string }[] = [
	{ path: () => '/runners', request: /\/runner(\?|$)/, label: 'Loading runners...' },
	{
		path: ({ runner }) => `/runners/${runner.id}?tab=deployments`,
		request: /\/deployment\?search/,
		label: 'Loading deployments...',
	},
	{
		path: () => '/container-registry',
		request: /\/container-registry(\?|$)/,
		label: 'Loading repositories...',
	},
	{
		path: ({ repo }) => `/container-registry/${repo.id}?tab=images`,
		request: /\/manifests?(\?|$)/,
		label: 'Loading images...',
	},
	{ path: () => '/deployments', request: /\/deployment(\?|$)/, label: 'Loading deployments...' },
	{ path: () => '/domains', request: /\/domain(\?|$)/, label: 'Loading domains...' },
	{
		path: ({ domain }) => `/domains/${domain.id}`,
		request: /\/managed-url(\?|$)/,
		label: 'Loading managed URLs...',
	},
	{ path: () => '/secrets', request: /\/secret(\?|$)/, label: 'Loading secrets...' },
	{
		path: () => '/workspace/service-accounts',
		request: /\/service-account(\?|$)/,
		label: 'Loading service accounts...',
	},
	{ path: () => '/workspace/roles', request: /\/rbac\/role(\?|$)/, label: 'Loading roles...' },
	{
		path: () => '/profile/api-tokens',
		request: /\/api-token(\?|$)/,
		label: 'Loading API tokens...',
	},
];

/** Where the headings and each row or card are, whether they're the skeleton's or the list's. */
const boxes = (page: Page) =>
	page
		.locator('[data-page-body]')
		.locator('thead, tbody > tr, .md\\:hidden > *')
		.evaluateAll((elements) =>
			elements
				.map((element) => element.getBoundingClientRect())
				.filter((box) => box.height > 0)
				.map(({ x, y, width, height }) => ({ x, y, width, height })),
		);

/** Waits for a skeleton to be fully there. */
async function expectSkeleton(page: Page, label: string): Promise<void> {
	const skeleton = page.getByRole('status').filter({ hasText: label });
	await expect(skeleton).toBeVisible({ timeout: 15_000 });
	await expect(skeleton).toHaveCSS('opacity', '1');
}

/** Waits for a skeleton to have made way completely. What's left of it is inert, on top of the list. */
async function expectNoSkeleton(page: Page, label: string): Promise<void> {
	await expect(page.getByText(label)).toHaveCount(0);
	await expect(page.locator('section:has([data-page-body]) > [inert]')).toHaveCount(0);
}

test.describe('skeletons [UI]', () => {
	for (const [screen, viewport] of Object.entries(SCREENS)) {
		test(`every list lands exactly on its skeleton, ${screen}`, async ({ browser, api }) => {
			test.slow();
			await using user = await createUserWithWorkspace(api);
			const seeded = await seedLists(api, user);
			for (const { path, request, label } of LISTS) {
				await withPage(browser, user, viewport, async (page) => {
					const list = await holdRequests(page, 'GET', request);
					await page.goto(path(seeded), { waitUntil: 'domcontentloaded' });
					await expectSkeleton(page, label);
					const before = await boxes(page);

					list.release();
					await expectNoSkeleton(page, label);
					const after = await boxes(page);
					const shared = Math.min(before.length, after.length);
					expect(shared, path(seeded)).toBeGreaterThan(1);
					expect
						.soft(after.slice(0, shared), path(seeded))
						.toEqual(before.slice(0, shared));
				});
			}
		});
	}

	test('the skeleton takes no longer to fade than it was there for', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		await createRunnerAPI(api, user, user.workspaceId);
		await withPage(browser, user, SCREENS.desktop, async (page) => {
			// Measured in the page, so that a slow test run can't throw it off.
			await page.addInitScript(() => {
				const times = window as unknown as { visibleFor?: number; fade?: number };
				let since = 0;
				document.addEventListener('animationstart', (event) => {
					if ((event.target as Element).role === 'status') since = performance.now();
				});
				const animate = Element.prototype.animate;
				Element.prototype.animate = function (keyframes, options) {
					if (this instanceof HTMLElement && this.inert) {
						times.visibleFor = performance.now() - since;
						times.fade = (options as KeyframeAnimationOptions).duration as number;
					}
					return animate.call(this, keyframes, options);
				};
			});

			for (const wait of [0, 300, 800]) {
				await page.goto('/workspace', { waitUntil: 'domcontentloaded' });
				await expect(page.locator('#workspace-name')).toBeVisible();

				const list = await holdRequests(page, 'GET', /\/runner(\?|$)/);
				await page.getByRole('link', { name: 'Runners', exact: true }).click();
				const skeleton = page.getByRole('status').filter({ hasText: 'Loading runners...' });
				await expect(skeleton).not.toHaveCSS('opacity', '0');
				await page.waitForTimeout(wait);
				list.release();
				await expectNoSkeleton(page, 'Loading runners...');

				const { visibleFor, fade } = await page.evaluate(() => {
					const times = window as unknown as { visibleFor: number; fade: number };
					return { visibleFor: times.visibleFor, fade: times.fade };
				});
				const expected = Math.min(Math.max(visibleFor, 150), 500);
				expect(Math.abs(fade - expected), `${visibleFor} → ${fade}`).toBeLessThan(30);
			}
		});
	});

	test('an empty list only shows that it is once its skeleton is gone', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, SCREENS.desktop, async (page) => {
			const list = await holdRequests(page, 'GET', /\/deployment(\?|$)/);
			await page.goto('/deployments', { waitUntil: 'domcontentloaded' });
			await expectSkeleton(page, 'Loading deployments...');

			// Looks at every frame until the empty state is fully there.
			const sawBoth = page.evaluate(async () => {
				const visibility = (element: Element | null | undefined) => {
					let opacity = element ? 1 : 0;
					for (let e = element; e; e = e.parentElement) {
						opacity *= Number(getComputedStyle(e).opacity);
					}
					return opacity;
				};
				for (;;) {
					await new Promise(requestAnimationFrame);
					const body = document.querySelector('[data-page-body]')!;
					const empty = visibility(body.querySelector('h2'));
					const skeleton = Math.max(
						visibility(body.querySelector('[role="status"]')),
						visibility(body.parentElement!.querySelector(':scope > [inert]')),
					);
					if (empty > 0.05 && skeleton > 0.05) return true;
					if (empty === 1) return false;
				}
			});
			list.release();
			expect(await sawBoth).toBe(false);
			await expect(page.getByRole('heading', { name: 'No Deployments Added' })).toBeVisible();
			// It has a button of its own, so the one in the head goes.
			await expect(page.getByRole('link', { name: 'Create Deployment' })).toHaveCount(1);
		});
	});
});
