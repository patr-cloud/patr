import {
	test,
	expect,
	newContext,
	createUserAccount,
	createUserWithWorkspace,
	addMemberToWorkspace,
	listRolesAPI,
	getOwnUserId,
	loginAs,
	removeMemberAPI,
	sql,
} from '@/prelude';
import type { ApiClient } from '@/prelude';
import {
	openMembersPage,
	removeRoleChip,
	addRoleViaChipDropdown,
	saveMemberRoles,
	cancelMemberRolesEdit,
	clickRemoveMember,
	selectPerson,
	expectToast,
	personRow,
} from '@/helpers/ui/member';
import { pickFromDropdown } from '@/helpers/ui/dropdown';
import { answerLeaveModal, refocusTab } from '@/helpers/ui/workspace';

// Member role-assignment at the API layer (set roles, empty→remove, nonexistent
// roleId, cross-workspace role) lives in the Rust API suite
// (api/tests/api/workspace/rbac/mod.rs). Here we cover the member roles editor UI.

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

test.describe('member > roles [UI]', () => {
	test('adds a role via the chip dropdown and persists it', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const r2 = roles.find((r) => /Deployment: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			await page.getByText(invitee.email).click();
			await addRoleViaChipDropdown(page, r2.name);
			await saveMemberRoles(page);
			await expectToast(page, /Roles updated successfully/i);
		});
		const inviteeId = await getOwnUserId(api, invitee);
		const rows = await sql<{ role_id: string }>(
			`SELECT rb.role_id
			   FROM role_binding rb
			   JOIN workspace_user wu ON wu.actor_id = rb.actor_id
			  WHERE rb.workspace_id = $1 AND wu.user_id = $2`,
			[owner.workspaceId, inviteeId],
		);
		expect(rows.length).toBe(2);
	});

	test('removes a role chip and persists the deletion', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const r2 = roles.find((r) => /Deployment: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id, r2.id]);
		await withUI(browser, owner, async (page) => {
			await page.getByText(invitee.email).click();
			await removeRoleChip(page, r2.name);
			await saveMemberRoles(page);
			await expectToast(page, /Roles updated successfully/i);
		});
		const inviteeId = await getOwnUserId(api, invitee);
		const rows = await sql<{ role_id: string }>(
			`SELECT rb.role_id
			   FROM role_binding rb
			   JOIN workspace_user wu ON wu.actor_id = rb.actor_id
			  WHERE rb.workspace_id = $1 AND wu.user_id = $2`,
			[owner.workspaceId, inviteeId],
		);
		expect(rows.length).toBe(1);
	});

	test('discards local edits when Discard is clicked', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			await page.getByText(invitee.email).click();
			await removeRoleChip(page, r1.name);
			await cancelMemberRolesEdit(page);
		});
		const inviteeId = await getOwnUserId(api, invitee);
		// Membership row: workspace_user is one row per member now; the grant
		// itself lives in role_binding.
		const rows = await sql(
			`SELECT rb.id
			   FROM role_binding rb
			   JOIN workspace_user wu ON wu.actor_id = rb.actor_id
			  WHERE rb.workspace_id = $1 AND wu.user_id = $2`,
			[owner.workspaceId, inviteeId],
		);
		expect(rows.length).toBe(1);
	});

	test("a half-edited role doesn't follow you to the next person", async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using first = await createUserAccount(api);
		await using second = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const r2 = roles.find((r) => /Deployment: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, first, [r1.id]);
		await addMemberToWorkspace(api, owner, owner.workspaceId, second, [r1.id]);
		await withUI(browser, owner, async (page) => {
			const addRow = page.getByPlaceholder('Select a role').first();
			const done = page.getByRole('button', { name: 'Done', exact: true });

			// Neither counts as an unsaved change yet: a role picked in the add row
			// but not added, and a role's row left open.
			await selectPerson(page, first.email);
			await pickFromDropdown(page, addRow, r2.name);
			await page.getByRole('button', { name: 'Edit', exact: true }).click();
			await expect(done).toBeVisible();

			await selectPerson(page, second.email);
			await expect(page.getByRole('button', { name: `Remove ${r1.name}` })).toBeVisible();
			await expect(done).toHaveCount(0);
			await expect(addRow).toHaveValue('');
		});
	});

	test('links the "create a new role" hint to /workspace/roles/new', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		await using invitee = await createUserAccount(api);
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const r1 = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		await addMemberToWorkspace(api, owner, owner.workspaceId, invitee, [r1.id]);
		await withUI(browser, owner, async (page) => {
			await page.getByText(invitee.email).click();
			const link = page.getByRole('link', { name: /create a new role/i });
			await expect(link).toHaveAttribute('href', '/workspace/roles/new');
		});
	});
});

