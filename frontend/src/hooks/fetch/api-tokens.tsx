import { createQuery, keepPreviousData } from "@tanstack/solid-query";
import { Accessor } from "solid-js";
import { GetApiTokenInfoResponse, ListApiTokensResponse } from "~/bindings";

import { useAuthState } from "~/hooks/state-hooks";
import { apiTokenKeys } from "~/hooks/query-keys";
import { listQueryString } from "~/hooks/pagination";
import { httpRequest } from "~/utils/http-request";

export const useApiTokenInfoQuery = (id: Accessor<string>) => {
	const [authState] = useAuthState();

	return createQuery<GetApiTokenInfoResponse>(() => {
		const auth = authState();
		const tokenId = id();
		return {
			queryKey: apiTokenKeys.detail(tokenId),
			enabled: !!auth && auth.type === "LoggedIn" && !!tokenId,
			meta: { errorMessage: "Failed to fetch API token info" },
			queryFn: async () => {
				const response = await httpRequest<GetApiTokenInfoResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/user/api-token/${tokenId}`,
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

/**
 * Lists the user's API tokens a page at a time. An optional [name] narrows
 * them on the server to names containing it, case-insensitively.
 */
export const useApiTokensQuery = (
	page: Accessor<string | undefined>,
	count: Accessor<string | undefined>,
	name?: Accessor<string | undefined>
) => {
	const [authState] = useAuthState();

	return createQuery(() => {
		const auth = authState();
		const p = page();
		const c = count();
		const n = name?.();
		return {
			queryKey: apiTokenKeys.list(p, c, n),
			// Tokens belong to the user, not a workspace, so there's no
			// workspace to keep the previous rows within.
			placeholderData: keepPreviousData,
			enabled: !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch API tokens" },
			queryFn: async () => {
				const response = await httpRequest<ListApiTokensResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/user/api-token${listQueryString(p, c, { name: n })}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return {
					tokens: response.data.tokens,
					totalCount: Number(response.headers.get("x-total-count") ?? 0),
				};
			},
		};
	});
};
