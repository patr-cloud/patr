import {
	test,
	expect,
	newContext,
	createUserAccount,
	createUserWithWorkspace,
	listRolesAPI,
	loginAs,
	getOwnUserId,
	getPermissionId,
	createRoleAPI,
	inviteToWorkspace,
	expectUrl,
	DASHBOARD_URL,
} from '@/prelude';
import { DEBUG_OTP } from '@/helpers/config';
import { sql } from '@/helpers/db';
import {
	openMembersPage,
	personRow,
	openInvitePage,
	fillInviteEmail,
	selectBindingRole,
	submitInvite,
	inviteRow,
	copyInviteLink,
	resendInvite,
	revokeInvite,
	expectToast,
} from '@/helpers/ui/member';
import { openSignupPage, fillSignupForm, submitSignup } from '@/helpers/ui/signup';
import { fillOtp, submitConfirm } from '@/helpers/ui/confirm';
import { fillLoginForm, submitLogin } from '@/helpers/ui/login';
import { getLastWorkspaceIdCookie } from '@/helpers/ui/workspace';

type InviteRow = { id: string; email: string; workspace_id: string };

type Invite = { id: string; acceptPath: string };

// Patr UUIDs are non-hyphenated everywhere (URLs, API payloads), but Postgres
// renders `uuid` columns hyphenated — so strip them here or the id won't match
// what the API expects.
async function inviteRowsFor(email: string): Promise<InviteRow[]> {
	return sql<InviteRow>(
		`SELECT REPLACE(id::text, '-', '') AS id, email, workspace_id
		 FROM workspace_user_invite WHERE email = $1`,
		[email],
	);
}

async function withUI(
	browser: import('@playwright/test').Browser,
	user: Awaited<ReturnType<typeof createUserWithWorkspace>>,
	fn: (page: import('@playwright/test').Page) => Promise<void>,
) {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId: user.workspaceId });
	const page = await context.newPage();
	try {
		await openMembersPage(page);
		await fn(page);
	} finally {
		await context.close();
	}
}

// Opens an invite link as someone who is already logged in.
async function withInvitee(
	browser: import('@playwright/test').Browser,
	invitee: Awaited<ReturnType<typeof createUserAccount>>,
	acceptPath: string,
	fn: (
		page: import('@playwright/test').Page,
		context: import('@playwright/test').BrowserContext,
	) => Promise<void>,
) {
	const context = await newContext(browser, invitee.clientIp);
	await loginAs(context, invitee);
	const page = await context.newPage();
	try {
		await page.goto(acceptPath, { waitUntil: 'domcontentloaded' });
		await fn(page, context);
	} finally {
		await context.close();
	}
}

// Sends an invite through the UI and returns the created invite's id plus the
// path of its accept link.
async function inviteViaUI(
	page: import('@playwright/test').Page,
	email: string,
	roleName: string,
): Promise<Invite> {
	await openInvitePage(page);
	await fillInviteEmail(page, email);
	await selectBindingRole(page, roleName);

	const [response] = await Promise.all([
		page.waitForResponse(
			(r) =>
				r.request().method() === 'POST' &&
				new URL(r.url()).pathname.endsWith('/rbac/user/invite'),
		),
		submitInvite(page),
	]);
	await expectToast(page, /Invite sent/i);

	const { acceptUrl } = (await response.json()) as { acceptUrl: string };
	const { pathname, search } = new URL(acceptUrl);

	const rows = await inviteRowsFor(email);
	expect(rows).toHaveLength(1);
	return { id: rows[0]!.id, acceptPath: `${pathname}${search}` };
}

