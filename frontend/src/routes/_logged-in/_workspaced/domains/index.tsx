import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, createSignal, ErrorBoundary, For, Suspense, Show } from "solid-js";
import { FiAlertCircle } from "solid-icons/fi";
import {
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Table,
	Button,
	ButtonVariant,
	useToast,
	Modal,
	ModalContainer,
	CopyableField,
	CopyableFieldVariant,
	EmptyState,
	Link,
	Pagination,
	StatusChip,
	LoadingSpinner,
	SearchInput,
} from "~/components";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { httpRequest } from "~/utils/http-request";
import { VerifyDomainInWorkspaceResponse } from "~/bindings";
import { EventT } from "~/utils/types";
import {
	useIsAllowed,
	createListSearch,
	createPaginationState,
	recoverFromOutOfBounds,
	paginationSearch,
} from "~/hooks";
import { useDomainsQuery } from "~/hooks/fetch";
import type { WorkspaceDomain } from "~/hooks/fetch/domains";
import { domainKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";

const DNSRecords = (props: { domainId: string; domainName: string; closeFn: (prev: boolean) => void }) => {
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const queryClient = useQueryClient();
	const [loading, setLoading] = createSignal(false);

	const verificationRecord = () => {
		return {
			type: "TXT",
			name: `_patr-verify.${props.domainName}`,
			target: props.domainId,
		};
	};

	const onVerifyClick = async (_: EventT<MouseEvent, HTMLButtonElement>) => {
		setLoading(true);

		const wsId = workspaceId();
		const domainId = props.domainId;

		if (!wsId || !domainId) {
			toast("Unable to verify domain", "error");
			setLoading(false);
			return;
		}

		const verifyResp = await httpRequest<VerifyDomainInWorkspaceResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/domain/${domainId}/verify`,
			{
				method: "POST",
			}
		);

		setLoading(false);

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
		queryClient.invalidateQueries({ queryKey: domainKeys.all(wsId) });
		props.closeFn(false);
	};

	return (
		<ModalContainer
			style={{
				width: "60rem",
			}}
			onClick={(e) => {
				e.stopPropagation();
			}}
			closeFn={props.closeFn}
		>
			<p class="text-primary text-md mb-2">To verify domain, add the following DNS record:</p>
			<div class="mb-4">
				<Table
					column_grids={["flex-2", "flex-5", "flex-5"]}
					headings={["Type", "Name", "Value"]}
					rows={[verificationRecord()]}
					renderRow={(record) => (
						<tr class="table-row text-sm">
							<td class="flex-2 flex items-center justify-center">
								<CopyableField variant={CopyableFieldVariant.Text} value={record.type} />
							</td>
							<td class="flex-5 flex items-center justify-center min-w-0">
								<CopyableField
									variant={CopyableFieldVariant.Text}
									value={record.name}
									innerClass="truncate max-w-full"
								/>
							</td>
							<td class="flex-5 flex items-center justify-center min-w-0">
								<CopyableField
									variant={CopyableFieldVariant.Text}
									value={record.target}
									innerClass="truncate max-w-full"
								/>
							</td>
						</tr>
					)}
				/>
				<p class="text-gray-400 text-xs mt-2">
					After adding the DNS record, it may take up to 24 hours to propagate (but is usually done within a
					few minutes).
				</p>

				<div class="w-full flex items-center justify-end mt-4">
					<Button variant={ButtonVariant.Contained} onClick={onVerifyClick} disabled={loading()}>
						{loading() ? "Verifying..." : "Verify"}
					</Button>
				</div>
			</div>
		</ModalContainer>
	);
};

const VerificationIcon = (props: { domain: WorkspaceDomain }) => {
	const canVerify = useIsAllowed("domain", "verify", () => props.domain.id);

	return (
		<Show when={!props.domain.isVerified && canVerify()} fallback={null}>
			<Modal
				renderTrigger={(setOpen) => (
					<Button
						variant={ButtonVariant.Plain}
						aria-label="Verify domain"
						onClick={(e: EventT<MouseEvent, HTMLButtonElement>) => {
							e.stopPropagation();
							setOpen(true);
						}}
					>
						<FiAlertCircle
							size={22}
							class="text-yellow-500 cursor-pointer hover:bg-white/10 transition-colors rounded p-1"
						/>
					</Button>
				)}
				renderModalContent={(close) => (
					<DNSRecords domainId={props.domain.id} domainName={props.domain.name} closeFn={close} />
				)}
			/>
		</Show>
	);
};

const DomainCard = (props: { item: WorkspaceDomain }) => {
	const navigate = useNavigate();
	const goToDetail = () => navigate({ to: `/domains/${props.item.id}` });

	return (
		<article
			role="button"
			tabIndex={0}
			aria-label={`Open domain ${props.item.name}`}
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
				<div class="flex items-center gap-2 shrink-0" onClick={(e) => e.stopPropagation()}>
					<StatusChip status={props.item.isVerified ? "verified" : "not verified"} />
					<Show when={!props.item.isVerified}>
						<VerificationIcon domain={props.item} />
					</Show>
				</div>
			</div>
		</article>
	);
};

const ListDomainsPage = () => {
	const navigate = useNavigate();

	const isCreateAllowed = useIsAllowed("domain", "add");
	const search = Route.useSearch();
	const pagination = createPaginationState({
		search: () => search(),
		navigate,
	});

	const domainsQuery = useDomainsQuery(
		() => search().page?.toString(),
		() => search().count?.toString(),
		() => search().q
	);
	const listSearch = createListSearch({ search: () => search(), navigate });
	const hasDomains = () => domainsQuery.isSuccess && domainsQuery.data.domains.length > 0;

	createEffect(() => {
		const totalCount = domainsQuery.data?.totalCount;
		if (totalCount !== undefined) {
			pagination.setTotalCount(totalCount);
		}
	});

	recoverFromOutOfBounds(
		() => domainsQuery.isError,
		() => domainsQuery.error?.message,
		pagination
	);

	return (
		<>
			<Title>Domains | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Domains",
						},
					]}
					subText="Configure custom domains to route traffic to your deployments."
					actions={() => (
						<Show
							// The empty state carries its own button, unless it's a search
							// that matched nothing.
							when={isCreateAllowed() && (hasDomains() || listSearch.isSearching())}
						>
							<Link
								href="/domains/new"
								buttonVariant={ButtonVariant.Outlined}
								external={false}
								class="py-1.5! px-3! text-md h-10"
							>
								Add Domain
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col">
					{/* Outside the Suspense, so the box keeps focus while results load. */}
					<Show when={hasDomains() || listSearch.isSearching()}>
						<SearchInput
							id="domain-search"
							placeholder="Search domains"
							value={listSearch.text}
							onInput={listSearch.setText}
						/>
					</Show>
					{/* Keeps the pagination pinned to the bottom, below the search box. */}
					<div class="flex-1 min-h-0 flex flex-col justify-between">
						<ErrorBoundary
							fallback={(err, reset) => (
								<div class="flex flex-col items-center justify-center gap-4 py-16">
									<p class="text-error text-sm">Error loading domains: {err.message}</p>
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
										<span class="text-sm">Loading domains...</span>
									</div>
								}
							>
								<Show
									when={(domainsQuery.data?.domains?.length ?? 0) > 0 || listSearch.isSearching()}
									fallback={
										<EmptyState
											title="No Domains Added"
											description={
												isCreateAllowed()
													? "Register a custom domain to route traffic to your deployments."
													: undefined
											}
											action={
												isCreateAllowed() ? (
													<Link
														href="/domains/new"
														buttonVariant={ButtonVariant.Outlined}
														external={false}
													>
														Add Domain
													</Link>
												) : undefined
											}
										/>
									}
								>
									<div class="md:hidden flex flex-col gap-2">
										<Show when={(domainsQuery.data?.domains?.length ?? 0) === 0}>
											<p class="p-md text-center text-grey bg-secondary-light rounded-xs">
												No domains found
											</p>
										</Show>
										<For each={domainsQuery.data?.domains || []}>
											{(item) => <DomainCard item={item} />}
										</For>
									</div>
									<div class="hidden md:block">
										<Table
											column_grids={["flex-5", "flex-4"]}
											rows={domainsQuery.data?.domains || []}
											headings={["Domain", "Status"]}
											emptyMessage="No domains found"
											renderRow={(item) => {
												const goToDetail = () => navigate({ to: `/domains/${item.id}` });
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
															class="flex-5 flex items-center justify-start min-w-0"
														>
															<span class="truncate font-medium text-white">
																{item.name}
															</span>
														</td>
														<td
															role="cell"
															class="flex-4 flex items-center justify-start min-w-0"
														>
															<div class="flex items-center gap-2">
																<StatusChip
																	status={
																		item.isVerified ? "verified" : "not verified"
																	}
																/>
																<Show when={!item.isVerified}>
																	<VerificationIcon domain={item} />
																</Show>
															</div>
														</td>
													</tr>
												);
											}}
										/>
									</div>
									<Pagination state={pagination} loading={domainsQuery.isFetching} />
								</Show>
							</Suspense>
						</ErrorBoundary>
					</div>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/domains/")({
	validateSearch: paginationSearch,
	component: ListDomainsPage,
});
