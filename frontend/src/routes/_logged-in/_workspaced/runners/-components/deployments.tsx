import { linkOptions, useNavigate, useSearch } from "@tanstack/solid-router";
import { createEffect, ErrorBoundary, For, Show } from "solid-js";
import { Deployment, WithId } from "~/bindings";
import {
	ClickableCard,
	ClickableRow,
	CopyableField,
	CopyableFieldVariant,
	EmptyState,
	ErrorState,
	ListSkeleton,
	Pagination,
	StatusChip,
	Table,
} from "~/components";
import { createPaginationState } from "~/hooks";
import { useRunnerDeploymentsQuery } from "~/hooks/fetch";
import DeploymentImageName from "./deployment-image-name";

interface RunnerDeploymentsProps {
	runnerId: string;
}

const DeploymentCard = (props: { item: WithId<Deployment> }) => {
	return (
		<ClickableCard
			label={`Open deployment ${props.item.name}`}
			link={linkOptions({ to: "/deployments/$id", params: { id: props.item.id }, search: { tab: "metrics" } })}
		>
			<div class="flex justify-between items-start gap-2 mb-2">
				<h3 class="font-medium text-white truncate min-w-0">{props.item.name}</h3>
				<StatusChip status={props.item.status} resourceType="deployment" />
			</div>
			<dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-grey">
				<dt>Image</dt>
				<dd class="flex min-w-0">
					<DeploymentImageName item={props.item} />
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

const COLUMN_GRIDS = ["flex-3", "flex-3", "flex-2", "flex-4"];
const HEADINGS = ["ID", "Name", "Status", "Image"];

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
		() => pagination.count()
	);

	createEffect(() => {
		const totalCount = deploymentsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	return (
		<ErrorBoundary
			fallback={(err, reset) => (
				<ErrorState message={`Error loading deployments: ${err.message}`} onRetry={reset} />
			)}
		>
			<Show
				when={!deploymentsQuery.isPending}
				fallback={
					<ListSkeleton
						label="Loading deployments..."
						column_grids={COLUMN_GRIDS}
						headings={HEADINGS}
						cells={["long", "text", "chip", "long"]}
						card={{ chip: true, fields: [{ label: "Image" }, { label: "ID", copyable: true }] }}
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
							<EmptyState title="No deployments on this runner" />
						)
					}
				>
					<div class="md:hidden flex flex-col gap-2" data-stale={deploymentsQuery.isPlaceholderData}>
						<For each={deploymentsQuery.data?.deployments || []}>
							{(item) => <DeploymentCard item={item} />}
						</For>
					</div>
					<div class="hidden md:block">
						<Table
							stale={deploymentsQuery.isPlaceholderData}
							column_grids={COLUMN_GRIDS}
							rows={deploymentsQuery.data?.deployments || []}
							headings={HEADINGS}
							renderRow={(item) => (
								<ClickableRow
									link={linkOptions({
										to: "/deployments/$id",
										params: { id: item.id },
										search: { tab: "metrics" },
									})}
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
								</ClickableRow>
							)}
						/>
					</div>
					<Pagination state={pagination} loading={deploymentsQuery.isPlaceholderData} />
				</Show>
			</Show>
		</ErrorBoundary>
	);
};

export default RunnerDeployments;
