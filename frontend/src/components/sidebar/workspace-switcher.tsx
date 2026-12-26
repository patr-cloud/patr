import { Link as RouterLink } from "@tanstack/solid-router";
import { FiSettings } from "solid-icons/fi";
import { createSignal, createUniqueId, For, Show } from "solid-js";
import { Initials, Link, Presence } from "~/components";
import { useDismiss } from "~/hooks";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useWorkspacesQuery } from "~/hooks/fetch";

const WorkspaceSwitcher = () => {
	const [workspaceId, setWorkspaceId] = useLastWorkspaceId();
	const [workspaceRef, setWorkspaceRef] = createSignal<HTMLDivElement>();
	const [showSwitcher, setShowSwitcher] = createSignal(false);
	const currentNameId = createUniqueId();
	useDismiss(workspaceRef, showSwitcher, () => setShowSwitcher(false));

	const workspacesQuery = useWorkspacesQuery();

	const currentWorkspaceInfo = () => {
		const workspaces = workspacesQuery.data?.workspaces || [];
		return workspaces.find((ws) => ws.id === workspaceId());
	};

	return (
		<div class="relative select-none" ref={setWorkspaceRef}>
			<div
				class={`interactive-flat flex items-center rounded-xs w-full hover:bg-secondary-medium cursor-pointer ${
					showSwitcher() ? "bg-secondary-medium" : "bg-secondary-dark"
				}`}
			>
				<button
					type="button"
					aria-label="Switch workspace"
					aria-describedby={currentNameId}
					aria-expanded={showSwitcher()}
					onClick={() => setShowSwitcher(!showSwitcher())}
					class="interactive flex flex-1 min-w-0 items-center py-sm pl-md rounded-xs cursor-pointer"
				>
					{/* Keyed, so the new workspace fades in when you switch. */}
					<Show when={currentWorkspaceInfo()?.id ?? "none"} keyed>
						{(_id) => (
							<span class="flex items-center min-w-0 animate-fade-in">
								<Initials
									firstName={() => currentWorkspaceInfo()?.name ?? ".."}
									size="lg"
									class="mr-3 shrink-0 bg-secondary!"
								/>
								<p id={currentNameId} class="text-sm text-white truncate">
									{currentWorkspaceInfo()?.name ?? "Select A Workspace"}
								</p>
							</span>
						)}
					</Show>
				</button>

				<RouterLink
					to="/workspace"
					title="Workspace settings"
					aria-label="Workspace settings"
					class="interactive shrink-0 p-md text-xs text-gray-400 hover:text-white"
				>
					<FiSettings />
				</RouterLink>
			</div>

			<Presence when={showSwitcher()} kind="pop">
				<div
					class="absolute bottom-18 left-0 origin-bottom-left min-w-72 max-w-[calc(100vw-1rem)] max-h-160
          shadow-high rounded-xs z-50 bg-secondary-light text-white
          border border-border-color flex flex-col items-start justify-start py-md px-sm pb-0"
				>
					<p class="text-center w-full text-md mb-sm">Workspaces</p>

					<div class="w-full border border-border-color flex flex-col flex-1 max-h-80 min-h-0">
						<div class="overflow-y-scroll flex flex-col justify-start items-start max-h-80 min-h-0 flex-1">
							<For each={workspacesQuery.data?.workspaces || []}>
								{(workspace) => (
									<button
										type="button"
										aria-current={workspace.id === workspaceId() ? "true" : undefined}
										onClick={() => {
											setShowSwitcher(false);
											setWorkspaceId(workspace.id);
										}}
										class={`interactive-flat ul-light relative flex items-center shrink-0 w-full px-sm py-sm cursor-pointer hover:bg-white/10 ${
											workspace.id === workspaceId() ? "bg-secondary-medium" : ""
										}`}
									>
										<Initials firstName={workspace.name ?? ".."} size="sm" class="mr-3 shrink-0" />
										<p class="text-sm text-white truncate">{workspace.name}</p>
									</button>
								)}
							</For>
						</div>
					</div>
					<div class="px-md py-md text-center w-full">
						<Link href="/workspace/new" class="text-sm text-primary" external={false}>
							CREATE WORKSPACE
						</Link>
					</div>
				</div>
			</Presence>
		</div>
	);
};

export default WorkspaceSwitcher;
