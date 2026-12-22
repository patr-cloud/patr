import { createRootRouteWithContext, Outlet } from "@tanstack/solid-router";
import type { RouterContext } from "~/router";
import { createPageMotion } from "~/components";
import NotFound from "./-not-found";

export const Route = createRootRouteWithContext<RouterContext>()({
	component: () => {
		// Where the layouts themselves swap, such as when logging in.
		createPageMotion(() => document.getElementById("app") ?? undefined);
		return <Outlet />;
	},
	notFoundComponent: NotFound,
});
