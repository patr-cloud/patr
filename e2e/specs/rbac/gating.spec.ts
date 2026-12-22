import type { Locator, Page } from '@playwright/test';
import {
	test,
	expect,
	newContext,
	createUserAccount,
	createUserWithWorkspace,
	createUserWithWorkspaces,
	createSecondMemberWithRole,
	addMemberToWorkspace,
	createApiTokenAPI,
	createRoleAPI,
	getPermissionId,
	listPermissions,
	loginAs,
	scopedTo,
} from '@/prelude';
import type { ApiClient, UserHandle } from '@/prelude';
import { addDomainAPI } from '@/helpers/domain-api';
import { createManagedUrlAPI, createVerifiedDomain } from '@/helpers/managed-url-api';
import { createContainerRepo, pushTinyImage } from '@/helpers/registry';
import { createSecretAPI, randomSecretName } from '@/helpers/secret-api';
import { deleteTrigger, openRegistryDetail } from '@/helpers/ui/container-registry';
import { clickSwitcherWorkspace, openWorkspaceSwitcher } from '@/helpers/ui/workspace';

test.describe('rbac > app-wide UI gating (useIsAllowed)', () => {
	test('hides Create Deployment from a member without deployment::create', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'deployment::view',
		);
		await using b = await createSecondMemberWithRole(api, owner, [viewId]);
		const context = await newContext(browser, b.clientIp);
		await loginAs(context, b, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await page.goto('/deployments', { waitUntil: 'domcontentloaded' });
			await expect(page.getByRole('button', { name: /^Create Deployment$/ })).toBeHidden({
				timeout: 10_000,
			});
			await expect(page.getByRole('link', { name: /^Create Deployment$/ })).toBeHidden();
		} finally {
			await context.close();
		}
	});

	test('shows Create Deployment to a member with deployment::create', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'deployment::view',
		);
		const createId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'deployment::create',
		);
		await using b = await createSecondMemberWithRole(api, owner, [viewId, createId]);
		const context = await newContext(browser, b.clientIp);
		await loginAs(context, b, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await page.goto('/deployments', { waitUntil: 'domcontentloaded' });
			// Either button or link with Create Deployment is visible.
			const visible = await Promise.race([
				page
					.getByRole('link', { name: /Create Deployment/i })
					.first()
					.waitFor({ timeout: 5_000 })
					.then(() => true)
					.catch(() => false),
				page
					.getByRole('button', { name: /Create Deployment/i })
					.first()
					.waitFor({ timeout: 5_000 })
					.then(() => true)
					.catch(() => false),
			]);
			expect(visible).toBe(true);
		} finally {
			await context.close();
		}
	});

	test('hides Create Runner from a member without runner::create', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'runner::view',
		);
		await using b = await createSecondMemberWithRole(api, owner, [viewId]);
		const context = await newContext(browser, b.clientIp);
		await loginAs(context, b, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await page.goto('/runners', { waitUntil: 'domcontentloaded' });
			await expect(page.getByRole('button', { name: /Create Runner/i })).toBeHidden({
				timeout: 10_000,
			});
			await expect(page.getByRole('link', { name: /Create Runner/i })).toBeHidden();
		} finally {
			await context.close();
		}
	});

	test('hides the invite form from a member with only viewRoles on /workspace/members', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'viewRoles',
		);
		await using b = await createSecondMemberWithRole(api, owner, [viewId]);
		const context = await newContext(browser, b.clientIp);
		await loginAs(context, b, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await page.goto('/workspace/members', { waitUntil: 'domcontentloaded' });
			await expect(
				page.getByRole('button', { name: /^(Send Invite|Sending\.\.\.)$/ }),
			).toBeHidden({
				timeout: 10_000,
			});
		} finally {
			await context.close();
		}
	});
});

type Owner = UserHandle & { workspaceId: string };

/** One of everything the gated pages show. */
async function seedResources(api: ApiClient, owner: Owner) {
	const ws = owner.workspaceId;
	const role = await createRoleAPI(api, owner, ws, {
		name: `gated-${crypto.randomUUID().slice(0, 8)}`,
		permissions: [
			await getPermissionId(api, owner.accessToken, ws, owner.clientIp, 'deployment::view'),
		],
	});
	const apiToken = await createApiTokenAPI(api, owner, { superAdminOf: [ws] });
	const repo = await createContainerRepo(api, owner, ws);
	await pushTinyImage({
		apiToken: apiToken.token,
		workspaceId: ws,
		repoName: repo.name,
		tag: 'v1',
	});
	const unverifiedDomain = await addDomainAPI(api, owner, ws);
	const domain = await createVerifiedDomain(api, owner, ws);
	await createManagedUrlAPI(api, owner, ws, {
		subDomain: 'gated',
		domainId: domain.id,
		path: '/',
		type: 'redirect',
		url: 'example.com',
		permanentRedirect: false,
		httpOnly: false,
	});
	const secret = await createSecretAPI(api, owner, ws, randomSecretName(), 'value');
	return { role, repo, unverifiedDomain, domain, secret };
}
type Seeded = Awaited<ReturnType<typeof seedResources>>;

