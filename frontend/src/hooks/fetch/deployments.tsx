import { createQuery } from "@tanstack/solid-query";
import { Accessor } from "solid-js";
import { GetDeploymentInfoResponse, ListDeploymentResponse } from "~/bindings";

import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { deploymentKeys } from "~/hooks/query-keys";
import { keepPreviousRowsIn, listQueryString } from "~/hooks/pagination";
import { httpRequest } from "~/utils/http-request";

const DEPLOYING_REFETCH_INTERVAL = 3_000;

/**
 * Lists the workspace's deployments a page at a time. An optional [name]
 * narrows them on the server to names containing it, case-insensitively.
 */
export const useDeploymentsQuery = (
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
			queryKey: deploymentKeys.list(wsId ?? "", p, c, n),
			placeholderData: keepPreviousRowsIn(wsId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch deployments" },
			refetchInterval: (query: { state: { data?: { deployments: { status: string }[] } } }) =>
				query.state.data?.deployments?.some((d) => d.status === "deploying" || d.status === "stopping")
					? DEPLOYING_REFETCH_INTERVAL
					: false,
			queryFn: async () => {
				const response = await httpRequest<ListDeploymentResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/deployment${listQueryString(p, c, { name: n })}`,
					{ method: "GET" }
				);

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return {
					deployments: response.data.deployments,
					totalCount: Number(response.headers.get("x-total-count") ?? 0),
				};
			},
		};
	});
};

export const useDeploymentInfoQuery = (id: Accessor<string>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();

	return createQuery<GetDeploymentInfoResponse>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const deploymentId = id();
		return {
			queryKey: deploymentKeys.detail(wsId ?? "", deploymentId),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn" && !!deploymentId,
			meta: { errorMessage: "Failed to fetch deployment info" },
			refetchInterval: (query: { state: { data?: GetDeploymentInfoResponse } }) =>
				query.state.data?.status === "deploying" || query.state.data?.status === "stopping"
					? DEPLOYING_REFETCH_INTERVAL
					: false,
			queryFn: async () => {
				const response = await httpRequest<GetDeploymentInfoResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/deployment/${deploymentId}`,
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
