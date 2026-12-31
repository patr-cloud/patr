import { createFileRoute, Outlet, redirect } from "@tanstack/solid-router";
import { createSignal } from "solid-js";
import { BgOnboard, createPageMotion } from "~/components";

const AuthLayout = () => {
	const [main, setMain] = createSignal<HTMLElement>();
	createPageMotion(main);

	return (
		<main
			ref={setMain}
			class="min-h-screen w-full bg-secondary flex items-center justify-center p-4 relative overflow-hidden"
		>
			<BgOnboard />
			<Outlet />
		</main>
	);
};

export const Route = createFileRoute("/_logged-out")({
	beforeLoad: ({ context }) => {
		if (context.auth?.type === "LoggedIn") {
			throw redirect({ to: "/" });
		}
	},
	component: AuthLayout,
});
