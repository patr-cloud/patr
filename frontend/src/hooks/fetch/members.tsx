import { Accessor } from "solid-js";
import { RoleBindingGrant } from "~/bindings/RoleBindingGrant";
import { ListUsersInWorkspaceResponse } from "~/bindings/ListUsersInWorkspaceResponse";

import { createQuery } from "~/hooks/create-query";
import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { keepPreviousWithin, memberKeys } from "~/hooks/query-keys";
import { createRowMerger } from "~/hooks/row-merger";
import { httpRequest } from "~/utils/http-request";

export type WorkspaceMember = {
	userId: string;
	firstName: string;
	lastName: string;
	fullName: string;
	email: string;
	grants: RoleBindingGrant[];
	/**
	 * True for the workspace's super-admin. They hold access directly on the
	 * workspace rather than through a role, so the UI hides the Edit/Remove
	 * controls for them.
	 */
	isOwner: boolean;
};

export const useMembersQuery = (page: Accessor<string | undefined>, count: Accessor<string | undefined>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const mergeRows = createRowMerger("userId");

	return createQuery<{ members: WorkspaceMember[]; totalCount: number }>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const p = page();
		const c = count();
		const queryKey = memberKeys.list(wsId ?? "", p, c);
		return {
			queryKey,
			reconcile: mergeRows(queryKey),
			placeholderData: keepPreviousWithin(queryKey.slice(0, -2)),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch members" },
			queryFn: async () => {
				const params = new URLSearchParams();
				if (p) params.set("page", p);
				if (c) params.set("count", c);
				const qs = params.size > 0 ? `?${params.toString()}` : "";

				const response = await httpRequest<ListUsersInWorkspaceResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/rbac/user${qs}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				const totalCount = Number(response.headers.get("x-total-count") ?? 0);

				const members: WorkspaceMember[] = response.data.users.map((user) => ({
					userId: user.id,
					firstName: user.firstName,
					lastName: user.lastName,
					fullName: `${user.firstName} ${user.lastName}`.trim(),
					email: user.email,
					grants: user.roleBindings,
					isOwner: user.isOwner,
				}));

				return { members, totalCount };
			},
		};
	});
};
