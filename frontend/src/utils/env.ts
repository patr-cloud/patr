import { notFound } from "@tanstack/solid-router";

export const IS_CLOUD = import.meta.env.VITE_CLOUD_MODE === "true";

export const DEPLOYMENT_DOMAIN: string | undefined =
	import.meta.env.VITE_DEPLOYMENT_DOMAIN ?? (IS_CLOUD ? "onpatr.cloud" : undefined);

/**
 * What the API calls the Patr registry in a deployment's `registry` field, on
 * cloud and self-hosted alike. To show its address, use `useRegistryHost`.
 */
export const PATR_REGISTRY = "registry.patr.cloud";

export function cloudOnly<T>(config: T): T {
	if (IS_CLOUD) {
		return config;
	}
	return {
		beforeLoad: () => {
			throw notFound();
		},
	} as T;
}