/** What each permission unlocks: the page, something on it, and the control. */
const GATED: Record<
	string,
	{ path: (s: Seeded) => string; anchor: (p: Page) => Locator; control: (p: Page) => Locator }[]
> = {
	modifyRoles: [
		{
			path: () => '/workspace/roles?count=100',
			anchor: (p) => p.getByText('Role Name'),
			control: (p) => p.getByRole('button', { name: 'Delete role' }),
		},
		{
			path: () => '/workspace/roles?count=100',
			anchor: (p) => p.getByText('Role Name'),
			control: (p) => p.getByRole('link', { name: 'Create New Role' }),
		},
		{
			path: (s) => `/workspace/roles/${s.role.id}`,
			anchor: (p) => p.getByPlaceholder('Enter Name'),
			control: (p) => p.getByRole('button', { name: 'Save Changes' }),
		},
	],
	editWorkspace: [
		{
			path: () => '/workspace',
			anchor: (p) => p.locator('#workspace-name'),
			control: (p) => p.getByRole('button', { name: /^Update$/ }),
		},
	],
	'containerRegistryRepository::deleteManifest': [
		{
			path: (s) => `/container-registry/${s.repo.id}?tab=images`,
			anchor: (p) => p.getByRole('table').getByText('v1', { exact: true }),
			control: (p) => p.getByRole('button', { name: 'Delete image' }),
		},
		{
			path: (s) => `/container-registry/${s.repo.id}/manifest/v1`,
			anchor: (p) => p.getByText('Details for this exact image'),
			control: (p) => p.getByRole('button', { name: /^Delete$/ }),
		},
	],
	'containerRegistryRepository::delete': [
		{
			path: (s) => `/container-registry/${s.repo.id}`,
			anchor: (p) => p.getByRole('button', { name: 'How to push a new image' }),
			control: (p) => p.getByRole('button', { name: /^Delete$/ }),
		},
	],
	'domain::verify': [
		{
			path: () => '/domains',
			anchor: (p) => p.getByRole('table').getByText(/^e2e\w+\.com$/),
			control: (p) => p.getByRole('button', { name: 'Verify domain' }),
		},
		{
			path: (s) => `/domains/${s.unverifiedDomain.id}`,
			anchor: (p) => p.getByText('Served by Patr'),
			control: (p) => p.getByRole('button', { name: /^Verify$/ }),
		},
	],
	'domain::delete': [
		{
			path: (s) => `/domains/${s.domain.id}`,
			anchor: (p) => p.getByText('Served by Patr'),
			control: (p) => p.getByRole('button', { name: /^Delete$/ }),
		},
	],
	'managedURL::add': [
		{
			path: (s) => `/domains/${s.domain.id}`,
			anchor: (p) => p.getByText('Served by Patr'),
			control: (p) => p.getByRole('button', { name: /^Create$/ }),
		},
	],
	'managedURL::edit': [
		{
			path: (s) => `/domains/${s.domain.id}`,
			anchor: (p) => p.getByText(/^gated\./),
			control: (p) => p.getByRole('button', { name: 'Edit managed URL' }),
		},
	],
	'managedURL::delete': [
		{
			path: (s) => `/domains/${s.domain.id}`,
			anchor: (p) => p.getByText(/^gated\./),
			control: (p) => p.getByRole('button', { name: 'Delete managed URL' }),
		},
	],
	'secret::edit': [
		{
			path: (s) => `/secrets/${s.secret.id}`,
			anchor: (p) => p.locator('#secret-name'),
			control: (p) => p.getByRole('button', { name: 'Save Changes' }),
		},
		{
			path: (s) => `/secrets/${s.secret.id}`,
			anchor: (p) => p.locator('#secret-name'),
			control: (p) => p.getByRole('button', { name: 'Update value' }),
		},
	],
};

