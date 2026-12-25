import type { ApiClient } from '@/helpers/api';
import { toGrants } from '@/helpers/api/rbac';
import { scopedTo, type RoleGrant } from '@/helpers/api/rbac';
import { randomIPv4 } from '@/helpers/ip';
import { DEBUG_OTP, TURNSTILE_TOKEN } from '@/helpers/config';

export type User = {
	password: string;
	email: string;
	firstName: string;
	lastName: string;
	accessToken: string;
	refreshToken: string;
	clientIp: string;
};

export type UserHandle = User & AsyncDisposable;

export type PendingSignup = {
	password: string;
	email: string;
	firstName: string;
	lastName: string;
	clientIp: string;
};

// Calls /auth/sign-up only — no /auth/join. Used by tests that drive the
// confirm-signup flow through the UI and need a pending user_to_sign_up row.
// The password isn't sent: it's for whoever finishes the sign-up to use.
// Retries on 429 with a fresh IP — the per-IP rate-limit bucket can be stale
// from a prior test that hit it; a fresh IP gives us a fresh bucket.
export async function createPendingSignup(
	api: ApiClient,
	overrides: Partial<PendingSignup> = {},
): Promise<PendingSignup> {
	const suffix = crypto.randomUUID().replace(/-/g, '').slice(0, 12);
	const password = overrides.password ?? 'E2eTest!1Password';
	const email = overrides.email ?? `e2euser${suffix}@example.com`;
	const firstName = overrides.firstName ?? 'E2E';
	// Unique per user: the member-search dropdown renders the name (never the
	// email), so a shared 'E2E User' would make every result row look alike.
	const lastName = overrides.lastName ?? `User${suffix}`;
	const explicitIp = overrides.clientIp;

	let lastErr: unknown;
	for (let attempt = 1; attempt <= 4; attempt++) {
		const clientIp = explicitIp ?? randomIPv4();
		try {
			await api.request('POST', '/auth/sign-up', {
				clientIp,
				body: {
					email,
					firstName,
					lastName,
					cfTurnstileToken: TURNSTILE_TOKEN,
				},
			});
			return { password, email, firstName, lastName, clientIp };
		} catch (err) {
			lastErr = err;
			// Only retry on 429. If caller pinned an IP, don't change it.
			if (explicitIp || !String(err).includes('429')) throw err;
			await new Promise((r) => setTimeout(r, 150 * attempt));
		}
	}
	throw lastErr ?? new Error('createPendingSignup: exhausted retries');
}

// Creates a verified user AND a workspace, so the frontend's _workspaced
// route group renders the dashboard rather than the inline create-workspace
// screen. Use this when the test needs a workspace-scoped page to load.
export async function createUserWithWorkspace(
	api: ApiClient,
	overrides: Partial<PendingSignup> = {},
): Promise<UserHandle & { workspaceId: string; workspaceName: string }> {
	const user = await createUserAccount(api, overrides);
	const workspaceName = `wks-${crypto.randomUUID().replace(/-/g, '').slice(0, 12)}`;
	const resp = await api.request<{ id: string }>('POST', '/workspace', {
		token: user.accessToken,
		clientIp: user.clientIp,
		body: { name: workspaceName },
	});
	return Object.assign(user, { workspaceId: resp.id, workspaceName });
}

// Creates a verified user and N named workspaces. Names are passed in so the
// caller knows what to switch to in the UI without race-prone DB lookups.
// First workspace becomes the active one (matches the frontend's auto-select-
// first behavior on _workspaced load).
export async function createUserWithWorkspaces(
	api: ApiClient,
	names: string[],
): Promise<UserHandle & { workspaces: { id: string; name: string }[] }> {
	if (names.length === 0) {
		throw new Error('createUserWithWorkspaces: provide at least one name');
	}
	const user = await createUserAccount(api);
	const workspaces: { id: string; name: string }[] = [];
	for (const name of names) {
		const resp = await api.request<{ id: string }>('POST', '/workspace', {
			token: user.accessToken,
			clientIp: user.clientIp,
			body: { name },
		});
		workspaces.push({ id: resp.id, name });
	}
	return Object.assign(user, { workspaces });
}

// Resolves a user's UUID via GET /user (using their own token). Cheaper than
// touching the DB and avoids leaking id into every UserHandle.
export async function getOwnUserId(
	api: ApiClient,
	user: { accessToken: string; clientIp: string },
): Promise<string> {
	const me = await api.request<{ id: string }>('GET', '/user', {
		token: user.accessToken,
		clientIp: user.clientIp,
	});
	return me.id;
}

