import { createFileRoute } from "@tanstack/solid-router";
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

	return (
		<>
			<Title>Role Details | Patr</Title>
			<PageContainer>
				<RoleHeader
					roleName={roleInfoQuery.data?.name}
					workspaceName={workspaceInfoQuery.data?.name}
					activeTab={activeTab()}
				/>
				<PageContainerBody class="flex flex-col gap-6">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading role: ${err.message}`} onRetry={reset} />
						)}
					>
						<Show
							when={!roleInfoQuery.isPending}
							fallback={<LoadingState label="Loading role information..." />}
						>
							<Show when={roleInfoQuery.data}>
								<div class="flex flex-col gap-4">
									<Show when={activeTab() === "permissions"}>
										<EditPermissions />
									</Show>

									<Show when={activeTab() === "users"}>
										<UsersAssignedToRole />
									</Show>
								</div>
							</Show>
						</Show>
					</ErrorBoundary>
				</PageContainerBody>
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