test.describe('member > invite [UI]', () => {
	test('invites an email and lists it as pending', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		await withUI(browser, owner, async (page) => {
			await inviteViaUI(page, invitee.email, viewerRole.name);
			await expect(personRow(page, invitee.email).getByText(/^Pending$/)).toBeVisible();
			await expect(inviteRow(page, invitee.email)).toBeVisible();
		});
	});

	test('invitee accepts from the link and becomes a member', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		let invite: Invite;
		await withUI(browser, owner, async (page) => {
			invite = await inviteViaUI(page, invitee.email, viewerRole.name);
		});

		// The invitee opens the emailed link while logged in.
		const context = await newContext(browser, invitee.clientIp);
		await loginAs(context, invitee);
		const page = await context.newPage();
		try {
			await page.goto(invite!.acceptPath, { waitUntil: 'domcontentloaded' });

			// Confirmation screen names the workspace and does NOT auto-join.
			await expect(
				page.getByRole('heading', { name: /You've been invited to join/i }),
			).toBeVisible({ timeout: 15_000 });
			expect(await inviteRowsFor(invitee.email)).toHaveLength(1);

			await page.getByRole('button', { name: /^Join /i }).click();

			await expect
				.poll(async () => inviteRowsFor(invitee.email), { timeout: 15_000 })
				.toHaveLength(0);
			const inviteeId = await getOwnUserId(api, invitee);
			const membership = await sql(
				'SELECT user_id FROM workspace_user WHERE workspace_id = $1 AND user_id = $2',
				[owner.workspaceId, inviteeId],
			);
			expect(membership).toHaveLength(1);
		} finally {
			await context.close();
		}
	});

	test('re-inviting the same email is rejected', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		await withUI(browser, owner, async (page) => {
			await inviteViaUI(page, invitee.email, viewerRole.name);

			await openInvitePage(page);
			await fillInviteEmail(page, invitee.email);
			await selectBindingRole(page, viewerRole.name);
			await submitInvite(page);
			await expectToast(page, /already been invited/i);

			expect(await inviteRowsFor(invitee.email)).toHaveLength(1);
		});
	});

	test('inviting an existing member is rejected', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		await withUI(browser, owner, async (page) => {
			// The owner is already in the workspace.
			await openInvitePage(page);
			await fillInviteEmail(page, owner.email);
			await selectBindingRole(page, viewerRole.name);
			await submitInvite(page);
			await expectToast(page, /already belongs to a member/i);

			expect(await inviteRowsFor(owner.email)).toHaveLength(0);
		});
	});

	test('copies the invite link to the clipboard', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		const context = await newContext(browser, owner.clientIp);
		await context.grantPermissions(['clipboard-read', 'clipboard-write']);
		await loginAs(context, owner, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await openMembersPage(page);
			const { id: inviteId } = await inviteViaUI(page, invitee.email, viewerRole.name);

			await copyInviteLink(page, invitee.email);
			const copied = await page.evaluate(() => navigator.clipboard.readText());
			expect(copied).toContain(`inviteId=${inviteId}`);
			expect(copied).toContain('/accept-invite');
		} finally {
			await context.close();
		}
	});

	// An invite nobody touched in this tab. The address has characters that mean
	// something else in a URL.
	test('copies the link of an invite after a fresh page load', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const email = `e2e+tag${crypto.randomUUID().slice(0, 8)}@example.com`;
		const invite = await inviteToWorkspace(api, owner, owner.workspaceId, email, [
			viewerRole.id,
		]);

		const context = await newContext(browser, owner.clientIp);
		await context.grantPermissions(['clipboard-read', 'clipboard-write']);
		await loginAs(context, owner, { workspaceId: owner.workspaceId });
		const page = await context.newPage();
		try {
			await openMembersPage(page);
			await copyInviteLink(page, email);
			const copied = new URL(await page.evaluate(() => navigator.clipboard.readText()));
			expect(copied.origin).toBe(new URL(DASHBOARD_URL).origin);
			expect(copied.pathname).toBe('/accept-invite');
			expect(copied.searchParams.get('inviteId')).toBe(invite.id);
			expect(copied.searchParams.get('email')).toBe(email);
		} finally {
			await context.close();
		}
	});

	test('an expired invite says so, and has no link to copy', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const invite = await inviteToWorkspace(api, owner, owner.workspaceId, invitee.email, [
			viewerRole.id,
		]);
		await sql(
			`UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 minute' WHERE id = $1`,
			[invite.id],
		);

		await withUI(browser, owner, async (page) => {
			await expect(inviteRow(page, invitee.email).getByText('Invite expired')).toBeVisible();
			await inviteRow(page, invitee.email).click();
			await expect(page.getByRole('button', { name: /^Resend$/ })).toBeVisible();
			await expect(page.getByRole('button', { name: /Copy link/i })).toHaveCount(0);
		});

		await withInvitee(browser, invitee, invite.acceptPath, async (page) => {
			await expect(page.getByRole('heading', { name: /Invite expired/i })).toBeVisible({
				timeout: 15_000,
			});
			await page.getByRole('button', { name: /Go to dashboard/i }).click();
			await expectUrl(page, /\/$/);
		});
	});

	test('resends an invite, keeping a single pending row', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		await withUI(browser, owner, async (page) => {
			const { id: inviteId } = await inviteViaUI(page, invitee.email, viewerRole.name);
			await resendInvite(page, invitee.email);
			// Deliberately not matching "Invite sent" too — that toast is still on
			// screen from the invite above, so an alternation would pass without
			// the resend ever succeeding.
			await expectToast(page, /Invite resent/i);

			const rows = await inviteRowsFor(invitee.email);
			expect(rows).toHaveLength(1);
			expect(rows[0]!.id).toBe(inviteId);
		});
	});

	test('revokes an invite and the link stops working', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		let invite: Invite;
		await withUI(browser, owner, async (page) => {
			invite = await inviteViaUI(page, invitee.email, viewerRole.name);
			await revokeInvite(page, invitee.email);
			await expectToast(page, /Invite revoked/i);
			await expect
				.poll(async () => inviteRowsFor(invitee.email), { timeout: 15_000 })
				.toHaveLength(0);
		});

		const context = await newContext(browser, invitee.clientIp);
		await loginAs(context, invitee);
		const page = await context.newPage();
		try {
			await page.goto(invite!.acceptPath, { waitUntil: 'domcontentloaded' });
			await expect(page.getByRole('heading', { name: /Invalid invite/i })).toBeVisible({
				timeout: 15_000,
			});
		} finally {
			await context.close();
		}
	});

	test('rejects an invite opened by the wrong account', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		await using bystander = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		let invite: Invite;
		await withUI(browser, owner, async (page) => {
			invite = await inviteViaUI(page, invitee.email, viewerRole.name);
		});

		const context = await newContext(browser, bystander.clientIp);
		await loginAs(context, bystander);
		const page = await context.newPage();
		try {
			await page.goto(invite!.acceptPath, { waitUntil: 'domcontentloaded' });
			await expect(page.getByRole('heading', { name: /Wrong account/i })).toBeVisible({
				timeout: 15_000,
			});
			await expect(page.getByText(`You're signed in as ${bystander.email}`)).toBeVisible();
			// Whose invite it is, and to where, is none of their business.
			await expect(page.getByText(owner.workspaceName)).toHaveCount(0);

			// Still pending, and the bystander did not join.
			expect(await inviteRowsFor(invitee.email)).toHaveLength(1);
			const bystanderId = await getOwnUserId(api, bystander);
			const membership = await sql(
				'SELECT user_id FROM workspace_user WHERE workspace_id = $1 AND user_id = $2',
				[owner.workspaceId, bystanderId],
			);
			expect(membership).toHaveLength(0);
		} finally {
			await context.close();
		}
	});
});

