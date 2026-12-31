import { Accessor } from "solid-js";
import { GetDomainInfoInWorkspaceResponse } from "~/bindings";

import { createQuery } from "~/hooks/create-query";
import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { domainKeys, keepPreviousWithin } from "~/hooks/query-keys";
import { createRowMerger } from "~/hooks/row-merger";
import { httpRequest } from "~/utils/http-request";

export type WorkspaceDomain = {
	id: string;
	name: string;
	isVerified: boolean;
};

type GetDomainsForWorkspaceResponse = {
	domains: WorkspaceDomain[];
};

export const useDomainsQuery = (page: Accessor<string | undefined>, count: Accessor<string | undefined>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const mergeRows = createRowMerger("id");

	return createQuery<{ domains: WorkspaceDomain[]; totalCount: number }>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const p = page();
		const c = count();
		const queryKey = domainKeys.list(wsId ?? "", p, c);
		return {
			queryKey,
			reconcile: mergeRows(queryKey),
			placeholderData: keepPreviousWithin(queryKey.slice(0, -2)),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch domains" },
			queryFn: async () => {
				const params = new URLSearchParams();
				if (p) params.set("page", p);
				if (c) params.set("count", c);
				const qs = params.size > 0 ? `?${params.toString()}` : "";

				const response = await httpRequest<GetDomainsForWorkspaceResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/domain${qs}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return {
					domains: response.data.domains || [],
					totalCount: Number(response.headers.get("x-total-count") ?? 0),
				};
			},
		};
	});
};

export const useDomainInfoQuery = (id: Accessor<string>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery<GetDomainInfoInWorkspaceResponse>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const domainId = id();
		return {
			queryKey: domainKeys.detail(wsId ?? "", domainId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn" && !!domainId,
			meta: { errorMessage: "Failed to fetch domain info" },
			queryFn: async () => {
				const response = await httpRequest<GetDomainInfoInWorkspaceResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/domain/${domainId}`,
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
