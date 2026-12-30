import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, For, Suspense, Show } from "solid-js";
import {
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Table,
	Button,
	ButtonVariant,
	EmptyState,
	Link,
	Pagination,
	LoadingSpinner,
	SearchInput,
} from "~/components";
import {
	useIsAllowed,
	createListSearch,
	createPaginationState,
	recoverFromOutOfBounds,
	paginationSearch,
} from "~/hooks";
import { useSecretsQuery } from "~/hooks/fetch";
import { formatRelativeTime } from "~/utils/func";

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
		() => search().count?.toString(),
		() => search().q
	);
	const listSearch = createListSearch({ search: () => search(), navigate });
	const hasSecrets = () => secretsQuery.isSuccess && secretsQuery.data.secrets.length > 0;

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
						<Show
							// The empty state carries its own button, unless it's a search
							// that matched nothing.
							when={isCreateAllowed() && (hasSecrets() || listSearch.isSearching())}
						>
							<Link
								href="/secrets/new"
								buttonVariant={ButtonVariant.Outlined}
								external={false}
								class="py-1.5! px-3! text-md h-10"
							>
								Add Secret
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col">
					{/* Outside the Suspense, so the box keeps focus while results load. */}
					<Show when={hasSecrets() || listSearch.isSearching()}>
						<SearchInput
							id="secret-search"
							placeholder="Search secrets by name"
							value={listSearch.text}
							onInput={listSearch.setText}
						/>
					</Show>
					{/* Keeps the pagination pinned to the bottom, below the search box. */}
					<div class="flex-1 min-h-0 flex flex-col justify-between">
						<ErrorBoundary
							fallback={(err, reset) => (
								<div class="flex flex-col items-center justify-center gap-4 py-16">
									<p class="text-error text-sm">Error loading secrets: {err.message}</p>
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
										<span class="text-sm">Loading secrets...</span>
									</div>
								}
							>
								<Show
									when={(secretsQuery.data?.secrets?.length ?? 0) > 0 || listSearch.isSearching()}
									fallback={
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
									}
								>
									<div class="md:hidden flex flex-col gap-2">
										<Show when={(secretsQuery.data?.secrets?.length ?? 0) === 0}>
											<p class="p-md text-center text-grey bg-secondary-light rounded-xs">
												No secrets found
											</p>
										</Show>
										<For each={secretsQuery.data?.secrets || []}>
											{(item) => (
												<article
													role="button"
													tabIndex={0}
													aria-label={`Open secret ${item.name}`}
													onClick={() => navigate({ to: `/secrets/${item.id}` })}
													onKeyDown={(e) => {
														if (e.key === "Enter" || e.key === " ") {
															e.preventDefault();
															navigate({ to: `/secrets/${item.id}` });
														}
													}}
													class="bg-secondary-light rounded-xs p-md border border-border-color cursor-pointer hover:bg-secondary-medium focus-visible:outline-2 focus-visible:outline-primary focus-visible:-outline-offset-2 transition-colors"
												>
													<h3 class="font-medium text-white truncate min-w-0">{item.name}</h3>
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
												</article>
											)}
										</For>
									</div>
									<div class="hidden md:block">
										<Table
											column_grids={["flex-5", "flex-3", "flex-3"]}
											rows={secretsQuery.data?.secrets || []}
											headings={["Name", "Last updated", "Created"]}
											emptyMessage="No secrets found"
											renderRow={(item) => (
												<tr
													role="row"
													tabIndex={0}
													onClick={() => navigate({ to: `/secrets/${item.id}` })}
													onKeyDown={(e) => {
														if (e.key === "Enter" || e.key === " ") {
															e.preventDefault();
															navigate({ to: `/secrets/${item.id}` });
														}
													}}
													class="table-row cursor-pointer focus-visible:outline-primary"
												>
													<td
														role="cell"
														class="flex-5 flex items-center justify-start min-w-0"
													>
														<span class="truncate font-medium text-white">{item.name}</span>
													</td>
													<td
														role="cell"
														class="flex-3 flex items-center justify-start min-w-0"
													>
														<span class="truncate text-grey">
															{formatRelativeTime(item.lastUpdated)}
														</span>
													</td>
													<td
														role="cell"
														class="flex-3 flex items-center justify-start min-w-0"
													>
														<span class="truncate text-grey">
															{formatRelativeTime(item.created)}
														</span>
													</td>
												</tr>
											)}
										/>
									</div>
									<Pagination state={pagination} loading={secretsQuery.isFetching} />
								</Show>
							</Suspense>
						</ErrorBoundary>
					</div>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/secrets/")({
	validateSearch: paginationSearch,
	component: ListSecretsPage,
});
