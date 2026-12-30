import { useNavigate, useSearch } from "@tanstack/solid-router";
import { createEffect, ErrorBoundary, For, Show } from "solid-js";
import { Deployment, WithId } from "~/bindings";
import {
	CopyableField,
	CopyableFieldVariant,
	EmptyState,
	Pagination,
	SearchInput,
	StatusChip,
	Table,
} from "~/components";
import { createListSearch, createPaginationState } from "~/hooks";
import { useRunnerDeploymentsQuery } from "~/hooks/fetch";
import DeploymentImageName from "~/components/deployment-image-name";

interface RunnerDeploymentsProps {
	runnerId: string;
}

const DeploymentCard = (props: { item: WithId<Deployment> }) => {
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
				<dt>Image</dt>
				<dd class="text-white truncate">
					<DeploymentImageName item={props.item} />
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

const RunnerDeployments = (props: RunnerDeploymentsProps) => {
	const navigate = useNavigate();
	const search = useSearch({ from: "/_logged-in/_workspaced/runners/$id" });
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const deploymentsQuery = useRunnerDeploymentsQuery(
		() => props.runnerId,
		() => pagination.page(),
		() => pagination.count(),
		() => search().q
	);
	const listSearch = createListSearch({ search: () => search(), navigate });
	const hasDeployments = () => deploymentsQuery.isSuccess && deploymentsQuery.data.deployments.length > 0;

	createEffect(() => {
		const totalCount = deploymentsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	// One child of the tab body, whose gap and spacing would otherwise push the
	// list away from the search box; the list keeps that spacing below it.
	return (
		<div class="flex-1 min-h-0 flex flex-col">
			<Show when={hasDeployments() || listSearch.isSearching()}>
				<SearchInput
					id="runner-deployment-search"
					placeholder="Search this runner's deployments"
					value={listSearch.text}
					onInput={listSearch.setText}
				/>
			</Show>
			<div class="flex-1 min-h-0 flex flex-col justify-between gap-8">
				<ErrorBoundary
					fallback={(err, reset) => (
						<div>
							<p>Error loading deployments: {err.message}</p>
							<button onClick={reset}>Retry</button>
						</div>
					)}
				>
					<Show
						when={(deploymentsQuery.data?.deployments?.length ?? 0) > 0 || listSearch.isSearching()}
						fallback={<EmptyState title="No deployments on this runner" />}
					>
						<div class="md:hidden flex flex-col gap-2">
							<Show when={(deploymentsQuery.data?.deployments?.length ?? 0) === 0}>
								<p class="p-md text-center text-grey bg-secondary-light rounded-xs">
									No deployments found
								</p>
							</Show>
							<For each={deploymentsQuery.data?.deployments || []}>
								{(item) => <DeploymentCard item={item} />}
							</For>
						</div>
						<div class="hidden md:block">
							<Table
								column_grids={["flex-3", "flex-3", "flex-2", "flex-4"]}
								rows={deploymentsQuery.data?.deployments || []}
								headings={["ID", "Name", "Status", "Image"]}
								emptyMessage="No deployments found"
								renderRow={(item) => (
									<tr
										onClick={() => navigate({ to: `/deployments/${item.id}` })}
										class="table-row cursor-pointer"
									>
										<td class="flex-3 flex items-center justify-center min-w-0">
											<CopyableField
												variant={CopyableFieldVariant.Text}
												value={item.id}
												class="truncate"
												innerClass="text-white"
												buttonPosition="start"
											/>
										</td>
										<td class="flex-3 flex items-center justify-center min-w-0">
											<span class="truncate">{item.name}</span>
										</td>
										<td class="flex-2 flex items-center justify-center min-w-0">
											<StatusChip status={item.status} resourceType="deployment" />
										</td>
										<td class="flex-4 flex items-center justify-start min-w-0">
											<DeploymentImageName item={item} />
										</td>
									</tr>
								)}
							/>
						</div>
						<Pagination state={pagination} loading={deploymentsQuery.isFetching} />
					</Show>
				</ErrorBoundary>
			</div>
		</div>
	);
};

export default RunnerDeployments;
