import { Accessor } from "solid-js";
import { GetApiTokenInfoResponse, ListApiTokensResponse, UserApiToken, WithId } from "~/bindings";

import { createQuery } from "~/hooks/create-query";
import { useAuthState } from "~/hooks/state-hooks";
import { apiTokenKeys, keepPreviousWithin } from "~/hooks/query-keys";
import { createRowMerger } from "~/hooks/row-merger";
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

export const useApiTokensQuery = (page: Accessor<string | undefined>, count: Accessor<string | undefined>) => {
	const [authState] = useAuthState();
	const mergeRows = createRowMerger("id");

	return createQuery<{ tokens: WithId<UserApiToken>[]; totalCount: number }>(() => {
		const auth = authState();
		const p = page();
		const c = count();
		const queryKey = apiTokenKeys.list(p, c);
		return {
			queryKey,
			reconcile: mergeRows(queryKey),
			placeholderData: keepPreviousWithin(queryKey.slice(0, -2)),
			enabled: !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch API tokens" },
			queryFn: async () => {
				const params = new URLSearchParams();
				if (p) params.set("page", p);
				if (c) params.set("count", c);
				const qs = params.size > 0 ? `?${params.toString()}` : "";

				const response = await httpRequest<ListApiTokensResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/user/api-token${qs}`,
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
