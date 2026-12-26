import {
	test,
	expect,
	newContext,
	createUserAccount,
	createUserWithWorkspace,
	createSecondMemberWithRole,
	addMemberToWorkspace,
	inviteToWorkspace,
	getOwnUserId,
	getPermissionId,
	listRolesAPI,
	loginAs,
	sql,
} from '@/prelude';
import {
	openMembersPage,
	clickRemoveMember,
	cancelInvitesCheckbox,
	confirmRemoveMember,
	expectToast,
} from '@/helpers/ui/member';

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

test.describe('member > remove', () => {
	test('shows confirmation text with the member full name', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			// Owner row is auto-selected; click the invitee row to bring up the
			// Remove control (owner row has no Remove button by design).
			await page.getByText(invitee.email).click();
			await clickRemoveMember(page);
			const inviteeId = await getOwnUserId(api, invitee);
			const me = await api.request<{ firstName: string; lastName: string }>(
				'GET',
				`/user/${inviteeId}`,
				{ token: owner.accessToken, clientIp: owner.clientIp },
			);
			const fullName = `${me.firstName} ${me.lastName}`;
			await expect(page.getByText(`Remove ${fullName} from this workspace?`)).toBeVisible({
				timeout: 10_000,
			});
		});
	});

	test('keeps the member when remove is cancelled', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			// Owner row is auto-selected; click the invitee row to bring up the
			// Remove control (owner row has no Remove button by design).
			await page.getByText(invitee.email).click();
			await clickRemoveMember(page);
			await page.getByRole('button', { name: /^Cancel$/ }).click();
			await expect(page.getByText(invitee.email).first()).toBeVisible({
				timeout: 10_000,
			});
		});
	});

	test('shows a success toast after confirming remove', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			// Owner row is auto-selected; click the invitee row to bring up the
			// Remove control (owner row has no Remove button by design).
			await page.getByText(invitee.email).click();
			await clickRemoveMember(page);
			await confirmRemoveMember(page);
			await expectToast(page, /User removed successfully/i);
		});
	});
});

test.describe('member > remove > invites they sent', () => {
	// An admin who has invited `count` people, in the workspace of `owner`.
	async function adminWithInvites(
		api: import('@/prelude').ApiClient,
		owner: Awaited<ReturnType<typeof createUserWithWorkspace>>,
		count: number,
	) {
		const { accessToken, workspaceId, clientIp } = owner;
		const [viewRoles, modifyRoles] = await Promise.all([
			getPermissionId(api, accessToken, workspaceId, clientIp, 'viewRoles'),
			getPermissionId(api, accessToken, workspaceId, clientIp, 'modifyRoles'),
		]);
		const admin = await createSecondMemberWithRole(api, owner, [viewRoles, modifyRoles]);
		for (let i = 0; i < count; i++) {
			const email = `e2einvitee${crypto.randomUUID().slice(0, 8)}@example.com`;
			await inviteToWorkspace(api, admin, workspaceId, email, [admin.roleId]);
		}
		return admin;
	}

	const pendingInvites = async (workspaceId: string) =>
		(await sql('SELECT id FROM workspace_user_invite WHERE workspace_id = $1', [workspaceId]))
			.length;

	test('are kept unless the box is ticked', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using admin = await adminWithInvites(api, owner, 1);
		await withUI(browser, owner, async (page) => {
			await page.getByText(admin.email).click();
			await clickRemoveMember(page);
			await expect(page.getByText('Also cancel the 1 invite they sent')).toBeVisible();
			await expect(cancelInvitesCheckbox(page)).not.toBeChecked();
			await confirmRemoveMember(page);
			await expectToast(page, /User removed successfully/i);
			expect(await pendingInvites(owner.workspaceId)).toBe(1);
		});
	});

	test('are cancelled with it ticked, and leave the list', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using admin = await adminWithInvites(api, owner, 2);
		await withUI(browser, owner, async (page) => {
			await expect(page.getByText(/^Pending$/)).toHaveCount(2);
			await page.getByText(admin.email).click();
			await clickRemoveMember(page);
			await page.getByText('Also cancel the 2 invites they sent').click();
			await expect(cancelInvitesCheckbox(page)).toBeChecked();
			await confirmRemoveMember(page);
			await expectToast(page, /User removed successfully/i);
			expect(await pendingInvites(owner.workspaceId)).toBe(0);
			await expect(page.getByText(/^Pending$/)).toHaveCount(0);
		});
	});

	test('are not mentioned when there are none', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using admin = await adminWithInvites(api, owner, 0);
		await withUI(browser, owner, async (page) => {
			await page.getByText(admin.email).click();
			await clickRemoveMember(page);
			await expect(page.getByRole('button', { name: /^Remove$/ })).toBeVisible();
			await expect(cancelInvitesCheckbox(page)).toHaveCount(0);
		});
	});
});