// The editor's state belongs to one person. The selection moves without a click
// when the page changes or the person is removed elsewhere, and saving then would
// write one person's roles to another.
test.describe('member > unsaved access edits [UI]', () => {
	const PAGE_SIZE = 2;

	// Six people, two to a page, listed by user id: whichever page the owner is on,
	// the other two hold only members.
	async function twoPagesOfMembers(
		api: ApiClient,
		owner: Awaited<ReturnType<typeof createUserWithWorkspace>>,
	) {
		const roles = await listRolesAPI(api, owner, owner.workspaceId);
		const held = roles.find((r) => /Deployment: Viewer/i.test(r.name))!;
		const extra = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
		const people = [{ id: await getOwnUserId(api, owner), email: owner.email }];
		for (let i = 0; i < 5; i++) {
			const member = await createUserAccount(api);
			await addMemberToWorkspace(api, owner, owner.workspaceId, member, [held.id]);
			people.push({ id: await getOwnUserId(api, member), email: member.email });
		}
		people.sort((a, b) => (a.id < b.id ? -1 : 1));
		const [first, second] = [0, 1, 2]
			.map((page) => ({
				page,
				people: people.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE),
			}))
			.filter(({ people }) => people.every((person) => person.email !== owner.email));
		return { first, second, held, extra };
	}

	async function openPage(page: import('@playwright/test').Page, index: number, email: string) {
		await page.goto(`/workspace/members?count=${PAGE_SIZE}&page=${index}`, {
			waitUntil: 'domcontentloaded',
		});
		await personRow(page, email).click();
		await expect(page.getByRole('button', { name: /^Remove member$/ })).toBeVisible();
	}

	test('@racy are dropped when the page changes', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const { first, second, extra } = await twoPagesOfMembers(api, owner);
		await withUI(browser, owner, async (page) => {
			await openPage(page, first.page, first.people[1].email);
			await addRoleViaChipDropdown(page, extra.name);
			await page
				.getByRole('button', { name: `Page ${second.page + 1}`, exact: true })
				.click();
			// By its heading: the editor has an "Unsaved changes" label of its own.
			await expect(page.getByRole('heading', { name: 'Unsaved changes' })).toBeVisible();
			await answerLeaveModal(page, 'Leave');

			await expect(personRow(page, second.people[0].email)).toBeVisible();
			await expect(page.getByText(/^Unsaved changes$/)).toBeHidden();
			await expect(page.getByRole('button', { name: /^Save Changes$/ })).toBeDisabled();
			await expect(page.getByRole('button', { name: `Remove ${extra.name}` })).toBeHidden();
		});
	});

	test('are dropped when the person is removed elsewhere', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const { first, extra } = await twoPagesOfMembers(api, owner);
		await withUI(browser, owner, async (page) => {
			await openPage(page, first.page, first.people[1].email);
			await addRoleViaChipDropdown(page, extra.name);
			await removeMemberAPI(api, owner, owner.workspaceId, first.people[1].id);
			await refocusTab(page, /\/rbac\/user\?/);

			await expect(personRow(page, first.people[1].email)).toBeHidden();
			await expect(page.getByText(/^Unsaved changes$/)).toBeHidden();
			await expect(page.getByRole('button', { name: `Remove ${extra.name}` })).toBeHidden();
		});
	});

	test('a remove confirmation does not move to the next person', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const { first, second } = await twoPagesOfMembers(api, owner);
		await withUI(browser, owner, async (page) => {
			const confirmation = page.getByText(/^Remove .* from this workspace\?$/);
			await openPage(page, first.page, first.people[1].email);
			await clickRemoveMember(page);
			await expect(confirmation).toBeVisible();
			await page
				.getByRole('button', { name: `Page ${second.page + 1}`, exact: true })
				.click();

			await expect(personRow(page, second.people[0].email)).toBeVisible();
			await expect(page.getByRole('button', { name: /^Remove member$/ })).toBeVisible();
			await expect(confirmation).toBeHidden();
		});
	});

	test('survive a refetch, in the table and in an open row', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const { first, held, extra } = await twoPagesOfMembers(api, owner);
		await withUI(browser, owner, async (page) => {
			await openPage(page, first.page, first.people[1].email);

			// A row open for editing keeps what was picked in it.
			await page.getByRole('button', { name: /^Edit$/ }).click();
			const editor = page.getByPlaceholder('Select a role').last();
			await expect(editor).toHaveValue(held.name);
			await pickFromDropdown(page, editor, extra.name);
			await refocusTab(page, /\/rbac\/user\?/);
			await expect(editor).toHaveValue(extra.name);

			await page.getByRole('button', { name: /^Done$/ }).click();
			await refocusTab(page, /\/rbac\/user\?/);
			await expect(page.getByText(/^Unsaved changes$/)).toBeVisible();
			await expect(page.getByRole('button', { name: `Remove ${extra.name}` })).toBeVisible();
		});
	});
});
