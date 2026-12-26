import { createQuery } from "@tanstack/solid-query";
import { ListUserWorkspaceInvitesResponse } from "~/bindings/ListUserWorkspaceInvitesResponse";
import { ListWorkspaceInvitesResponse } from "~/bindings/ListWorkspaceInvitesResponse";

import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { inviteKeys, userInviteKeys } from "~/hooks/query-keys";
import { httpRequest } from "~/utils/http-request";

/**
 * Fetch the pending invites for the current workspace. Requires the caller to
 * have the "view roles" permission (same as the member list).
 */
export const useInvitesQuery = () => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery(() => {
		const auth = authState();
		const wsId = workspaceId();
		return {
			queryKey: inviteKeys.list(wsId ?? ""),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch invites" },
			queryFn: async () => {
				const response = await httpRequest<ListWorkspaceInvitesResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/rbac/user/invite`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return response.data.invites;
			},
		};
	});
};

/** Fetch the invites sent to the logged-in user that they can still accept. */
export const useUserInvitesQuery = () => {
	const [authState] = useAuthState();

	return createQuery(() => {
		const auth = authState();
		return {
			queryKey: userInviteKeys.list(),
			enabled: !!auth && auth.type === "LoggedIn",
			// Someone without a workspace waits on this list for an invite to show up.
			refetchInterval: 30_000,
			// Keeps the rows in place on a refetch, so it can't swallow a click on one.
			reconcile: "id",
			queryFn: async () => {
				const response = await httpRequest<ListUserWorkspaceInvitesResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/user/workspace-invite`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return response.data.invites;
			},
		};
	});
};
