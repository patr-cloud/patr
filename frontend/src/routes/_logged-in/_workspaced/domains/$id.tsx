import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { useCachedRow } from "~/hooks/cached-row";
import { Title } from "@solidjs/meta";
import { createEffect, createSignal, ErrorBoundary, Show, Suspense } from "solid-js";
import {
	CreateManagedURLRequest,
	CreateManagedURLResponse,
	DeleteDomainInWorkspaceResponse,
	VerifyDomainInWorkspaceResponse,
	WorkspaceDomain,
	WithId,
} from "~/bindings";
import {
	Button,
	ButtonVariant,
	CopyableField,
	CopyableFieldVariant,
	DeleteModal,
	ErrorState,
	Input,
	InputDropdown,
	ListSkeleton,
	LoadingState,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Pagination,
	Table,
	useToast,
	fadeNextPage,
} from "~/components";
import {
	createAuthenticatedAction,
	createFormAction,
	createPaginationState,
	paginationSearch,
	recoverFromOutOfBounds,
	useGetPermissions,
	useIsAllowed,
} from "~/hooks";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useApiEnvironmentQuery, useDomainInfoQuery, useManagedUrlsQuery, useResourcesInfoQuery } from "~/hooks/fetch";
import { domainKeys, managedUrlKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";
import { DEPLOYMENT_DOMAIN, IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import DeploymentOption from "./-components/deployment-option";
import { managedUrlName } from "~/utils/func";
import ManageUrlRow from "./-components/managed-url-component";
import { requireUuidParam } from "~/utils/validation";

type urlTypeT = "proxyUrl" | "redirect" | "proxyDeployment";

const URL_COLUMN_GRIDS = ["flex-4", "flex-4", "flex-2", "flex-2"];
const URL_HEADINGS = ["URL", "Type", "Served by Patr", "Actions"];

const DomainInfo = () => {
	const params = Route.useParams();

	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const apiEnvironment = useApiEnvironmentQuery();

	// On cloud we point CNAMEs at `ingress.{deployment-domain}`; on
	// self-hosted the operator's `baseDomain` from /api/info IS the ingress
	// host (no separate ingress subdomain). Cloud value is build-time
	// constant, self-hosted value may still be loading.
	const ingressHost = () =>
		IS_CLOUD
			? DEPLOYMENT_DOMAIN
				? `ingress.${DEPLOYMENT_DOMAIN}`
				: "your ingress hostname"
			: apiEnvironment.data?.deploymentType === "selfHosted"
				? apiEnvironment.data.baseDomain
				: "Loading...";

	const [subDomain, setSubDomain] = createSignal("");
	const [path, setPath] = createSignal("");
	const [urlType, setUrlType] = createSignal<urlTypeT | null>(null);
	const [target, setTarget] = createSignal<string | null>(null);
	const [deploymentPort, setDeploymentPort] = createSignal<number | null>(null);

	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const domainInfoQuery = useDomainInfoQuery(() => params().id);
	const domainPermissions = useGetPermissions("domain", () => params().id);
	const canAddManagedUrl = useIsAllowed("managedURL", "add");
	// Not read while it's pending, which would suspend the whole page.
	const domainInfo = () => (domainInfoQuery.isPending ? undefined : domainInfoQuery.data);
	const cachedRow = useCachedRow<WithId<WorkspaceDomain>>(
		(wsId) => [...domainKeys.all(wsId), "list"],
		"domains",
		() => params().id
	);
	const managedUrlsQuery = useManagedUrlsQuery(
		() => params().id,
		() => search().page?.toString(),
		() => search().count?.toString()
	);

	// Resolve the page's deployment targets to names, in one lookup.
	const deploymentsInfoQuery = useResourcesInfoQuery(() => [
		...new Set(
			((managedUrlsQuery.isPending ? undefined : managedUrlsQuery.data)?.urls ?? []).flatMap((url) =>
				url.type === "proxyDeployment" ? [url.deploymentId] : []
			)
		),
	]);
	const deploymentName = (deploymentId: string) => {
		// Checked through status first so a cold lookup doesn't suspend the table.
		if (!deploymentsInfoQuery.isSuccess || deploymentsInfoQuery.isPlaceholderData) return "…";
		return deploymentsInfoQuery.data?.get(deploymentId)?.name ?? undefined;
	};

	createEffect(() => {
		const totalCount = managedUrlsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => managedUrlsQuery.isError,
		() => managedUrlsQuery.error?.message,
		pagination
	);

	const refetchDomainInfo = () => {
		const wsId = workspaceId();
		if (wsId) {
			queryClient.invalidateQueries({ queryKey: domainKeys.detail(wsId, params().id) });
		}
	};

	const refetchManagedUrls = async () => {
		const wsId = workspaceId();
		if (wsId) {
			return queryClient.invalidateQueries({ queryKey: managedUrlKeys.list(wsId, params().id) });
		}
	};

	const {
		onSubmit: onSubmitCreateManagedUrl,
		isLoading: isCreatingManagedUrl,
		isDone: isManagedUrlCreated,
	} = createFormAction(async ({ workspaceId }) => {
		const domainId = params().id;

		if (!domainId) {
			toast("Domain ID is missing", "error");
			return;
		}

		const urlTypeVal = urlType();
		const targetVal = target();
		if (!urlTypeVal || !subDomain() || !targetVal) {
			toast("Please fill in all required fields", "error");
			return;
		}

		const base = {
			domainId,
			subDomain: subDomain(),
			path: path(),
		};

		let requestBody: CreateManagedURLRequest;
		switch (urlTypeVal) {
			case "proxyDeployment":
				requestBody = {
					...base,
					type: "proxyDeployment",
					deploymentId: targetVal,
					port: deploymentPort() || 80,
				};
				break;
			case "proxyUrl":
				requestBody = { ...base, type: "proxyUrl", url: targetVal, httpOnly: false };
				break;
			case "redirect":
				requestBody = {
					...base,
					type: "redirect",
					url: targetVal,
					permanentRedirect: false,
					httpOnly: false,
				};
				break;
		}

		const response = await httpRequest<CreateManagedURLResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId}/managed-url`,
			{
				method: "POST",
				body: JSON.stringify(requestBody),
			}
		);

		if (!response.ok) {
			console.error("Failed to create managed URL:", response.data.error);
			toast("Failed to create managed URL", "error");
			return;
		}

		toast("Managed URL created successfully", "success");
		setSubDomain("");
		setPath("");
		setUrlType(null);
		setTarget(null);
		setDeploymentPort(null);
		refetchManagedUrls();
		return true;
	});

	const { execute: onVerifyClick, isLoading: verifyLoading } = createAuthenticatedAction(async ({ workspaceId }) => {
		const domainId = params().id;

		if (!domainId) {
			toast("Unable to verify domain", "error");
			return;
		}

		const verifyResp = await httpRequest<VerifyDomainInWorkspaceResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId}/domain/${domainId}/verify`,
			{ method: "POST" }
		);

		if (!verifyResp.ok) {
			console.error("Failed to verify domain:", verifyResp.data.error);
			toast("Failed to verify domain", "error");
			return;
		}

		if (!verifyResp.data.verified) {
			toast("Verification record not found yet. DNS changes can take a while to propagate.", "error");
			return;
		}

		toast("Domain verified", "success");
		refetchDomainInfo();
	});

	const { execute: onClickDelete, isLoading: deleteLoading } = createAuthenticatedAction(
		async ({ accessToken, workspaceId }) => {
			const domainId = params().id;

			if (!workspaceId || !accessToken || !domainId) {
				toast("Unable to delete domain", "error");
				return;
			}

			const deleteDomainResp = await httpRequest<DeleteDomainInWorkspaceResponse>(
				`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId}/domain/${domainId}`,
				{ method: "DELETE" }
			);

			if (!deleteDomainResp.ok) {
				console.error("Failed to delete domain:", deleteDomainResp.data.error);
				if (deleteDomainResp.data.error === "resourceInUse") {
					toast("Cannot delete domain: Domain is in use by managed URL(s)", "error");
					return;
				}
				toast("Failed to delete domain", "error");
				return;
			}

			toast("Domain deleted successfully", "success");
			fadeNextPage();
			navigate({ to: "/domains" });
		}
	);

	const urlInput = () => {
		const urlTypeVal = urlType();
		switch (urlTypeVal) {
			case "proxyDeployment":
				return (
					<DeploymentOption
						deployment={target()}
						onSelectDeployment={(value) => setTarget(value)}
						port={deploymentPort() || 80}
						onPortChange={(port) => setDeploymentPort(port)}
					/>
				);
			default:
				return <Input disabled={true} placeholder="Select URL Type" class="flex-4" />;
		}
	};

	return (
		<>
			<Title>Domain Details | Patr</Title>
			<PageContainer>
				<ErrorBoundary
					fallback={(err, reset) => (
						<ErrorState message={`Error loading domain details: ${err.message}`} onRetry={reset} />
					)}
				>
					<Show
						when={domainInfo() || !domainInfoQuery.isError}
						fallback={
							<ErrorState
								message={`Error loading domain details: ${domainInfoQuery.error?.message}`}
								onRetry={() => domainInfoQuery.refetch()}
							/>
						}
					>
						<PageContainerHead
							breadcrumbs={[
								{
									label: "Domains",
									url: "/domains",
								},
								{
									label: domainInfo()?.name ?? cachedRow()?.name,
									morphId: params().id,
								},
							]}
							subText="Configure custom domains to route traffic to your deployments."
							actions={() => (
								<Show when={domainInfo()}>
									<div class="flex items-center justify-center gap-2">
										<Show when={domainPermissions().delete}>
											<DeleteModal
												isLoading={deleteLoading()}
												title="Delete Domain"
												onClickDelete={(e) => {
													e.preventDefault();
													onClickDelete();
												}}
												resourceName={domainInfo()?.name ?? ""}
											/>
										</Show>
										<Show when={domainPermissions().verify && !domainInfo()?.isVerified}>
											<Button
												type="button"
												onClick={(e) => {
													e.preventDefault();
													onVerifyClick();
												}}
												variant={ButtonVariant.Contained}
												loading={verifyLoading()}
												loadingContent={() => <>Verifying...</>}
											>
												Verify
											</Button>
										</Show>
									</div>
								</Show>
							)}
						/>
						<PageContainerBody>
							<Show when={domainInfo()} fallback={<LoadingState label="Loading domain..." />}>
								<Show when={canAddManagedUrl()}>
									<form
										class="mb-2 p-lg bg-secondary-light rounded-xs"
										onSubmit={onSubmitCreateManagedUrl}
									>
										<h1 class="text-lg mb-3">Create New Managed URL</h1>
										<div class="flex flex-col items-start justify-center gap-2 w-full">
											<div class="flex items-center justify-center gap-3 w-full">
												<Input
													onInput={(e) => setSubDomain(e.currentTarget.value)}
													value={subDomain()}
													styleVariant="medium"
													class="flex-2"
													placeholder="Sub-domain"
												/>
												<span class="h-full">.</span>
												<Input
													disabled={true}
													value={domainInfo()?.name}
													class="flex-2"
													placeholder="Domain"
												/>
												<span>/</span>
												<Input
													styleVariant="medium"
													onInput={(e) => setPath(e.currentTarget.value)}
													value={path()}
													class="flex-2"
													placeholder="Path"
												/>
											</div>
											<p class="mx-2">Will point to</p>
											<div class="flex items-center justify-center gap-2 w-full">
												<InputDropdown
													onSelect={(value) => setUrlType(value as urlTypeT)}
													value={urlType() || undefined}
													options={[
														{
															label: "Deployments",
															value: "proxyDeployment",
														},
													]}
													class="flex-2 m-0"
													styleVariant="medium"
													placeholder="Type"
												/>
												<div class="flex-10">{urlInput()}</div>
											</div>

											<div class="w-full flex justify-end mt-4">
												<Button
													loading={isCreatingManagedUrl}
													loadingContent={() => <>Creating...</>}
													done={isManagedUrlCreated()}
													variant={ButtonVariant.Contained}
												>
													Create
												</Button>
											</div>
										</div>

										<div class="mt-4 bg-secondary-dark p-4 rounded border border-white/5">
											<h4 class="text-white text-sm font-semibold mb-2">
												Managed URL Instructions
											</h4>

											<p class="text-gray-400 text-sm space-y-1">
												To configure this Managed URL, please update your DNS settings to point
												to our servers. If you have already updated your DNS settings, please
												allow some time for the changes to propagate.
											</p>

											<Table
												column_grids={["flex-2", "flex-5", "flex-5"]}
												headings={["Type", "Name", "Value"]}
												class="mt-2"
												rows={[
													{
														type: "CNAME",
														name: managedUrlName(
															subDomain() || "(subdomain)",
															domainInfo()?.name || "your-domain.com"
														),
														target: ingressHost(),
													},
												]}
												renderRow={(record) => (
													<tr class="table-row text-sm">
														<td class="flex-2 pl-3 flex items-center justify-center">
															<CopyableField
																value={record.type}
																variant={CopyableFieldVariant.Text}
															/>
														</td>
														<td class="flex-5 flex items-center justify-center min-w-0">
															<CopyableField
																value={record.name}
																variant={CopyableFieldVariant.Text}
																innerClass="max-w-full"
															/>
														</td>
														<td class="flex-5 pl-20 flex items-center justify-center min-w-0">
															<CopyableField
																value={record.target}
																variant={CopyableFieldVariant.Text}
																innerClass="max-w-full"
															/>
														</td>
													</tr>
												)}
											/>
										</div>
									</form>
								</Show>

								<div class="flex flex-col gap-2 items-start w-5/5 mt-4">
									<Suspense
										fallback={
											<ListSkeleton
												label="Loading managed URLs..."
												column_grids={URL_COLUMN_GRIDS}
												headings={URL_HEADINGS}
												cells={["text", "text", "icon", "icon"]}
											/>
										}
									>
										<Table
											stale={managedUrlsQuery.isPlaceholderData}
											column_grids={URL_COLUMN_GRIDS}
											rows={managedUrlsQuery.data?.urls || []}
											headings={URL_HEADINGS}
											renderRow={(item) =>
												domainInfo() && (
													<ManageUrlRow
														domainInfo={domainInfo()!}
														managedUrl={item}
														onUpdate={refetchManagedUrls}
														deploymentName={deploymentName}
													/>
												)
											}
										/>
										<Pagination
											class="w-full"
											state={pagination}
											loading={managedUrlsQuery.isPlaceholderData}
										/>
									</Suspense>
								</div>
							</Show>
						</PageContainerBody>
					</Show>
				</ErrorBoundary>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/domains/$id")({
	beforeLoad: ({ params }) => requireUuidParam(params.id),
	validateSearch: paginationSearch,
	component: DomainInfo,
});
