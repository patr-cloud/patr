import { createFileRoute, linkOptions } from "@tanstack/solid-router";
import { useNavigate, Link as RouterLink } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { FiLink } from "solid-icons/fi";
import { createEffect, ErrorBoundary, For, Show, Suspense } from "solid-js";
import { Deployment, WithId } from "~/bindings";
import {
	ButtonVariant,
	ClickableCard,
	ClickableRow,
	CopyableField,
	CopyableFieldVariant,
	EmptyState,
	ErrorState,
	Link,
	ListSkeleton,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	StatusChip,
	Table,
	morphTarget,
} from "~/components";
import { useDeploymentsQuery, useRunnersQuery } from "~/hooks/fetch";
import { useIsAllowed, createPaginationState, recoverFromOutOfBounds, paginationSearch } from "~/hooks";

/** Links to a deployment's runner. */
const RunnerLink = (props: { runnerId: string; runnerName: string }) => (
	<RouterLink
		to="/runners/$id"
		params={{ id: props.runnerId }}
		search={{ tab: "deployments" }}
		class="interactive-flat flex items-center gap-1.5 min-w-0 cursor-pointer hover:text-primary"
	>
		<FiLink size={14} class="shrink-0" />
		<span class="truncate">{props.runnerName}</span>
	</RouterLink>
);

const DeploymentCard = (props: { item: WithId<Deployment>; runnerName: string }) => {
	return (
		<ClickableCard
			label={`Open deployment ${props.item.name}`}
			link={linkOptions({ to: "/deployments/$id", params: { id: props.item.id }, search: { tab: "metrics" } })}
		>
			<div class="flex justify-between items-start gap-2 mb-2">
				<h3 data-morph={morphTarget(props.item.id)} class="font-medium text-white truncate min-w-0">
					{props.item.name}
				</h3>
				<StatusChip status={props.item.status} resourceType="deployment" />
			</div>
			<dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-grey">
				<dt>Runner</dt>
				<dd class="text-white min-w-0">
					<RunnerLink runnerId={props.item.runner} runnerName={props.runnerName} />
				</dd>
				<dt>ID</dt>
				<dd class="min-w-0" data-no-open>
					<CopyableField
						variant={CopyableFieldVariant.Text}
						value={props.item.id}
						class="truncate"
						innerClass="text-grey font-log text-xs"
					/>
				</dd>
			</dl>
		</ClickableCard>
	);
};

const DeploymentListRow = (props: { item: WithId<Deployment>; runnerName: string }) => {
	return (
		<ClickableRow
			link={linkOptions({ to: "/deployments/$id", params: { id: props.item.id }, search: { tab: "metrics" } })}
		>
			<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
				<span data-morph={morphTarget(props.item.id)} class="truncate font-medium text-white">
					{props.item.name}
				</span>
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
		</ClickableRow>
	);
};

const COLUMN_GRIDS = ["flex-4", "flex-2", "flex-3", "flex-3"];
const HEADINGS = ["Name", "Status", "Runner", "ID"];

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
		() => search().count?.toString()
	);
	const runnersQuery = useRunnersQuery();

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

	// Read by the rows, so that the list waits for the names and not the whole page.
	const runnerName = (id: string) => runnersQuery.data?.runners.find((runner) => runner.id === id)?.name ?? "Unknown";

	const isEmpty = () => !deploymentsQuery.isPending && (deploymentsQuery.data?.deployments?.length ?? 0) === 0;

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
						<Show when={isAllowedCreate() && !isEmpty()}>
							<Link href="/deployments/new" buttonVariant={ButtonVariant.Outlined} external={false}>
								Create Deployment
							</Link>
						</Show>
					)}
				/>

				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading deployments: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense
							fallback={
								<ListSkeleton
									label="Loading deployments..."
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									cells={["text", "chip", "text", "long"]}
									card={{
										chip: true,
										fields: [{ label: "Runner" }, { label: "ID", copyable: true }],
									}}
								/>
							}
						>
							<Show
								when={(deploymentsQuery.data?.deployments?.length ?? 0) > 0}
								fallback={
									deploymentsQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading deployments: ${deploymentsQuery.error?.message}`}
											onRetry={() => void deploymentsQuery.refetch()}
										/>
									) : (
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
									)
								}
							>
								<div
									class="md:hidden flex flex-col gap-2"
									data-stale={deploymentsQuery.isPlaceholderData}
								>
									<For each={deploymentsQuery.data?.deployments || []}>
										{(item) => <DeploymentCard item={item} runnerName={runnerName(item.runner)} />}
									</For>
								</div>
								<div class="hidden md:block">
									<Table
										stale={deploymentsQuery.isPlaceholderData}
										column_grids={COLUMN_GRIDS}
										rows={deploymentsQuery.data?.deployments || []}
										headings={HEADINGS}
										renderRow={(item) => (
											<DeploymentListRow item={item} runnerName={runnerName(item.runner)} />
										)}
									/>
								</div>
								<Pagination state={pagination} loading={deploymentsQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/deployments/")({
	validateSearch: paginationSearch,
	component: ListDeploymentsPage,
});
