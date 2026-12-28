import { createQuery } from "@tanstack/solid-query";
import { GetApiEnvironmentResponse } from "~/bindings";

import { apiEnvironmentKeys } from "~/hooks/query-keys";
import { IS_CLOUD, PATR_CLOUD_REGISTRY_HOST } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";

/**
 * Fetches `/api/info` once and caches it for the session. Used to read
 * instance-level values the bundle can't know at build time: the self-hosted
 * base domain, and who can sign up. Cached effectively forever via `staleTime:
 * Infinity` since the response only changes on a redeploy.
 *
 * Pass `silent` where the page works without it, to leave out the error toast.
 */
const useApiEnvironmentQuery = (options: { silent?: boolean } = {}) =>
	createQuery<GetApiEnvironmentResponse>(() => ({
		queryKey: apiEnvironmentKeys.all(),
		staleTime: Infinity,
		gcTime: Infinity,
		meta: options.silent ? undefined : { errorMessage: "Failed to fetch API environment" },
		queryFn: async () => {
			const response = await httpRequest<GetApiEnvironmentResponse>(`${import.meta.env.VITE_BASE_URL}/api/info`, {
				method: "GET",
			});
			if (!response.ok) {
				throw new Error("Failed to fetch API environment");
			}
			return response.data;
		},
	}));

/**
 * The host images are pushed to and pulled from: `registry.patr.cloud` on
 * cloud, the instance's own domain on self-hosted. A placeholder until that has
 * loaded.
 */
export const useRegistryHost = () => {
	if (IS_CLOUD) return () => PATR_CLOUD_REGISTRY_HOST;

	const apiEnvironment = useApiEnvironmentQuery();
	return () => {
		// Read through `isSuccess` so a pending fetch doesn't suspend the page.
		const data = apiEnvironment.isSuccess ? apiEnvironment.data : undefined;
		return (data?.deploymentType === "selfHosted" ? data.baseDomain : undefined) ?? "<registry>";
	};
};

/**
 * The address the CLI takes as `--server`: nothing on cloud, where commands
 * need no flag, and the instance's own address on self-hosted. A placeholder
 * until that has loaded.
 */
export const useServerUrl = () => {
	if (IS_CLOUD) return () => undefined;

	const apiEnvironment = useApiEnvironmentQuery();
	return () => {
		// Read through `isSuccess` so a pending fetch doesn't suspend the page.
		const data = apiEnvironment.isSuccess ? apiEnvironment.data : undefined;
		return data?.deploymentType === "selfHosted" ? `https://${data.baseDomain}` : "<server-url>";
	};
};

export default useApiEnvironmentQuery;
