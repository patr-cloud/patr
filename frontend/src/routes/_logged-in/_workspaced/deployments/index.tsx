import { createFileRoute } from "@tanstack/solid-router";
import { useNavigate, Link as RouterLink } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { FiChevronDown, FiLink } from "solid-icons/fi";
import { createEffect, createMemo, ErrorBoundary, For, Show, Suspense } from "solid-js";
import { Deployment, WithId } from "~/bindings";
import {
	Button,
	ButtonVariant,
	CopyableField,
	CopyableFieldVariant,
	EmptyState,
	Link,
	LoadingSpinner,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	SearchInput,
	StatusChip,
	Table,
} from "~/components";
import { useDeploymentsQuery, useRunnersQuery } from "~/hooks/fetch";
import {
	useIsAllowed,
	createListSearch,
	createPaginationState,
	recoverFromOutOfBounds,
	paginationSearch,
} from "~/hooks";

/**
 * Links to a deployment's runner. Sits inside a clickable row or card, so it
 * stops clicks and keys from also opening the deployment.
 */
const RunnerLink = (props: { runnerId: string; runnerName: string }) => (
	<RouterLink
		to="/runners/$id"
		params={{ id: props.runnerId }}
		search={{ tab: "deployments" }}
		onClick={(e) => e.stopPropagation()}
		onKeyDown={(e) => e.stopPropagation()}
		class="flex items-center gap-1.5 min-w-0 cursor-pointer hover:text-primary transition-colors"
	>
		<FiLink size={14} class="shrink-0" />
		<span class="truncate">{props.runnerName}</span>
	</RouterLink>
);

const DeploymentCard = (props: { item: WithId<Deployment>; runnerName: string }) => {
	const navigate = useNavigate();
	const goToDetail = () => navigate({ to: `/deployments/${props.item.id}` });

	return (
		<article
			role="button"
			tabIndex={0}
			aria-label={`Open deployment ${props.item.name}`}
			onClick={goToDetail}
			onKeyDown={(e) => {
				if (e.key === "Enter" || e.key === " ") {
					e.preventDefault();
					goToDetail();
				}
			}}
			class="bg-secondary-light rounded-xs p-md border border-border-color cursor-pointer hover:bg-secondary-medium focus-visible:outline-2 focus-visible:outline-primary focus-visible:-outline-offset-2 transition-colors"
		>
			<div class="flex justify-between items-start gap-2 mb-2">
				<h3 class="font-medium text-white truncate min-w-0">{props.item.name}</h3>
				<StatusChip status={props.item.status} resourceType="deployment" />
			</div>
			<dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-grey">
				<dt>Runner</dt>
				<dd class="text-white min-w-0">
					<RunnerLink runnerId={props.item.runner} runnerName={props.runnerName} />
				</dd>
				<dt>ID</dt>
				<dd class="min-w-0" onClick={(e) => e.stopPropagation()}>
					<CopyableField
						variant={CopyableFieldVariant.Text}
						value={props.item.id}
						class="truncate"
						innerClass="text-grey font-log text-xs"
					/>
				</dd>
			</dl>
		</article>
	);
};

const DeploymentListRow = (props: { item: WithId<Deployment>; runnerName: string }) => {
	const navigate = useNavigate();

	const goToDetail = () => navigate({ to: `/deployments/${props.item.id}` });

	return (
		<tr
			role="row"
			tabIndex={0}
			onClick={goToDetail}
			onKeyDown={(e) => {
				if (e.key === "Enter" || e.key === " ") {
					e.preventDefault();
					goToDetail();
				}
			}}
			class="table-row cursor-pointer focus-visible:outline-primary"
		>
			<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
				<span class="truncate font-medium text-white">{props.item.name}</span>
			</td>
			<td role="cell" class="flex-2 flex items-center justify-center min-w-0">
				<StatusChip status={props.item.status} resourceType="deployment" />
			</td>
			<td role="cell" class="flex-3 flex items-center justify-start min-w-0">
				<RunnerLink runnerId={props.item.runner} runnerName={props.runnerName} />
			</td>
			<td role="cell" class="flex-3 flex items-center justify-start min-w-0">
				<CopyableField
					variant={CopyableFieldVariant.Text}
					value={props.item.id}
					class="truncate"
					innerClass="text-grey font-log text-xs"
				/>
			</td>
		</tr>
	);
};

