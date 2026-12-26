/** Where an invite waits while the user logs in or signs up. */
const PENDING_INVITE_KEY = "pendingWorkspaceInvite";

export interface PendingInvite {
	inviteId: string;
	/** The invited address. Links sent before it was added to them don't have it. */
	email?: string;
}

/** Remembers an invite in this tab, for the user to come back to once they're logged in. */
export function stashPendingInvite(invite: PendingInvite): void {
	try {
		sessionStorage.setItem(PENDING_INVITE_KEY, JSON.stringify(invite));
	} catch {
		// ignore storage failures
	}
}

/** The invite waiting in this tab, if there is one. */
export function readPendingInvite(): PendingInvite | null {
	try {
		return JSON.parse(sessionStorage.getItem(PENDING_INVITE_KEY) ?? "null") as PendingInvite | null;
	} catch {
		return null;
	}
}

export function clearPendingInvite(): void {
	try {
		sessionStorage.removeItem(PENDING_INVITE_KEY);
	} catch {
		// ignore storage failures
	}
}
