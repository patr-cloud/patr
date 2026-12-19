import { createQuery } from "@tanstack/solid-query";
import { Accessor } from "solid-js";
import { GetDomainInfoInWorkspaceResponse } from "~/bindings";

import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { domainKeys } from "~/hooks/query-keys";
import { keepPreviousRowsIn, listQueryString } from "~/hooks/pagination";
import { httpRequest } from "~/utils/http-request";

export type WorkspaceDomain = {
	id: string;
	name: string;
	isVerified: boolean;
};

type GetDomainsForWorkspaceResponse = {
	domains: WorkspaceDomain[];
};

/**
 * Lists the workspace's domains a page at a time. An optional [name] narrows
 * them on the server to full domain names containing it, case-insensitively.
 */
export const useDomainsQuery = (
	page: Accessor<string | undefined>,
	count: Accessor<string | undefined>,
	name?: Accessor<string | undefined>
) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery(() => {
		const auth = authState();
		const wsId = workspaceId();
		const p = page();
		const c = count();
		const n = name?.();
		return {
			queryKey: domainKeys.list(wsId ?? "", p, c, n),
			placeholderData: keepPreviousRowsIn(wsId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch domains" },
			queryFn: async () => {
				const response = await httpRequest<GetDomainsForWorkspaceResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/domain${listQueryString(p, c, { name: n })}`,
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
