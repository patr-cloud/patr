import { notFound } from "@tanstack/solid-router";

export const IS_CLOUD = import.meta.env.VITE_CLOUD_MODE === "true";

export const DEPLOYMENT_DOMAIN: string | undefined =
	import.meta.env.VITE_DEPLOYMENT_DOMAIN ?? (IS_CLOUD ? "onpatr.cloud" : undefined);

/**
 * The host of Patr Cloud's registry. Only the cloud build's address: to show
 * the registry's address in either flavour, use `useRegistryHost`.
 */
export const PATR_CLOUD_REGISTRY_HOST = "registry.patr.cloud";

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
