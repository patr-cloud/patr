import { createFileRoute, linkOptions, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, Show, Suspense } from "solid-js";
import {
	ButtonVariant,
	ClickableRow,
	EmptyState,
	ErrorState,
	Link,
	ListSkeleton,
	PageContainer,
	PageContainerBody,
	Pagination,
	Table,
	morphTarget,
} from "~/components";
import { createPaginationState, recoverFromOutOfBounds, useIsAllowed, paginationSearch } from "~/hooks";
import { useServiceAccountsQuery, useWorkspaceInfoQuery } from "~/hooks/fetch";
import WorkspaceHeader from "~/routes/_logged-in/_workspaced/workspace/-components/workspace-header";

const COLUMN_GRIDS = ["flex-3", "flex-5"];
const HEADINGS = ["Name", "Description"];

const ListServiceAccounts = () => {
	const navigate = useNavigate();
	const isCreateAllowed = useIsAllowed("serviceAccount", "create");
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const workspaceInfoQuery = useWorkspaceInfoQuery();
	const serviceAccountsQuery = useServiceAccountsQuery(
		() => search().page?.toString(),
		() => search().count?.toString()
	);

	createEffect(() => {
		const totalCount = serviceAccountsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => serviceAccountsQuery.isError,
		() => serviceAccountsQuery.error?.message,
		pagination
	);

	return (
		<>
			<Title>Service Accounts | Patr</Title>
			<PageContainer>
				<WorkspaceHeader
					workspaceName={workspaceInfoQuery.data?.name}
					activeTab="serviceAccounts"
					actions={() => (
						<Show when={isCreateAllowed()}>
							<Link
								href="/workspace/service-accounts/new"
								buttonVariant={ButtonVariant.Plain}
								external={false}
							>
								Create Service Account
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading service accounts: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense
							fallback={
								<ListSkeleton
									label="Loading service accounts..."
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									cells={["text", "long"]}
								/>
							}
						>
							<Show
								when={(serviceAccountsQuery.data?.serviceAccounts.length ?? 0) > 0}
								fallback={
									serviceAccountsQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading service accounts: ${serviceAccountsQuery.error?.message}`}
											onRetry={() => void serviceAccountsQuery.refetch()}
										/>
									) : (
										<EmptyState
											title="No Service Accounts Created"
											description={
												isCreateAllowed()
													? "Create a service account to give CI pipelines and other automation their own token and roles."
													: undefined
											}
											action={
												isCreateAllowed() ? (
													<Link
														href="/workspace/service-accounts/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Create Service Account
													</Link>
												) : undefined
											}
										/>
									)
								}
							>
								<Table
									stale={serviceAccountsQuery.isPlaceholderData}
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									rows={serviceAccountsQuery.data?.serviceAccounts || []}
									renderRow={(serviceAccount) => (
										<ClickableRow
											link={linkOptions({
												to: "/workspace/service-accounts/$id",
												params: { id: serviceAccount.id },
											})}
										>
											<td role="cell" class="flex-3 flex items-center justify-start min-w-0">
												<span
													data-morph={morphTarget(serviceAccount.id)}
													class="truncate font-medium text-white"
												>
													{serviceAccount.name}
												</span>
											</td>
											<td role="cell" class="flex-5 flex items-center justify-start min-w-0">
												<span
													class={
														serviceAccount.description
															? "truncate"
															: "truncate text-grey italic"
													}
												>
													{serviceAccount.description || "No description"}
												</span>
											</td>
										</ClickableRow>
									)}
								/>
								<Pagination state={pagination} loading={serviceAccountsQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/workspace/service-accounts/")({
	staticData: { isTab: true },
	validateSearch: paginationSearch,
	component: ListServiceAccounts,
});
