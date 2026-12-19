import { createQuery } from "@tanstack/solid-query";
import { Accessor } from "solid-js";
import { ListManagedURLResponse } from "~/bindings";

import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { managedUrlKeys } from "~/hooks/query-keys";
import { keepPreviousRowsIn, listQueryString } from "~/hooks/pagination";
import { httpRequest } from "~/utils/http-request";

/**
 * Lists a domain's managed URLs a page at a time. An optional [subDomain]
 * narrows them on the server to subdomains containing it, case-insensitively.
 */
export const useManagedUrlsQuery = (
	domainId: Accessor<string>,
	page: Accessor<string | undefined>,
	count: Accessor<string | undefined>,
	subDomain?: Accessor<string | undefined>
) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery(() => {
		const auth = authState();
		const wsId = workspaceId();
		const dId = domainId();
		const p = page();
		const c = count();
		const s = subDomain?.();
		return {
			queryKey: managedUrlKeys.page(wsId ?? "", dId, p, c, s),
			placeholderData: keepPreviousRowsIn(wsId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn" && !!dId,
			meta: { errorMessage: "Failed to fetch managed URLs" },
			queryFn: async () => {
				const qs = listQueryString(p, c, { domainId: dId, subDomain: s });
				const response = await httpRequest<ListManagedURLResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/managed-url${qs}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return {
					urls: response.data.urls,
					totalCount: Number(response.headers.get("x-total-count") ?? 0),
				};
			},
		};
	});
};
