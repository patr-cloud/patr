import { createFileRoute } from "@tanstack/solid-router";
import { roleKeys } from "~/hooks/query-keys";
import { Role, WithId } from "~/bindings";
import { useCachedRow } from "~/hooks/cached-row";
import { Title } from "@solidjs/meta";
import { createMemo, ErrorBoundary, Show } from "solid-js";
import { ErrorState, LoadingState, PageContainer, PageContainerBody } from "~/components";
import { useRoleInfoQuery, useWorkspaceInfoQuery } from "~/hooks/fetch";
import RoleHeader from "./-components/role-header";
import UsersAssignedToRole from "./-components/users";
import EditPermissions from "./-components/edit";
import { requireUuidParam } from "~/utils/validation";

const RoleInfo = () => {
	const params = Route.useParams();
	const search = Route.useSearch();

	const activeTab = createMemo(() => (search().tab === "users" ? "users" : "permissions"));

	const workspaceInfoQuery = useWorkspaceInfoQuery();
	const roleInfoQuery = useRoleInfoQuery(() => params().roleId);
	// Not read while it's pending, which would suspend the whole page. Placeholder
	// data is the role shown before, which may be from another workspace.
	const roleInfo = () =>
		roleInfoQuery.isPending || roleInfoQuery.isPlaceholderData ? undefined : roleInfoQuery.data;
	const cachedRow = useCachedRow<WithId<Role>>(
		(wsId) => [...roleKeys.all(wsId), "list"],
		"roles",
		() => params().roleId
	);

	return (
		<>
			<Title>Role Details | Patr</Title>
			<PageContainer>
				<Show
					when={roleInfo() || !roleInfoQuery.isError}
					fallback={
						<ErrorState
							message={`Error loading role: ${roleInfoQuery.error?.message}`}
							onRetry={() => roleInfoQuery.refetch()}
						/>
					}
				>
					<RoleHeader
						roleName={roleInfo()?.name ?? cachedRow()?.name}
						workspaceName={workspaceInfoQuery.data?.name}
						activeTab={activeTab()}
					/>
					<PageContainerBody tab={activeTab()} class="flex flex-col gap-6">
						<ErrorBoundary
							fallback={(err, reset) => (
								<ErrorState message={`Error loading role: ${err.message}`} onRetry={reset} />
							)}
						>
							<Show when={roleInfo()} fallback={<LoadingState label="Loading role information..." />}>
								<div class="flex flex-col gap-4">
									<Show when={activeTab() === "permissions"}>
										<EditPermissions />
									</Show>

									<Show when={activeTab() === "users"}>
										<UsersAssignedToRole />
									</Show>
								</div>
							</Show>
						</ErrorBoundary>
					</PageContainerBody>
				</Show>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/workspace/roles/$roleId")({
	beforeLoad: ({ params }) => requireUuidParam(params.roleId),
	validateSearch: (search: Record<string, unknown>): { tab: string } => ({
		tab: (search.tab as string) || "",
	}),
	component: RoleInfo,
});