test.describe('member > invite > accept page [UI]', () => {
	async function invited(
		api: import('@/prelude').ApiClient,
		owner: Awaited<ReturnType<typeof createUserWithWorkspace>>,
		email: string,
	) {
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		return inviteToWorkspace(api, owner, owner.workspaceId, email, [viewerRole.id]);
	}

	test('selects the joined workspace for someone who already has one', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserWithWorkspace(api);
		const invite = await invited(api, owner, invitee.email);

		const context = await newContext(browser, invitee.clientIp);
		await loginAs(context, invitee, { workspaceId: invitee.workspaceId });
		const page = await context.newPage();
		try {
			// Has the list of workspaces loaded before the invite is opened.
			await page.goto('/', { waitUntil: 'domcontentloaded' });
			await expect(page.getByText(invitee.workspaceName).first()).toBeVisible();
			await page.goto(invite.acceptPath, { waitUntil: 'domcontentloaded' });
			await page.getByRole('button', { name: `Join ${owner.workspaceName}` }).click();

			await expectUrl(page, /\/$/);
			await expect(page.getByText(owner.workspaceName).first()).toBeVisible({
				timeout: 15_000,
			});
			await expect.poll(() => getLastWorkspaceIdCookie(context)).toBe(owner.workspaceId);
		} finally {
			await context.close();
		}
	});

	test('"Log out & switch account" logs out, and the right account comes back to the invite', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		await using bystander = await createUserAccount(api);
		const invite = await invited(api, owner, invitee.email);

		await withInvitee(browser, bystander, invite.acceptPath, async (page, context) => {
			await page.getByRole('button', { name: /Log out & switch account/i }).click();
			await expectUrl(page, /\/login$/);
			const cookie = (await context.cookies()).find((c) => c.name === 'authState');
			expect(decodeURIComponent(cookie?.value ?? '')).not.toContain('accessToken');

			// The link says who it's for, so that's filled in already.
			await expect(page.locator('#email')).toHaveValue(invitee.email);
			await fillLoginForm(page, { email: invitee.email, password: invitee.password });
			await submitLogin(page);
			await expect(
				page.getByRole('button', { name: `Join ${owner.workspaceName}` }),
			).toBeVisible({ timeout: 15_000 });
			// Seeing the invite doesn't join it.
			expect(await inviteRowsFor(invitee.email)).toHaveLength(1);

			// Declining for now doesn't leave it behind for the next login.
			await page.getByRole('button', { name: /Maybe later/i }).click();
			await expectUrl(page, /\/$/);
			expect(
				await page.evaluate(() => sessionStorage.getItem('pendingWorkspaceInvite')),
			).toBeNull();
		});
	});

	// Links sent before invites were checked by email have a token and no email.
	test('a link with a token still works', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const invite = await invited(api, owner, invitee.email);

		await withInvitee(
			browser,
			invitee,
			`/accept-invite?inviteId=${invite.id}&token=0123456789abcdef`,
			async (page) => {
				await page.getByRole('button', { name: `Join ${owner.workspaceName}` }).click();
				await expect
					.poll(async () => inviteRowsFor(invitee.email), { timeout: 15_000 })
					.toHaveLength(0);
			},
		);
	});

	test('a failed request can be tried again, instead of calling the invite invalid', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const invite = await invited(api, owner, invitee.email);

		const context = await newContext(browser, invitee.clientIp);
		await loginAs(context, invitee);
		const page = await context.newPage();
		try {
			const preview = '**/api/user/workspace-invite/preview';
			await page.route(preview, (route) => route.abort());
			await page.goto(invite.acceptPath, { waitUntil: 'domcontentloaded' });
			await expect(
				page.getByRole('heading', { name: /Couldn't load your invite/i }),
			).toBeVisible({ timeout: 15_000 });
			await page.unroute(preview);
			await page.getByRole('button', { name: /Try again/i }).click();
			await expect(
				page.getByRole('button', { name: `Join ${owner.workspaceName}` }),
			).toBeVisible();
		} finally {
			await context.close();
		}
	});
});