const ListDeploymentsPage = () => {
	const isAllowedCreate = useIsAllowed("deployment", "create", undefined);
	const navigate = useNavigate();
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const deploymentsQuery = useDeploymentsQuery(
		() => search().page?.toString(),
		() => search().count?.toString(),
		() => search().q
	);
	const runnersQuery = useRunnersQuery();
	const listSearch = createListSearch({ search: () => search(), navigate });
	const hasDeployments = () => deploymentsQuery.isSuccess && deploymentsQuery.data.deployments.length > 0;

	createEffect(() => {
		const totalCount = deploymentsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	// An out-of-bounds page (items deleted while on a later page) steps back.
	recoverFromOutOfBounds(
		() => deploymentsQuery.isError,
		() => deploymentsQuery.error?.message,
		pagination
	);

	const runnerNameMap = createMemo(() => new Map((runnersQuery.data?.runners || []).map((r) => [r.id, r.name])));

	return (
		<>
			<Title>Deployments | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Deployments",
						},
					]}
					subText="A deployment represents a containerized application running on a runner."
					actions={() => (
						<Show
							// The empty state carries its own button, unless it's a search
							// that matched nothing.
							when={isAllowedCreate() && (hasDeployments() || listSearch.isSearching())}
						>
							<Link
								href="/deployments/new"
								buttonVariant={ButtonVariant.Outlined}
								external={false}
								class="py-1.5! px-3! text-md h-10"
							>
								Create Deployment
							</Link>
						</Show>
					)}
				/>

				<PageContainerBody class="flex flex-col">
					{/* Outside the Suspense, so the box keeps focus while results load. */}
					<Show when={hasDeployments() || listSearch.isSearching()}>
						<div class="flex flex-col md:flex-row md:gap-md">
							<div class="md:w-1/2">
								<SearchInput
									id="deployment-search"
									placeholder="Search deployments"
									value={listSearch.text}
									onInput={listSearch.setText}
								/>
							</div>
							{/* Mock filters and sorting: not wired up yet. */}
							<div class="md:w-1/2 mb-md flex items-stretch justify-end gap-2">
								<For
									each={[
										{ label: "Status", value: "All" },
										{ label: "Runner", value: "All" },
										{ label: "Sort", value: "Newest" },
									]}
								>
									{(control) => (
										<button
											type="button"
											class="flex items-center gap-2 px-md py-xs rounded-xs border border-secondary-medium bg-secondary-light text-sm font-thin hover:border-primary transition-colors"
										>
											<span class="text-grey">{control.label}:</span>
											<span class="text-white">{control.value}</span>
											<FiChevronDown size={14} class="text-grey" />
										</button>
									)}
								</For>
							</div>
						</div>
					</Show>
					{/* Keeps the pagination pinned to the bottom, below the search box. */}
					<div class="flex-1 min-h-0 flex flex-col justify-between">
						<ErrorBoundary
							fallback={(err, reset) => (
								<div class="flex flex-col items-center justify-center gap-4 py-16">
									<p class="text-error text-sm">Error loading deployments: {err.message}</p>
									<Button variant={ButtonVariant.Outlined} onClick={reset}>
										Retry
									</Button>
								</div>
							)}
						>
							<Suspense
								fallback={
									<div class="flex items-center justify-center gap-2 py-16 text-grey">
										<LoadingSpinner size={20} />
										<span class="text-sm">Loading deployments...</span>
									</div>
								}
							>
								<Show
									when={
										(deploymentsQuery.data?.deployments?.length ?? 0) > 0 ||
										listSearch.isSearching()
									}
									fallback={
										<EmptyState
											title="No Deployments Added"
											description={
												isAllowedCreate()
													? "Deploy a containerized application to get started."
													: undefined
											}
											action={
												isAllowedCreate() ? (
													<Link
														href="/deployments/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Create Deployment
													</Link>
												) : undefined
											}
										/>
									}
								>
									<div class="md:hidden flex flex-col gap-2">
										<Show when={(deploymentsQuery.data?.deployments?.length ?? 0) === 0}>
											<p class="p-md text-center text-grey bg-secondary-light rounded-xs">
												No deployments found
											</p>
										</Show>
										<For each={deploymentsQuery.data?.deployments || []}>
											{(item) => (
												<DeploymentCard
													item={item}
													runnerName={runnerNameMap().get(item.runner) ?? "Unknown"}
												/>
											)}
										</For>
									</div>
									<div class="hidden md:block">
										<Table
											column_grids={["flex-4", "flex-2", "flex-3", "flex-3"]}
											rows={deploymentsQuery.data?.deployments || []}
											headings={["Name", "Status", "Runner", "ID"]}
											emptyMessage="No deployments found"
											renderRow={(item) => (
												<DeploymentListRow
													item={item}
													runnerName={runnerNameMap().get(item.runner) ?? "Unknown"}
												/>
											)}
										/>
									</div>
									<Pagination state={pagination} loading={deploymentsQuery.isFetching} />
								</Show>
							</Suspense>
						</ErrorBoundary>
					</div>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/deployments/")({
	validateSearch: paginationSearch,
	component: ListDeploymentsPage,
});
