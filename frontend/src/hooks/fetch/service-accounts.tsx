import { createQuery } from "@tanstack/solid-query";
import { Accessor } from "solid-js";
import { GetServiceAccountInfoResponse, ListServiceAccountsResponse } from "~/bindings";

import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { serviceAccountKeys } from "~/hooks/query-keys";
import { keepPreviousRowsIn, listQueryString } from "~/hooks/pagination";
import { httpRequest } from "~/utils/http-request";

/**
 * Lists the workspace's service accounts a page at a time. An optional search
 * [q] narrows them on the server to names or descriptions containing it,
 * case-insensitively.
 */
export const useServiceAccountsQuery = (
	page: Accessor<string | undefined>,
	count: Accessor<string | undefined>,
	q?: Accessor<string | undefined>
) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery(() => {
		const auth = authState();
		const wsId = workspaceId();
		const p = page();
		const c = count();
		const s = q?.();
		return {
			queryKey: serviceAccountKeys.list(wsId ?? "", p, c, s),
			placeholderData: keepPreviousRowsIn(wsId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch service accounts" },
			queryFn: async () => {
				const response = await httpRequest<ListServiceAccountsResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/service-account${listQueryString(p, c, s)}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return {
					serviceAccounts: response.data.serviceAccounts || [],
					totalCount: Number(response.headers.get("x-total-count") ?? 0),
				};
			},
		};
	});
};

export const useServiceAccountQuery = (id: Accessor<string>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery<GetServiceAccountInfoResponse>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const serviceAccountId = id();
		return {
			queryKey: serviceAccountKeys.detail(wsId ?? "", serviceAccountId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn" && !!serviceAccountId,
			meta: { errorMessage: "Failed to fetch service account info" },
			queryFn: async () => {
				const response = await httpRequest<GetServiceAccountInfoResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/service-account/${serviceAccountId}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return response.data;
			},
		};
	});
};