// The role picker loads roles a page at a time. A new workspace is seeded with
// more roles than one page holds, so both paths to a later role are covered.
test.describe('member > invite > role picker [UI]', () => {
	// ROLE_PICKER_PAGE_SIZE in frontend/src/hooks/fetch/roles.tsx.
	const PAGE_SIZE = 20;

	test('scrolling the role picker loads the next page of roles', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		expect(roles.length).toBeGreaterThan(PAGE_SIZE);
		await withUI(browser, owner, async (page) => {
			await openInvitePage(page);
			await page.getByPlaceholder('Select a role').first().click();
			// The options are portalled into the open dropdown's list.
			const options = page.locator('div.overflow-y-auto.z-50 > div.cursor-pointer');
			await expect(options).toHaveCount(PAGE_SIZE);
			await options.last().scrollIntoViewIfNeeded();
			await expect(options).toHaveCount(roles.length);
		});
	});

	test('typing in the role picker finds a role on any page', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			owner.accessToken,
			owner.workspaceId,
			owner.clientIp,
			'viewRoles',
		);
		const name = `Picker ${crypto.randomUUID().slice(0, 8)}`;
		await createRoleAPI(api, owner, owner.workspaceId, { name, permissions: [viewId] });
		await withUI(browser, owner, async (page) => {
			await openInvitePage(page);
			// Searches the server, wherever the new role landed in the list.
			await selectBindingRole(page, name);
			await expect(page.getByText(name, { exact: true })).toBeVisible();
		});
	});
});

// The signed-out path: the invite is stashed in sessionStorage so it survives
// the sign-up detour, then resumed once the new account exists.
test.describe('member > invite > sign-up handoff [UI] @racy', () => {
	test('a brand-new email signs up from the link and lands back on accept', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;

		// An address with no Patr account behind it.
		const suffix = crypto.randomUUID().replace(/-/g, '').slice(0, 12);
		const email = `e2einvitee${suffix}@example.com`;
		const password = 'E2eTest!1Password';

		let invite: Invite;
		await withUI(browser, owner, async (page) => {
			invite = await inviteViaUI(page, email, viewerRole.name);
		});

		const context = await newContext(browser);
		const page = await context.newPage();
		try {
			await page.goto(invite!.acceptPath, { waitUntil: 'domcontentloaded' });

			// Signed out: the page offers sign-up and stashes the invite.
			await expect(
				page.getByRole('heading', { name: /You've been invited to a workspace/i }),
			).toBeVisible({ timeout: 15_000 });
			const stashed = await page.evaluate(() =>
				sessionStorage.getItem('pendingWorkspaceInvite'),
			);
			expect(stashed).toContain(invite!.id);

			await page.getByRole('button', { name: /Create an account/i }).click();
			// The address comes from the link.
			await expect(page.locator('#email')).toHaveValue(email);

			await openSignupPage(page);
			await fillSignupForm(page, {
				firstName: 'E2E',
				lastName: 'Invitee',
				email,
				password,
			});
			await submitSignup(page);

			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);

			// Confirming the sign-up logs in, which resumes the invite. Joining is
			// still up to them.
			await expect(
				page.getByRole('heading', { name: /You've been invited to join/i }),
			).toBeVisible({ timeout: 20_000 });
			await page.getByRole('button', { name: /^Join /i }).click();

			await expect
				.poll(async () => inviteRowsFor(email), { timeout: 20_000 })
				.toHaveLength(0);
			const membership = await sql(
				`SELECT wu.user_id
				 FROM workspace_user wu
				 JOIN "user" u ON u.id = wu.user_id
				 WHERE wu.workspace_id = $1 AND u.email = $2::citext`,
				[owner.workspaceId, email],
			);
			expect(membership).toHaveLength(1);
		} finally {
			await context.close();
		}
	});
});
