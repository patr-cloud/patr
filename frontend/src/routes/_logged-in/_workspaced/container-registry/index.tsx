import { createFileRoute, linkOptions, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, For, Show, Suspense } from "solid-js";
import { FiSettings } from "solid-icons/fi";
import {
	ButtonVariant,
	ClickableCard,
	ClickableRow,
	EmptyState,
	ErrorState,
	Link,
	ListSkeleton,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	Table,
	morphTarget,
} from "~/components";
import { createPaginationState, recoverFromOutOfBounds, useIsAllowed, paginationSearch } from "~/hooks";
import { WithId, ContainerRepository } from "~/bindings";
import { useContainerRegistriesQuery } from "~/hooks/fetch";
import { formatRelativeTime, formatSize } from "~/utils/func";

const RepositoryCard = (props: { item: WithId<ContainerRepository> }) => {
	return (
		<ClickableCard
			label={`Open repository ${props.item.name}`}
			link={linkOptions({ to: "/container-registry/$id", params: { id: props.item.id }, search: { tab: "" } })}
		>
			<h3 data-morph={morphTarget(props.item.id)} class="font-medium text-white truncate min-w-0 mb-2">
				{props.item.name}
			</h3>
			<dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-grey">
				<dt>Size</dt>
				<dd class="text-white truncate">{formatSize(props.item.size)}</dd>
				<dt>Last Updated</dt>
				<dd class="text-white truncate">{formatRelativeTime(props.item.lastUpdated)}</dd>
				<dt>Created</dt>
				<dd class="text-white truncate">{formatRelativeTime(props.item.created)}</dd>
			</dl>
		</ClickableCard>
	);
};

const COLUMN_GRIDS = ["flex-2", "flex-2", "flex-1", "flex-2"];
const HEADINGS = ["Repository", "Created", "Last Updated", "Size"];

const ListContainerRepositories = () => {
	const navigate = useNavigate();
	const isAllowedCreate = useIsAllowed("containerRegistryRepository", "create", undefined);
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const repositoriesQuery = useContainerRegistriesQuery(
		() => search().page?.toString(),
		() => search().count?.toString()
	);

	createEffect(() => {
		const totalCount = repositoriesQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => repositoriesQuery.isError,
		() => repositoriesQuery.error?.message,
		pagination
	);

	const isEmpty = () => !repositoriesQuery.isPending && (repositoriesQuery.data?.repositories?.length ?? 0) === 0;

	return (
		<>
			<Title>Container Repositories | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Container Repositories",
						},
					]}
					subText="Store and manage container images for your deployments"
					actions={() => (
						<div class="flex items-center justify-end gap-3">
							<Link
								href="/container-registry/settings"
								buttonVariant={ButtonVariant.Plain}
								external={false}
								class="flex items-center gap-1"
							>
								<FiSettings size={16} />
								Settings
							</Link>
							<Show when={isAllowedCreate() && !isEmpty()}>
								<Link
									href="/container-registry/new"
									buttonVariant={ButtonVariant.Outlined}
									external={false}
								>
									Create Repository
								</Link>
							</Show>
						</div>
					)}
				/>

				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading repositories: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense
							fallback={
								<ListSkeleton
									label="Loading repositories..."
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									cells={["text", "text", "text", "text"]}
									card={{
										fields: [{ label: "Size" }, { label: "Last Updated" }, { label: "Created" }],
									}}
								/>
							}
						>
							<Show
								when={(repositoriesQuery.data?.repositories?.length ?? 0) > 0}
								fallback={
									repositoriesQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading repositories: ${repositoriesQuery.error?.message}`}
											onRetry={() => void repositoriesQuery.refetch()}
										/>
									) : (
										<EmptyState
											title="No Container Repositories Yet"
											description={
												isAllowedCreate()
													? "Create one to store your container images."
													: undefined
											}
											action={
												isAllowedCreate() ? (
													<Link
														href="/container-registry/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Create Repository
													</Link>
												) : undefined
											}
										/>
									)
								}
							>
								<div
									class="md:hidden flex flex-col gap-2"
									data-stale={repositoriesQuery.isPlaceholderData}
								>
									<For each={repositoriesQuery.data?.repositories || []}>
										{(item) => <RepositoryCard item={item} />}
									</For>
								</div>
								<div class="hidden md:block">
									<Table
										stale={repositoriesQuery.isPlaceholderData}
										column_grids={COLUMN_GRIDS}
										headings={HEADINGS}
										rows={repositoriesQuery.data?.repositories || []}
										renderRow={(repo: WithId<ContainerRepository>) => (
											<ClickableRow
												link={linkOptions({
													to: "/container-registry/$id",
													params: { id: repo.id },
													search: { tab: "" },
												})}
											>
												<td role="cell" class="flex-2 min-w-0">
													<span
														data-morph={morphTarget(repo.id)}
														class="truncate font-medium text-white"
													>
														{repo.name}
													</span>
												</td>
												<td role="cell" class="flex-2">
													{formatRelativeTime(repo.created)}
												</td>
												<td role="cell" class="flex-1">
													{formatRelativeTime(repo.lastUpdated)}
												</td>
												<td role="cell" class="flex-2">
													{formatSize(repo.size)}
												</td>
											</ClickableRow>
										)}
									/>
								</div>
								<Pagination state={pagination} loading={repositoriesQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/container-registry/")({
	validateSearch: paginationSearch,
	component: ListContainerRepositories,
});
