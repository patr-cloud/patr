import { createFileRoute, Outlet, useLocation } from "@tanstack/solid-router";
import { createEffect, createSignal, ErrorBoundary, Match, on, Switch } from "solid-js";
import { useWorkspacesQuery, useUserPermissionsQuery } from "~/hooks/fetch";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import {
	Alert,
	Button,
	ButtonVariant,
	ErrorState,
	NoWorkspace,
	Presence,
	Sidebar,
	createPageMotion,
} from "~/components";
import { useSidebar } from "~/components/sidebar/context";

const WorkspacedLayout = () => {
	const workspacesQuery = useWorkspacesQuery();
	useUserPermissionsQuery();
	const location = useLocation();
	const [workspaceId, setWorkspaceId] = useLastWorkspaceId();
	const sidebar = useSidebar();
	const [pageArea, setPageArea] = createSignal<HTMLElement>();
	createPageMotion(pageArea);

	createEffect(() => {
		if (!workspacesQuery.isPending) {
			const ws = workspacesQuery.data?.workspaces;
			if (ws && ws.length > 0) {
				if (!workspaceId()) {
					setWorkspaceId(ws[0].id);
				} else if (!ws.some((w) => w.id === workspaceId())) {
					// The cookie points at a workspace the user is no longer in
					// (removed by an owner, deleted, or never existed). Fall back to
					// the first workspace we DO have access to so the rest of the
					// tree doesn't 403 on every query.
					setWorkspaceId(ws[0].id);
				}
			} else if (ws && workspaceId()) {
				// Same, with nothing to fall back to.
				setWorkspaceId(null);
			}
		}
	});

	// Close the mobile sidebar whenever the route changes.
	createEffect(
		on(
			() => location().pathname,
			() => sidebar.setMobileOpen(false)
		)
	);

	const hasNoWorkspace = () => !workspacesQuery.isPending && workspacesQuery.data?.workspaces.length === 0;

	// With a workspace already selected, the pages work without the list.
	const failedToLoad = () =>
		!workspaceId() && workspacesQuery.dataUpdatedAt === 0 && workspacesQuery.errorUpdateCount > 0;

	return (
		<div class="flex h-full">
			<Sidebar />
			<Presence when={sidebar.isMobileOpen()}>
				<div
					class="fixed inset-0 bg-black/50 z-30 md:hidden"
					onClick={() => sidebar.setMobileOpen(false)}
					aria-hidden="true"
				/>
			</Presence>
			<div
				ref={setPageArea}
				class="flex-1 min-w-0 overflow-x-hidden overflow-y-auto"
				data-scroll-area
				data-scroll-restoration-id="page"
			>
				<ErrorBoundary
					fallback={(err) => (
						<div class="flex items-center justify-center h-full">
							<ErrorState message={`Something went wrong: ${err.message}`} />
						</div>
					)}
				>
					<Switch fallback={<Outlet />}>
						<Match when={failedToLoad()}>
							<div class="flex flex-col items-center justify-center gap-4 h-full p-8 animate-fade-in">
								<Alert message="Couldn't load your workspaces." type="error" />
								<Button
									variant={ButtonVariant.Outlined}
									loading={workspacesQuery.isFetching}
									loadingContent={() => <span>Trying...</span>}
									onClick={() => void workspacesQuery.refetch()}
								>
									Try again
								</Button>
							</div>
						</Match>
						<Match when={hasNoWorkspace()}>
							<NoWorkspace />
						</Match>
					</Switch>
				</ErrorBoundary>
			</div>
		</div>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced")({
	component: WorkspacedLayout,
});