// Invites an email to `workspaceId` with the given role grants. Bare role ids
// are granted at the workspace root; pass full RoleGrants to scope one to
// specific resources.
export async function inviteToWorkspace(
	api: ApiClient,
	inviter: { accessToken: string; clientIp: string },
	workspaceId: string,
	email: string,
	roles: (string | RoleGrant)[],
): Promise<{ id: string; acceptPath: string }> {
	const invite = await api.request<{ id: string; acceptUrl: string }>(
		'POST',
		`/workspace/${workspaceId}/rbac/user/invite`,
		{
			token: inviter.accessToken,
			clientIp: inviter.clientIp,
			body: { email, roles: toGrants(workspaceId, roles) },
		},
	);
	const { pathname, search } = new URL(invite.acceptUrl);
	return { id: invite.id, acceptPath: `${pathname}${search}` };
}

// Adds an existing user to `workspaceId` with the given role grants, as in
// `inviteToWorkspace`.
//
// Membership comes from accepting an invite — updating a user's roles only
// works on someone who is already a member — so the invite carries the grants
// and acceptance mints the bindings.
export async function addMemberToWorkspace(
	api: ApiClient,
	owner: { accessToken: string; clientIp: string },
	workspaceId: string,
	invitee: { accessToken: string; clientIp: string; email: string },
	roles: (string | RoleGrant)[],
): Promise<void> {
	const invite = await inviteToWorkspace(api, owner, workspaceId, invitee.email, roles);
	await api.request('POST', '/user/workspace-invite/accept', {
		token: invitee.accessToken,
		clientIp: invitee.clientIp,
		body: { inviteId: invite.id },
	});
}

// Creates a second user, creates a role in owner's workspace with the given
// permissions, adds the user as a member with that role — granted at
// `resourceIds` (the workspace root by default). This is the cornerstone of
// all RBAC enforcement tests.
export async function createSecondMemberWithRole(
	api: ApiClient,
	owner: UserHandle & { workspaceId: string },
	permissions: string[],
	resourceIds?: string[],
): Promise<UserHandle & { roleId: string }> {
	const invitee = await createUserAccount(api);
	const roleName = `e2e-role-${crypto.randomUUID().slice(0, 8)}`;
	const role = await api.request<{ id: string }>(
		'POST',
		`/workspace/${owner.workspaceId}/rbac/role`,
		{
			token: owner.accessToken,
			clientIp: owner.clientIp,
			body: {
				name: roleName,
				description: roleName,
				permissions,
			},
		},
	);
	await addMemberToWorkspace(
		api,
		owner,
		owner.workspaceId,
		invitee,
		scopedTo(role.id, resourceIds ?? [owner.workspaceId]),
	);
	return Object.assign(invitee, { roleId: role.id });
}

// Creates a second user with NO roles in the workspace (still a valid user,
// just not a workspace member).
export async function createSecondUserNoMembership(api: ApiClient): Promise<UserHandle> {
	return createUserAccount(api);
}

export async function createUserAccount(
	api: ApiClient,
	overrides: Partial<PendingSignup> = {},
): Promise<UserHandle> {
	const { password, email, firstName, lastName, clientIp } = await createPendingSignup(
		api,
		overrides,
	);

	const tokens = await api.request<{ accessToken: string; refreshToken: string }>(
		'POST',
		'/auth/join',
		{
			clientIp,
			body: {
				email,
				password,
				verificationToken: DEBUG_OTP,
				cfTurnstileToken: TURNSTILE_TOKEN,
			},
		},
	);

	const handle: UserHandle = {
		password,
		email,
		firstName,
		lastName,
		clientIp,
		accessToken: tokens.accessToken,
		refreshToken: tokens.refreshToken,
		async [Symbol.asyncDispose]() {
			// Best-effort logout. The API doesn't expose user-deletion to the user
			// themselves, so the row stays in the DB until the next `just e2e-down`
			// wipes the volume. That's fine — emails are random per test.
			try {
				await api.request('POST', '/auth/sign-out', {
					token: handle.accessToken,
					clientIp,
				});
			} catch {
				// ignore — token may already be expired, user already gone, etc.
			}
		},
	};

	return handle;
}
