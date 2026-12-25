import { createFileRoute } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, createSignal, Show, Suspense } from "solid-js";
import { FiTrash2 } from "solid-icons/fi";

import {
	ButtonVariant,
	DeleteModal,
	EmptyState,
	IconButton,
	Link,
	ListSkeleton,
	PageContainer,
	PageContainerBody,
	Pagination,
	Table,
	useToast,
	morphTarget,
	ErrorState,
} from "~/components";
import { Color } from "~/utils/color";
import { useNavigate } from "@tanstack/solid-router";
import { useAuthState, createPaginationState, useIsAllowed, recoverFromOutOfBounds, paginationSearch } from "~/hooks";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { WithId, Role } from "~/bindings";
import { httpRequest } from "~/utils/http-request";
import WorkspaceHeader from "~/routes/_logged-in/_workspaced/workspace/-components/workspace-header";
import { useRolesQuery, useWorkspaceInfoQuery } from "~/hooks/fetch";
import { useQueryClient } from "@tanstack/solid-query";
import { roleKeys } from "~/hooks/query-keys";

const RoleRow = (props: { role: WithId<Role>; canDelete: boolean; onDeleted: () => void }) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const [deleteOpen, setDeleteOpen] = createSignal(false);
	// Stays set once the role is gone, so the row stays dimmed until the list reloads without it.
	const [isDeleting, setIsDeleting] = createSignal(false);

	const onClickDelete = async () => {
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to delete a role", "error");
			return;
		}

		const wsId = workspaceId();
		if (!wsId) {
			toast("Workspace ID is missing", "error");
			return;
		}

		setIsDeleting(true);
		const resp = await httpRequest(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/rbac/role/${props.role.id}`,
			{
				method: "DELETE",
			}
		);

		if (!resp.ok) {
			setIsDeleting(false);
			toast(resp.data.message || "Failed to delete role", "error");
			return;
		}

		setDeleteOpen(false);
		toast("Role deleted successfully", "success");
		props.onDeleted();
	};

	return (
		<tr role="row" inert={isDeleting()} class={`table-row ${isDeleting() ? "opacity-50" : ""}`}>
			{/* Inner flex ratios below must stay in sync with the parent Table's column_grids. */}
			<td role="cell" class="w-full">
				<div class="flex-3 flex items-center justify-start min-w-0">
					<span data-morph={morphTarget(props.role.id)} class="truncate font-medium text-white">
						{props.role.name}
					</span>
				</div>
				<div class="flex-5 flex items-center justify-start min-w-0">
					<span class={props.role.description ? "truncate" : "truncate text-grey italic"}>
						{props.role.description || "No description"}
					</span>
				</div>
				<div class="flex-2 flex items-center justify-center min-w-0">
					<Link
						href={`/workspace/roles/${props.role.id}`}
						buttonVariant={ButtonVariant.Plain}
						class="h-full flex items-center gap-2 cursor-pointer"
					>
						Manage Role
					</Link>
				</div>
				<div class="flex-2 flex items-center justify-center min-w-0">
					<Link
						href={`/workspace/roles/${props.role.id}?tab=users`}
						buttonVariant={ButtonVariant.Plain}
						class="h-full flex items-center gap-2 cursor-pointer"
					>
						See Users
					</Link>
				</div>
				<div class="flex-1 flex items-center justify-center min-w-0">
					{/* Built-in roles ship with the workspace and can't be deleted. */}
					<Show when={!props.role.isImmutable} fallback={<span class="text-grey text-xs">Built-in</span>}>
						<Show when={props.canDelete}>
							<DeleteModal
								title={`Delete Role "${props.role.name}"`}
								resourceName={props.role.name}
								isLoading={isDeleting()}
								onClickDelete={onClickDelete}
								isOpen={deleteOpen}
								setIsOpen={setDeleteOpen}
								renderTrigger={(open) => (
									<IconButton label="Delete role" color={Color.Error} onClick={() => open?.(true)}>
										<FiTrash2 size={16} />
									</IconButton>
								)}
							/>
						</Show>
					</Show>
				</div>
			</td>
		</tr>
	);
};

const COLUMN_GRIDS = ["flex-3", "flex-5", "flex-2", "flex-2", "flex-1"];
const HEADINGS = ["Role Name", "Description", "Actions", "", ""];

const ManageRoles = () => {
	const navigate = useNavigate();
	const canModifyRoles = useIsAllowed("modifyRoles", "edit");
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});
	const [workspaceId] = useLastWorkspaceId();
	const queryClient = useQueryClient();

	const workspaceInfoQuery = useWorkspaceInfoQuery();
	const rolesQuery = useRolesQuery(
		() => search().page?.toString(),
		() => search().count?.toString()
	);

	createEffect(() => {
		const totalCount = rolesQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => rolesQuery.isError,
		() => rolesQuery.error?.message,
		pagination
	);

	const refetchRoles = () => {
		const wsId = workspaceId();
		if (wsId) {
			queryClient.invalidateQueries({ queryKey: roleKeys.all(wsId) });
		}
	};

	return (
		<>
			<Title>Roles | Patr</Title>
			<PageContainer>
				<WorkspaceHeader workspaceName={workspaceInfoQuery.data?.name} activeTab="roles" />
				<PageContainerBody class="flex flex-col justify-between">
					<Suspense
						fallback={
							<ListSkeleton
								label="Loading roles..."
								column_grids={COLUMN_GRIDS}
								headings={HEADINGS}
								cells={["text", "long", "text", "text", "icon"]}
								startAligned={2}
							/>
						}
					>
						<Show
							when={(rolesQuery.data?.roles || []).length > 0}
							fallback={
								rolesQuery.isLoadingError ? (
									<ErrorState
										message={`Error loading roles: ${rolesQuery.error?.message}`}
										onRetry={() => void rolesQuery.refetch()}
									/>
								) : (
									<EmptyState
										title="No Roles Created"
										description={
											canModifyRoles() ? "Create roles to manage team permissions." : undefined
										}
										action={
											canModifyRoles() ? (
												<Link
													href="/workspace/roles/new"
													buttonVariant={ButtonVariant.Outlined}
													external={false}
												>
													Create Role
												</Link>
											) : undefined
										}
									/>
								)
							}
						>
							<Table
								stale={rolesQuery.isPlaceholderData}
								column_grids={COLUMN_GRIDS}
								headings={HEADINGS}
								rows={rolesQuery.data?.roles || []}
								renderRow={(role) => (
									<RoleRow role={role} canDelete={canModifyRoles()} onDeleted={refetchRoles} />
								)}
							/>
							<Pagination state={pagination} loading={rolesQuery.isPlaceholderData} />
						</Show>
					</Suspense>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/workspace/roles/")({
	staticData: { isTab: true },
	validateSearch: paginationSearch,
	component: ManageRoles,
});
