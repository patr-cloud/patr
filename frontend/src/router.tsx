import { createRouter, createMemoryHistory } from "@tanstack/solid-router";
import { routeTree } from "~/routeTree.gen";
import { AuthState } from "~/hooks/state-hooks";
import { isServer, getRequestEvent } from "solid-js/web";
import { trackNavigation, viewTransition } from "~/components/motion/navigation";

export interface RouterContext {
	auth: AuthState | null;
}

function getServerUrl(): string {
	const event = getRequestEvent();
	if (event?.request?.url) {
		const url = new URL(event.request.url);
		return url.pathname + url.search;
	}
	return "/";
}

export function createAppRouter() {
	const router = createRouter({
		routeTree,
		context: {
			auth: undefined!,
		},
		// Another resource gets a fresh page. Reused, it would keep the previous one's unsaved edits.
		defaultRemountDeps: ({ params }) => params,
		// Hovering a link loads its page's code, which runs `beforeLoad` as well.
		defaultPreload: "intent",
		defaultViewTransition: viewTransition,
		// Pages start at the top, and going back returns to where they were.
		scrollRestoration: true,
		scrollToTopSelectors: ["main", "page"].map((area) => `[data-scroll-restoration-id="${area}"]`),
		...(isServer
			? {
					history: createMemoryHistory({
						initialEntries: [getServerUrl()],
					}),
				}
			: {}),
	});
	if (!isServer) trackNavigation(router);
	return router;
}

// Type registration - uses ReturnType to avoid calling createRouter at module scope
declare module "@tanstack/solid-router" {
	interface Register {
		router: ReturnType<typeof createAppRouter>;
	}

	interface StaticDataRouteOption {
		/**
		 * For tabs that are routes of their own, such as the workspace settings. Going
		 * between two brings in the content one block after the other, like other tabs.
		 */
		isTab?: boolean;
	}
}
