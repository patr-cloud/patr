import { createFileRoute, linkOptions, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, For, Suspense, Show } from "solid-js";
import {
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Table,
	ButtonVariant,
	ClickableCard,
	ClickableRow,
	EmptyState,
	ErrorState,
	Link,
	ListSkeleton,
	Pagination,
	morphTarget,
} from "~/components";
import { useIsAllowed, createPaginationState, recoverFromOutOfBounds, paginationSearch } from "~/hooks";
import { useSecretsQuery } from "~/hooks/fetch";
import { formatRelativeTime } from "~/utils/func";

const COLUMN_GRIDS = ["flex-5", "flex-3", "flex-3"];
const HEADINGS = ["Name", "Last updated", "Created"];

const ListSecretsPage = () => {
	const navigate = useNavigate();

	const isCreateAllowed = useIsAllowed("secret", "create");
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const secretsQuery = useSecretsQuery(
		() => search().page?.toString(),
		() => search().count?.toString()
	);

	createEffect(() => {
		const totalCount = secretsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => secretsQuery.isError,
		() => secretsQuery.error?.message,
		pagination
	);

	const isEmpty = () => !secretsQuery.isPending && (secretsQuery.data?.secrets?.length ?? 0) === 0;

	return (
		<>
			<Title>Secrets | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Secrets",
						},
					]}
					subText="Store sensitive values securely and reference them from your deployments."
					actions={() => (
						<Show when={isCreateAllowed() && !isEmpty()}>
							<Link href="/secrets/new" buttonVariant={ButtonVariant.Outlined} external={false}>
								Add Secret
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading secrets: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense
							fallback={
								<ListSkeleton
									label="Loading secrets..."
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									cells={["text", "text", "text"]}
									card={{ fields: [{ label: "Last updated" }, { label: "Created" }], spread: true }}
								/>
							}
						>
							<Show
								when={(secretsQuery.data?.secrets?.length ?? 0) > 0}
								fallback={
									secretsQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading secrets: ${secretsQuery.error?.message}`}
											onRetry={() => void secretsQuery.refetch()}
										/>
									) : (
										<EmptyState
											title="No Secrets Added"
											description={
												isCreateAllowed()
													? "Store sensitive values securely and reference them from your deployments."
													: undefined
											}
											action={
												isCreateAllowed() ? (
													<Link
														href="/secrets/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Add Secret
													</Link>
												) : undefined
											}
										/>
									)
								}
							>
								<div class="md:hidden flex flex-col gap-2" data-stale={secretsQuery.isPlaceholderData}>
									<For each={secretsQuery.data?.secrets || []}>
										{(item) => (
											<ClickableCard
												label={`Open secret ${item.name}`}
												link={linkOptions({ to: "/secrets/$id", params: { id: item.id } })}
											>
												<h3
													data-morph={morphTarget(item.id)}
													class="font-medium text-white truncate min-w-0"
												>
													{item.name}
												</h3>
												<dl class="mt-2 flex flex-col gap-1 text-xs text-grey">
													<div class="flex justify-between gap-2">
														<dt>Last updated</dt>
														<dd class="text-white truncate">
															{formatRelativeTime(item.lastUpdated)}
														</dd>
													</div>
													<div class="flex justify-between gap-2">
														<dt>Created</dt>
														<dd class="text-white truncate">
															{formatRelativeTime(item.created)}
														</dd>
													</div>
												</dl>
											</ClickableCard>
										)}
									</For>
								</div>
								<div class="hidden md:block">
									<Table
										stale={secretsQuery.isPlaceholderData}
										column_grids={COLUMN_GRIDS}
										rows={secretsQuery.data?.secrets || []}
										headings={HEADINGS}
										renderRow={(item) => (
											<ClickableRow
												link={linkOptions({ to: "/secrets/$id", params: { id: item.id } })}
											>
												<td role="cell" class="flex-5 flex items-center justify-start min-w-0">
													<span
														data-morph={morphTarget(item.id)}
														class="truncate font-medium text-white"
													>
														{item.name}
													</span>
												</td>
												<td role="cell" class="flex-3 flex items-center justify-start min-w-0">
													<span class="truncate text-grey">
														{formatRelativeTime(item.lastUpdated)}
													</span>
												</td>
												<td role="cell" class="flex-3 flex items-center justify-start min-w-0">
													<span class="truncate text-grey">
														{formatRelativeTime(item.created)}
													</span>
												</td>
											</ClickableRow>
										)}
									/>
								</div>
								<Pagination state={pagination} loading={secretsQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/secrets/")({
	validateSearch: paginationSearch,
	component: ListSecretsPage,
});