test.describe('rbac > actions on a resource [UI]', () => {
	// Everything the member can see, plus `extra`. The owner skips every check, so
	// testing as them would prove nothing.
	async function withMember(
		browser: import('@playwright/test').Browser,
		api: ApiClient,
		extra: string[],
		fn: (page: Page, seeded: Seeded) => Promise<void>,
	) {
		await using owner = await createUserWithWorkspace(api);
		const seeded = await seedResources(api, owner);
		const all = await listPermissions(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
		);
		const held = all.filter(
			({ name }) => name.endsWith('::view') || name === 'viewRoles' || extra.includes(name),
		);
		await using member = await createSecondMemberWithRole(
			api,
			owner,
			held.map(({ id }) => id),
		);
		const context = await newContext(browser, member.clientIp);
		await loginAs(context, member, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await fn(page, seeded);
		} finally {
			await context.close();
		}
	}

	// Controls are hidden until the permissions load, so wait for those too, or
	// their absence means nothing.
	async function open(page: Page, path: string, anchor: (p: Page) => Locator) {
		const permissions = page.waitForResponse(/\/rbac\/current-permissions$/);
		await page.goto(path, { waitUntil: 'domcontentloaded' });
		await (await permissions).finished();
		await expect(anchor(page).filter({ visible: true }).first()).toBeVisible({
			timeout: 15_000,
		});
	}

	test('someone who can only view sees none of them', async ({ browser, api }) => {
		await withMember(browser, api, [], async (page, seeded) => {
			for (const { path, anchor, control } of Object.values(GATED).flat()) {
				await open(page, path(seeded), anchor);
				await page.waitForTimeout(300);
				await expect(control(page)).toHaveCount(0);
			}
		});
	});

	for (const [permission, controls] of Object.entries(GATED)) {
		test(`${permission} unlocks its own`, async ({ browser, api }) => {
			await withMember(browser, api, [permission], async (page, seeded) => {
				for (const { path, anchor, control } of controls) {
					await open(page, path(seeded), anchor);
					await expect(control(page).filter({ visible: true }).first()).toBeVisible();
				}
			});
		});
	}

	test('deleting one repository does not offer it on another', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const ws = owner.workspaceId;
		const deletable = await createContainerRepo(api, owner, ws);
		const other = await createContainerRepo(api, owner, ws);
		const roleWith = async (name: string) =>
			createRoleAPI(api, owner, ws, {
				name: `repo-${crypto.randomUUID().slice(0, 8)}`,
				permissions: [
					await getPermissionId(api, owner.accessToken, ws, owner.clientIp, name),
				],
			});
		const viewer = await roleWith('containerRegistryRepository::view');
		const deleter = await roleWith('containerRegistryRepository::delete');
		await using member = await createUserAccount(api);
		await addMemberToWorkspace(api, owner, ws, member, [
			viewer.id,
			...scopedTo(deleter.id, [deletable.id]),
		]);
		const context = await newContext(browser, member.clientIp);
		await loginAs(context, member, { workspaceId: ws });
		const page = await context.newPage();
		try {
			await openRegistryDetail(page, deletable.id);
			await expect(deleteTrigger(page)).toBeVisible({ timeout: 15_000 });
			await open(page, `/container-registry/${other.id}`, (p) =>
				p.getByRole('button', { name: 'How to push a new image' }),
			);
			await page.waitForTimeout(300);
			await expect(deleteTrigger(page)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});
});

// Pickers keep their old options up while a search loads. Across a workspace
// switch, those would be the other workspace's.
test("a role picker never offers the previous workspace's roles", async ({ browser, api }) => {
	const suffix = crypto.randomUUID().slice(0, 8);
	await using user = await createUserWithWorkspaces(api, [`from-${suffix}`, `to-${suffix}`]);
	const [from, to] = user.workspaces;
	const permission = await getPermissionId(
		api,
		user.accessToken,
		from.id,
		user.clientIp,
		'deployment::view',
	);
	// The picker's first page is 20 roles in id order, which is random, and 28 are
	// built in. Ten of our own make sure some are on it.
	for (let i = 0; i < 10; i++) {
		await createRoleAPI(api, user, from.id, {
			name: `only-in-from-${suffix}-${i}`,
			permissions: [permission],
		});
	}
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId: from.id });
	const page = await context.newPage();
	try {
		await page.goto('/workspace/members/invite', { waitUntil: 'domcontentloaded' });
		const picker = page.getByPlaceholder('Select a role').first();
		const stale = page.getByText(`only-in-from-${suffix}`).filter({ visible: true });
		await picker.click();
		await expect(stale.first()).toBeVisible({ timeout: 15_000 });
		await page.mouse.click(700, 10);

		// Hold the new workspace's roles, so the picker has nothing of its own yet.
		let release = () => {};
		const released = new Promise<void>((resolve) => (release = resolve));
		const held = page.waitForRequest((r) => r.url().includes(`/${to.id}/rbac/role?`));
		await page.route(`**/api/workspace/${to.id}/rbac/role?*`, async (route) => {
			await released;
			await route.continue();
		});
		await openWorkspaceSwitcher(page);
		await clickSwitcherWorkspace(page, to.name);
		await held;
		await page.waitForTimeout(300);
		// The page stays up meanwhile, with an empty picker.
		await picker.click();
		await page.waitForTimeout(300);
		await expect(stale).toHaveCount(0);

		release();
		await expect(page.getByText(/^Deployment: /).first()).toBeVisible({ timeout: 15_000 });
		await expect(stale).toHaveCount(0);
	} finally {
		await context.close();
	}
});
