import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { useCachedRow } from "~/hooks/cached-row";
import { ContainerRepository, WithId } from "~/bindings";
import { Title } from "@solidjs/meta";
import { createSignal, ErrorBoundary, Match, Show, Switch } from "solid-js";
import {
	DeleteModal,
	ErrorState,
	HeadTab,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	useToast,
	fadeNextPage,
} from "~/components";
import { createAsyncAction, useAuthState, useIsAllowed } from "~/hooks";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useContainerRegistryInfoQuery, useContainerManifestsQuery, useRegistryHost } from "~/hooks/fetch";
import { containerRegistryKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";
import { httpRequest } from "~/utils/http-request";
import General from "./-components/general";
import Versions, { VersionsSkeleton } from "./-components/versions";
import { requireUuidParam } from "~/utils/validation";

const ContainerRepositoryInfo = () => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const registryHost = useRegistryHost();
	const toast = useToast();
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const params = Route.useParams();
	const isAllowedDelete = useIsAllowed("containerRegistryRepository", "delete", () => params().id);
	const search = Route.useSearch();
	const [isDeleteModalOpen, setIsDeleteModalOpen] = createSignal(false);
	const tab = () => search().tab;

	const repoInfoQuery = useContainerRegistryInfoQuery(() => params().id);
	const manifestsQuery = useContainerManifestsQuery(() => params().id);

	// Not read while it's pending, which would suspend the whole page.
	const repoInfo = () => (repoInfoQuery.isPending ? undefined : repoInfoQuery.data);
	const cachedRow = useCachedRow<WithId<ContainerRepository>>(
		(wsId) => [...containerRegistryKeys.all(wsId), "list"],
		"repositories",
		() => params().id
	);

	const refetchManifests = async () => {
		const wsId = workspaceId();
		if (wsId) {
			queryClient.invalidateQueries({ queryKey: containerRegistryKeys.allTags(wsId, params().id) });
			queryClient.invalidateQueries({ queryKey: containerRegistryKeys.detail(wsId, params().id) });
			queryClient.invalidateQueries({ queryKey: containerRegistryKeys.usage(wsId) });
			return queryClient.invalidateQueries({ queryKey: containerRegistryKeys.manifests(wsId, params().id) });
		}
	};

	const { execute: deleteRepository, isLoading: isDeleting } = createAsyncAction(async () => {
		const auth = authState();
		const currentWorkspace = workspaceId();
		const repository = repoInfoQuery.data;

		if (!auth || auth.type !== "LoggedIn" || !currentWorkspace || !repository) {
			return;
		}

		const resp = await httpRequest(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId()}/container-registry/${params().id}`,
			{ method: "DELETE" }
		);
		if (!resp.ok) {
			toast("Failed to delete repository", "error");
			return;
		}

		toast("Repository deleted successfully", "success");
		fadeNextPage();
		navigate({ to: "/container-registry" });
	});

	return (
		<>
			<Title>Repository Details | Patr</Title>
			<PageContainer>
				<ErrorBoundary
					fallback={(err, reset) => (
						<ErrorState message={`Error loading repository: ${err.message}`} onRetry={reset} />
					)}
				>
					<Show
						when={repoInfo() || !repoInfoQuery.isError}
						fallback={
							<ErrorState
								message={`Error loading repository: ${repoInfoQuery.error?.message}`}
								onRetry={() => repoInfoQuery.refetch()}
							/>
						}
					>
						<PageContainerHead
							breadcrumbs={[
								{
									label: "Container Repositories",
									url: "/container-registry",
								},
								{
									label: repoInfo()?.repository.name ?? cachedRow()?.name,
									morphId: params().id,
								},
							]}
							subText="Store and manage container images for your deployments"
							class="justify-between items-center"
							actions={() => (
								<div class="flex items-center justify-end gap-3">
									<Show when={isAllowedDelete() && repoInfo()?.repository.name}>
										<DeleteModal
											title="Do You Really Want to Delete This Repository?"
											resourceName={repoInfo()?.repository.name ?? ""}
											isLoading={isDeleting()}
											onClickDelete={(e) => {
												e.preventDefault();
												deleteRepository();
											}}
											isOpen={isDeleteModalOpen}
											setIsOpen={setIsDeleteModalOpen}
										/>
									</Show>
								</div>
							)}
							bottomContent={() => (
								<HeadTab
									tab={tab}
									tabItems={[
										{
											label: "Overview",
											value: "",
											onClick: (value) =>
												navigate({
													to: "/container-registry/$id",
													params: { id: params().id },
													search: { tab: value },
												}),
										},
										{
											label: "Images",
											value: "images",
											onClick: (value) =>
												navigate({
													to: "/container-registry/$id",
													params: { id: params().id },
													search: { tab: value },
												}),
										},
									]}
								/>
							)}
						/>

						<PageContainerBody tab={tab()} class="flex flex-col justify-between gap-8">
							<Switch fallback={<General repoId={params().id} repositoryInfo={repoInfo} />}>
								<Match when={tab() === "images"}>
									<Show
										when={manifestsQuery.isPending ? undefined : manifestsQuery.data}
										fallback={<VersionsSkeleton />}
									>
										{(manifestList) => (
											<Versions
												repoId={params().id}
												imagePath={`${registryHost()}/${workspaceId() ?? ""}/${
													repoInfo()?.repository.name ?? ""
												}`}
												manifests={manifestList}
												refetch={refetchManifests}
											/>
										)}
									</Show>
								</Match>
							</Switch>
						</PageContainerBody>
					</Show>
				</ErrorBoundary>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/container-registry/$id")({
	beforeLoad: ({ params }) => requireUuidParam(params.id),
	validateSearch: (search: Record<string, unknown>): { tab: string } => ({
		tab: (search.tab as string) || "",
	}),
	component: ContainerRepositoryInfo,
});
