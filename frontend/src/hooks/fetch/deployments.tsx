import { Accessor } from "solid-js";
import { Deployment, GetDeploymentInfoResponse, ListDeploymentResponse, WithId } from "~/bindings";

import { createQuery } from "~/hooks/create-query";
import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { deploymentKeys, keepPreviousWithin } from "~/hooks/query-keys";
import { createRowMerger } from "~/hooks/row-merger";
import { httpRequest } from "~/utils/http-request";

const DEPLOYING_REFETCH_INTERVAL = 3_000;

export const useDeploymentsQuery = (page: Accessor<string | undefined>, count: Accessor<string | undefined>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const mergeRows = createRowMerger("id");

	return createQuery<{ deployments: WithId<Deployment>[]; totalCount: number }>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const p = page();
		const c = count();
		const queryKey = deploymentKeys.list(wsId ?? "", p, c);
		return {
			queryKey,
			reconcile: mergeRows(queryKey),
			placeholderData: keepPreviousWithin(queryKey.slice(0, -2)),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn",
			meta: { errorMessage: "Failed to fetch deployments" },
			refetchInterval: (query: { state: { data?: { deployments: { status: string }[] } } }) =>
				query.state.data?.deployments?.some((d) => d.status === "deploying" || d.status === "stopping")
					? DEPLOYING_REFETCH_INTERVAL
					: false,
			queryFn: async () => {
				const params = new URLSearchParams();
				if (p) params.set("page", p);
				if (c) params.set("count", c);
				const qs = params.size > 0 ? `?${params.toString()}` : "";

				const response = await httpRequest<ListDeploymentResponse>(
					`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/deployment${qs}`,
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
