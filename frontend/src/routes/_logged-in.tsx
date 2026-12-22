import { createFileRoute, Outlet, redirect } from "@tanstack/solid-router";
import { createSignal } from "solid-js";
import { TopBar, createPageMotion } from "~/components";
import { SidebarContext } from "~/components/sidebar/context";

const LoggedInLayout = () => {
	// The sidebar's open/close state lives here — above both the workspaced
	// layout that renders the sidebar and the topbar that toggles it — so the
	// topbar's mobile menu button can drive the sidebar in the workspaced zone.
	const [isMobileOpen, setMobileOpen] = createSignal(false);
	const [main, setMain] = createSignal<HTMLElement>();
	createPageMotion(main);

	const sidebarCtx = {
		isMobileOpen,
		setMobileOpen,
		toggleMobile: () => setMobileOpen(!isMobileOpen()),
	};

	return (
		<SidebarContext.Provider value={sidebarCtx}>
			<div class="bg-secondary w-full h-screen flex flex-col">
				<TopBar />
				<main
					ref={setMain}
					class="flex-1 min-h-0 overflow-x-hidden overflow-y-auto"
					data-scroll-area
					data-scroll-restoration-id="main"
				>
					<Outlet />
				</main>
			</div>
		</SidebarContext.Provider>
	);
};

export const Route = createFileRoute("/_logged-in")({
	beforeLoad: ({ context }) => {
		if (!context.auth || context.auth.type === "LoggedOut") {
			throw redirect({ to: "/login" });
		}
	},
	component: LoggedInLayout,
});
