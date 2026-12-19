import { createFileRoute } from "@tanstack/solid-router";
import { useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, Show, Suspense } from "solid-js";
import {
	Button,
	ButtonVariant,
	EmptyState,
	Link,
	LoadingSpinner,
	NoSearchMatches,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	SearchInput,
	Table,
} from "~/components";
import { createListSearch, createPaginationState, recoverFromOutOfBounds, paginationSearch } from "~/hooks";
import { useApiTokensQuery } from "~/hooks/fetch";
import { formatRelativeTime } from "~/utils/func";

const ListApiTokens = () => {
	const navigate = useNavigate();
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const apiTokensQuery = useApiTokensQuery(
		() => search().page?.toString(),
		() => search().count?.toString(),
		() => search().name
	);
	const listSearch = createListSearch({ search: () => search(), navigate });
	const hasTokens = () => apiTokensQuery.isSuccess && apiTokensQuery.data.tokens.length > 0;

	createEffect(() => {
		const totalCount = apiTokensQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => apiTokensQuery.isError,
		() => apiTokensQuery.error?.message,
		pagination
	);

	return (
		<>
			<Title>API Tokens | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Profile",
							url: "/profile",
						},
						{
							label: "API Tokens",
						},
					]}
					subText="Programmatic access tokens for the Patr API"
					actions={() => (
						<Show
							// The empty state carries its own button, unless it's a search
							// that matched nothing.
							when={hasTokens() || listSearch.isSearching()}
						>
							<Link
								href="/profile/api-tokens/new"
								buttonVariant={ButtonVariant.Outlined}
								external={false}
							>
								Create API Token
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col">
					{/* Outside the Suspense, so the box keeps focus while results load. */}
					<Show when={hasTokens() || listSearch.isSearching()}>
						<SearchInput
							id="api-token-search"
							placeholder="Search API tokens by name"
							value={listSearch.text}
							onInput={listSearch.setText}
						/>
					</Show>
					{/* Keeps the pagination pinned to the bottom, below the search box. */}
					<div class="flex-1 min-h-0 flex flex-col justify-between">
						<ErrorBoundary
							fallback={(err, reset) => (
								<div class="flex flex-col items-center justify-center gap-4 py-16">
									<p class="text-error text-sm">Error loading API tokens: {err.message}</p>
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
										<span class="text-sm">Loading API tokens...</span>
									</div>
								}
							>
								<Show
									when={(apiTokensQuery.data?.tokens?.length ?? 0) > 0}
									fallback={
										listSearch.isSearching() ? (
											<NoSearchMatches
												resource="API Tokens"
												query={listSearch.query}
												onClear={listSearch.clear}
											/>
										) : (
											<EmptyState
												title="No API Tokens Created"
												description="Create a token to access the Patr API programmatically."
												action={
													<Link
														href="/profile/api-tokens/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Create API Token
													</Link>
												}
											/>
										)
									}
								>
									<Table
										column_grids={["flex-4", "flex-4", "flex-4"]}
										headings={["Token Name", "Created", "Expiry"]}
										rows={apiTokensQuery.data?.tokens || []}
										renderRow={(token) => {
											const goToDetail = () =>
												navigate({ to: `/profile/api-tokens/${token.id}` });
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
													<td
														role="cell"
														class="flex-4 flex items-center justify-start min-w-0"
													>
														<span class="truncate font-medium text-white">
															{token.name}
														</span>
													</td>
													<td
														role="cell"
														class="flex-4 flex items-center justify-start min-w-0"
													>
														<span class="text-grey">
															{formatRelativeTime(token.created) || "Unknown"}
														</span>
													</td>
													<td
														role="cell"
														class="flex-4 flex items-center justify-start min-w-0"
													>
														<span class="text-grey">
															{token.tokenExp
																? formatRelativeTime(token.tokenExp)
																: "Never"}
														</span>
													</td>
												</tr>
											);
										}}
									/>
									<Pagination state={pagination} loading={apiTokensQuery.isFetching} />
								</Show>
							</Suspense>
						</ErrorBoundary>
					</div>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/profile/api-tokens/")({
	validateSearch: paginationSearch,
	component: ListApiTokens,
});
