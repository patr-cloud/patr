import {
	test,
	expect,
	newContext,
	createUserAccount,
	createUserWithWorkspace,
	inviteToWorkspace,
	listRolesAPI,
	getOwnUserId,
	loginAs,
	sql,
	expectUrl,
} from '@/prelude';
import { openLoginPage, fillLoginForm, submitLogin, waitForLoggedIn } from '@/helpers/ui/login';
import {
	expectFirstWorkspaceScreen,
	fillWorkspaceName,
	getLastWorkspaceIdCookie,
	joinWorkspaceButton,
	setLastWorkspaceIdCookie,
} from '@/helpers/ui/workspace';

// The screen a logged-in user without a workspace gets, when they've been
// invited to one. Without invites it's only the create form, which
// setup.spec.ts covers.

type Owner = Awaited<ReturnType<typeof createUserWithWorkspace>>;

async function invite(api: import('@/prelude').ApiClient, owner: Owner, email: string) {
	const roles = await listRolesAPI(api, owner, owner.workspaceId);
	const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
	return inviteToWorkspace(api, owner, owner.workspaceId, email, [viewerRole.id]);
}

async function withHome(
	browser: import('@playwright/test').Browser,
	user: Awaited<ReturnType<typeof createUserAccount>>,
	fn: (
		page: import('@playwright/test').Page,
		context: import('@playwright/test').BrowserContext,
	) => Promise<void>,
	beforeOpening: (page: import('@playwright/test').Page) => Promise<void> = async () => {},
) {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user);
	const page = await context.newPage();
	try {
		await beforeOpening(page);
		await page.goto('/', { waitUntil: 'domcontentloaded' });
		await fn(page, context);
	} finally {
		await context.close();
	}
}

const INVITES = '**/api/user/workspace-invite';
const heading = (page: import('@playwright/test').Page) =>
	page.getByRole('heading', { name: "You've been invited" });

test.describe('no workspace > invites [UI]', () => {
	test('lists an invite, and joining it opens the workspace', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		await invite(api, owner, user.email);

		await withHome(browser, user, async (page, context) => {
			await expect(heading(page)).toBeVisible({ timeout: 15_000 });
			await expect(
				page.getByText(`Invited by ${owner.firstName} ${owner.lastName}, expires`),
			).toBeVisible();
			// Creating a workspace is still there, as the second choice.
			await expect(
				page.getByRole('heading', { name: 'Or create your own workspace' }),
			).toBeVisible();

			await joinWorkspaceButton(page, owner.workspaceName).click();
			await expect(page.getByText('Quick Actions')).toBeVisible({ timeout: 15_000 });
			await expectUrl(page, /\/$/);
			await expect.poll(() => getLastWorkspaceIdCookie(context)).toBe(owner.workspaceId);
		});

		expect(
			await sql(
				'SELECT user_id FROM workspace_user WHERE workspace_id = $1 AND user_id = $2',
				[owner.workspaceId, await getOwnUserId(api, user)],
			),
		).toHaveLength(1);
	});

	test('with several invites, only the chosen one is joined', async ({ browser, api }) => {
		await using first = await createUserWithWorkspace(api);
		await using second = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		await invite(api, first, user.email);
		await invite(api, second, user.email);

		await withHome(browser, user, async (page, context) => {
			await expect(joinWorkspaceButton(page, second.workspaceName)).toBeVisible({
				timeout: 15_000,
			});
			await joinWorkspaceButton(page, first.workspaceName).click();
			await expect(page.getByText('Quick Actions')).toBeVisible({ timeout: 15_000 });
			await expect.poll(() => getLastWorkspaceIdCookie(context)).toBe(first.workspaceId);
		});

		const left = await sql<{ workspace_id: string }>(
			`SELECT REPLACE(workspace_id::text, '-', '') AS workspace_id
			 FROM workspace_user_invite WHERE email = $1`,
			[user.email],
		);
		expect(left).toEqual([{ workspace_id: second.workspaceId }]);
	});

	test('an invite revoked while on screen is explained and leaves the list', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		const { id } = await invite(api, owner, user.email);

		await withHome(browser, user, async (page) => {
			const join = joinWorkspaceButton(page, owner.workspaceName);
			await expect(join).toBeVisible({ timeout: 15_000 });
			await api.request('DELETE', `/workspace/${owner.workspaceId}/rbac/user/invite/${id}`, {
				token: owner.accessToken,
				clientIp: owner.clientIp,
			});
			await join.click();
			await expect(
				page.getByText(`The invite to ${owner.workspaceName} no longer exists`),
			).toBeVisible({ timeout: 10_000 });
			await expect(join).toHaveCount(0);
			await expectFirstWorkspaceScreen(page);
		});
	});

	test('an invite that expired while on screen says who to ask', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		const { id } = await invite(api, owner, user.email);

		await withHome(browser, user, async (page) => {
			const join = joinWorkspaceButton(page, owner.workspaceName);
			await expect(join).toBeVisible({ timeout: 15_000 });
			await sql(
				`UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 minute' WHERE id = $1`,
				[id],
			);
			await join.click();
			await expect(
				page.getByText(
					`The invite to ${owner.workspaceName} has expired. Ask whoever invited you to send it again.`,
				),
			).toBeVisible({ timeout: 10_000 });
			await expect(join).toHaveCount(0);
		});
	});

	test('a failed load can be tried again, without losing what was typed', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		await invite(api, owner, user.email);

		await withHome(
			browser,
			user,
			async (page) => {
				// Only shown once the automatic retries have given up.
				await expect(
					page.getByText(/Couldn't check if you've been invited to a workspace/i),
				).toBeVisible({ timeout: 25_000 });
				await fillWorkspaceName(page, 'half typed');
				await page.unroute(INVITES);
				await page.getByRole('button', { name: /^Try again$/ }).click();
				await expect(joinWorkspaceButton(page, owner.workspaceName)).toBeVisible();
				await expect(page.locator('#workspace-name')).toHaveValue('half typed');
			},
			async (page) => {
				await page.route(INVITES, (route) => route.abort());
			},
		);
	});

	test('forgets a selected workspace that the user is no longer in', async ({ browser, api }) => {
		await using stranger = await createUserWithWorkspace(api);
		await using user = await createUserAccount(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user);
		await setLastWorkspaceIdCookie(context, stranger.workspaceId);
		const page = await context.newPage();
		try {
			await page.goto('/', { waitUntil: 'domcontentloaded' });
			await expectFirstWorkspaceScreen(page, 15_000);
			await expect
				.poll(() => getLastWorkspaceIdCookie(context))
				.not.toBe(stranger.workspaceId);
		} finally {
			await context.close();
		}
	});
});

test.describe('no workspace > a failed workspace list [UI]', () => {
	test('is an error to try again, not an offer to create a workspace', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const context = await newContext(browser, user.clientIp);
		const page = await context.newPage();
		try {
			const workspaces = '**/api/user/workspaces';
			await page.route(workspaces, (route) => route.abort());
			// Through the login form, so that no workspace is selected yet.
			await openLoginPage(page);
			await fillLoginForm(page, { email: user.email, password: user.password });
			await submitLogin(page);
			await waitForLoggedIn(page);

			await expect(page.getByText(/Couldn't load your workspaces/i)).toBeVisible({
				timeout: 25_000,
			});
			await expect(page.locator('#workspace-name')).toHaveCount(0);

			await page.unroute(workspaces);
			await page.getByRole('button', { name: /^Try again$/ }).click();
			await expect(page.getByText('Quick Actions')).toBeVisible({ timeout: 15_000 });
		} finally {
			await context.close();
		}
	});
});
