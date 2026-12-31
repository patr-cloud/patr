import { createFileRoute, linkOptions, useNavigate } from "@tanstack/solid-router";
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
	ListSkeleton,
	Pagination,
	StatusChip,
	ClickableCard,
	ClickableRow,
	ErrorState,
	IconButton,
	morphTarget,
} from "~/components";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { httpRequest } from "~/utils/http-request";
import { VerifyDomainInWorkspaceResponse } from "~/bindings";
import { EventT } from "~/utils/types";
import { useIsAllowed, createPaginationState, recoverFromOutOfBounds, paginationSearch } from "~/hooks";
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
					<Button
						variant={ButtonVariant.Contained}
						onClick={onVerifyClick}
						loading={loading}
						loadingContent={() => <>Verifying...</>}
					>
						Verify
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
					<IconButton label="Verify domain" onClick={() => setOpen(true)} class="-my-1">
						<FiAlertCircle size={14} class="text-yellow-500" />
					</IconButton>
				)}
				renderModalContent={(close) => (
					<DNSRecords domainId={props.domain.id} domainName={props.domain.name} closeFn={close} />
				)}
			/>
		</Show>
	);
};

const DomainCard = (props: { item: WorkspaceDomain }) => {
	return (
		<ClickableCard
			label={`Open domain ${props.item.name}`}
			link={linkOptions({ to: "/domains/$id", params: { id: props.item.id } })}
		>
			<div class="flex justify-between items-start gap-2 mb-2">
				<h3 data-morph={morphTarget(props.item.id)} class="font-medium text-white truncate min-w-0">
					{props.item.name}
				</h3>
				<div class="flex items-center gap-2 shrink-0" data-no-open>
					<StatusChip status={props.item.isVerified ? "verified" : "not verified"} />
					<Show when={!props.item.isVerified}>
						<VerificationIcon domain={props.item} />
					</Show>
				</div>
			</div>
		</ClickableCard>
	);
};

const COLUMN_GRIDS = ["flex-5", "flex-4"];
const HEADINGS = ["Domain", "Status"];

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
		() => search().count?.toString()
	);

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

	const isEmpty = () => !domainsQuery.isPending && (domainsQuery.data?.domains?.length ?? 0) === 0;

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
						<Show when={isCreateAllowed() && !isEmpty()}>
							<Link href="/domains/new" buttonVariant={ButtonVariant.Outlined} external={false}>
								Add Domain
							</Link>
						</Show>
					)}
				/>
				<PageContainerBody class="flex flex-col justify-between">
					<ErrorBoundary
						fallback={(err, reset) => (
							<ErrorState message={`Error loading domains: ${err.message}`} onRetry={reset} />
						)}
					>
						<Suspense
							fallback={
								<ListSkeleton
									label="Loading domains..."
									column_grids={COLUMN_GRIDS}
									headings={HEADINGS}
									cells={["text", "chip"]}
									card={{ chip: true }}
								/>
							}
						>
							<Show
								when={(domainsQuery.data?.domains?.length ?? 0) > 0}
								fallback={
									domainsQuery.isLoadingError ? (
										<ErrorState
											message={`Error loading domains: ${domainsQuery.error?.message}`}
											onRetry={() => void domainsQuery.refetch()}
										/>
									) : (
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
									)
								}
							>
								<div class="md:hidden flex flex-col gap-2" data-stale={domainsQuery.isPlaceholderData}>
									<For each={domainsQuery.data?.domains || []}>
										{(item) => <DomainCard item={item} />}
									</For>
								</div>
								<div class="hidden md:block">
									<Table
										stale={domainsQuery.isPlaceholderData}
										column_grids={COLUMN_GRIDS}
										rows={domainsQuery.data?.domains || []}
										headings={HEADINGS}
										renderRow={(item) => (
											<ClickableRow
												link={linkOptions({ to: "/domains/$id", params: { id: item.id } })}
											>
												<td role="cell" class="flex-5 flex items-center justify-start min-w-0">
													<span
														data-morph={morphTarget(item.id)}
														class="truncate font-medium text-white"
													>
														{item.name}
													</span>
												</td>
												<td role="cell" class="flex-4 flex items-center justify-start min-w-0">
													<div class="flex items-center gap-2">
														<StatusChip
															status={item.isVerified ? "verified" : "not verified"}
														/>
														<Show when={!item.isVerified}>
															<VerificationIcon domain={item} />
														</Show>
													</div>
												</td>
											</ClickableRow>
										)}
									/>
								</div>
								<Pagination state={pagination} loading={domainsQuery.isPlaceholderData} />
							</Show>
						</Suspense>
					</ErrorBoundary>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/domains/")({
	validateSearch: paginationSearch,
	component: ListDomainsPage,
});
