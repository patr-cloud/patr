import { createFileRoute, linkOptions, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, ErrorBoundary, Show, Suspense } from "solid-js";
import {
	ButtonVariant,
	ClickableRow,
	EmptyState,
	ErrorState,
	Link,
	LoadingState,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	Table,
	morphTarget,
} from "~/components";
import { createPaginationState, recoverFromOutOfBounds, paginationSearch } from "~/hooks";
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
		() => search().count?.toString()
	);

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
						<Show when={apiTokensQuery.isSuccess && (apiTokensQuery.data?.tokens?.length ?? 0) > 0}>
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
				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading API tokens: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense fallback={<LoadingState label="Loading API tokens..." />}>
							<Show
								when={(apiTokensQuery.data?.tokens?.length ?? 0) > 0}
								fallback={
									apiTokensQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading API tokens: ${apiTokensQuery.error?.message}`}
											onRetry={() => void apiTokensQuery.refetch()}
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
									stale={apiTokensQuery.isPlaceholderData}
									column_grids={["flex-4", "flex-4", "flex-4"]}
									headings={["Token Name", "Created", "Expiry"]}
									rows={apiTokensQuery.data?.tokens || []}
									renderRow={(token) => (
										<ClickableRow
											link={linkOptions({
												to: "/profile/api-tokens/$id",
												params: { id: token.id },
											})}
										>
											<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
												<span
													data-morph={morphTarget(token.id)}
													class="truncate font-medium text-white"
												>
													{token.name}
												</span>
											</td>
											<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
												<span class="text-grey">
													{formatRelativeTime(token.created) || "Unknown"}
												</span>
											</td>
											<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
												<span class="text-grey">
													{token.tokenExp ? formatRelativeTime(token.tokenExp) : "Never"}
												</span>
											</td>
										</ClickableRow>
									)}
								/>
								<Pagination state={pagination} loading={apiTokensQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/profile/api-tokens/")({
	validateSearch: paginationSearch,
	component: ListApiTokens,
});
