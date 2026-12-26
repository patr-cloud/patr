import { FiChevronDown, FiExternalLink, FiLink } from "solid-icons/fi";
import { createEffect, createMemo, createSignal, Show } from "solid-js";
import { useNavigate } from "@tanstack/solid-router";
import { ExposedPortType, GetDeploymentInfoResponse, UpdateDeploymentResponse } from "~/bindings";
import {
	Button,
	ButtonVariant,
	CopyableField,
	CopyableFieldVariant,
	Input,
	InputType,
	InputDropdown,
	Label,
	Modal,
	ModalContainer,
	RangeSlider,
	ToggleSwitch,
	UnsavedChangesGuard,
	useToast,
} from "~/components";
import { useAuthState, useIsMounted } from "~/hooks";
import useIsAllowed, { useGetPermissions } from "~/hooks/is-allowed";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import {
	useContainerRegistryInfoQuery,
	useDeploymentInfoQuery,
	useRunnerInfoQuery,
	useRunnersInfiniteQuery,
	useUserPermissionsQuery,
	useRegistryHost,
} from "~/hooks/fetch";
import { deploymentKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";
import { Color } from "~/utils/color";
import { PATR_REGISTRY } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { EventT } from "~/utils/types";
import PortInput from "./port";
import { isSameUpdate, toUpdateRequest } from "./utils";

/** Hostnames an image's registry may be stored as when it's Docker Hub. */
const DOCKER_HUB_REGISTRIES = ["docker.io", "index.docker.io", "registry-1.docker.io", "registry.hub.docker.com"];

interface DeploymentInfoProps {
	deploymentId: string;
}

const DeploymentInfoUpdate = (props: DeploymentInfoProps) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const registryHost = useRegistryHost();
	const toast = useToast();
	const queryClient = useQueryClient();
	const navigate = useNavigate();

	const deploymentQuery = useDeploymentInfoQuery(() => props.deploymentId);
	const [runnerSearch, setRunnerSearch] = createSignal("");
	const runnersQuery = useRunnersInfiniteQuery(runnerSearch);

	// Local signal for form editing — initialized from query data and kept in sync
	const [localInfo, setLocalInfo] = createSignal<GetDeploymentInfoResponse | undefined>(undefined);

	createEffect(() => {
		if (deploymentQuery.data && !localInfo()) {
			setLocalInfo(deploymentQuery.data);
		}
	});

	const loadedRunners = () => runnersQuery.data?.pages.flatMap((page) => page.runners) ?? [];

	// The picker only holds the pages scrolled so far, so the selected runner
	// may not be among them yet. Fetch it on its own so the field isn't blank.
	const missingRunnerId = () => {
		const id = localInfo()?.runner;
		return id && !loadedRunners().some((runner) => runner.id === id) ? id : "";
	};
	const missingRunnerQuery = useRunnerInfoQuery(missingRunnerId);

	const runnerOptions = () => {
		const options = loadedRunners().map((runner) => ({ value: runner.id, label: runner.name }));
		// Read through `isSuccess` so a pending fetch doesn't suspend the form.
		const missing = missingRunnerQuery.isSuccess ? missingRunnerQuery.data?.runner : undefined;
		if (missing && missingRunnerId() === missing.id) {
			options.unshift({ value: missing.id, label: missing.name });
		}
		return options;
	};

	/** The repository the deployment's image comes from, when it's in the Patr registry. */
	const patrRepositoryId = () => {
		const info = localInfo();
		return info && info.registry === PATR_REGISTRY && "repositoryId" in info
			? (info.repositoryId as string)
			: undefined;
	};

	const isMounted = useIsMounted();
	const userPermissionsQuery = useUserPermissionsQuery();
	const canViewRepository = useIsAllowed("containerRegistryRepository", "view", () => patrRepositoryId() ?? "");

	// Skipped without access to the repository: the request could only fail.
	const repositoryQuery = useContainerRegistryInfoQuery(() =>
		canViewRepository() ? (patrRepositoryId() ?? "") : ""
	);

	/**
	 * What the image field shows for a Patr registry image: the repository's name.
	 * Falls back to its ID when the name can't be read, and stays blank while that's unknown.
	 */
	const patrImageName = () => {
		// Read through `isSuccess` so a pending fetch doesn't suspend the form.
		if (repositoryQuery.isSuccess) return repositoryQuery.data.repository.name;
		const noAccess = isMounted() && userPermissionsQuery.isFetched && !canViewRepository();
		return noAccess || repositoryQuery.isError ? (patrRepositoryId() ?? "") : "";
	};

	/** The image's Docker Hub page, when it's pulled from Docker Hub. */
	const dockerHubUrl = () => {
		const info = localInfo();
		if (!info?.registry || !DOCKER_HUB_REGISTRIES.includes(info.registry) || !("imageName" in info)) {
			return undefined;
		}
		const segments = info.imageName.split("/").filter(Boolean);
		// Official images (`nginx`, `library/nginx`) live under `/_/`.
		if (segments.length === 1 || (segments.length === 2 && segments[0] === "library")) {
			return `https://hub.docker.com/_/${encodeURIComponent(segments[segments.length - 1])}`;
		}
		return `https://hub.docker.com/r/${segments.map(encodeURIComponent).join("/")}`;
	};

	/**
	 * The image field's start icon: Docker Hub images open their Hub page, Patr
	 * registry ones their repository. Unset otherwise, since any start icon
	 * narrows the input's padding.
	 */
	const imageLinkIcon = () => {
		if (dockerHubUrl()) {
			return () => (
				<a
					href={dockerHubUrl()}
					target="_blank"
					rel="noopener noreferrer"
					aria-label="Open on Docker Hub"
					class="text-primary flex items-center justify-center pl-md cursor-pointer"
				>
					<FiExternalLink size={16} />
				</a>
			);
		}
		if (patrRepositoryId()) {
			return () => (
				<button
					type="button"
					aria-label="Open repository"
					class="text-primary flex items-center justify-center pl-md cursor-pointer"
					// Keep the input from taking focus.
					onMouseDown={(e) => e.preventDefault()}
					onClick={() =>
						navigate({
							to: "/container-registry/$id",
							params: { id: patrRepositoryId()! },
							search: { tab: "" },
						})
					}
				>
					<FiLink size={16} />
				</button>
			);
		}
		return undefined;
	};

	const deploymentPermissions = useGetPermissions("deployment", () => props.deploymentId);

	const [_, setHasUpdated] = createSignal(false);
	const [isUpdating, setIsUpdating] = createSignal(false);
	const [portsValid, setPortsValid] = createSignal(true);
	// The runner picked while the move confirmation is open.
	const [pendingRunner, setPendingRunner] = createSignal<string>();

	// Whether the draft would change anything if saved. Update stays disabled
	// until it would.
	const isDirty = createMemo(() => {
		const info = localInfo();
		const saved = deploymentQuery.data;
		return !!info && !!saved && !isSameUpdate(info, saved);
	});

	type DeployInfo = GetDeploymentInfoResponse | undefined;
	const updateLocal = (fn: (prev: DeployInfo) => DeployInfo) => {
		setHasUpdated(true);
		setLocalInfo(fn);
	};

	// Volumes are node-local, so a deployment with any runs a single replica.
	const hasVolumes = () => Object.keys(localInfo()?.volumes ?? {}).length > 0;
	createEffect(() => {
		const info = localInfo();
		if (hasVolumes() && info && (info.minHorizontalScale > 1 || info.maxHorizontalScale > 1)) {
			updateLocal((prev) => (prev ? { ...prev, minHorizontalScale: 1, maxHorizontalScale: 1 } : undefined));
		}
	});

	const isPatrRegistry = () => {
		const info = localInfo();
		if (!info) return false;
		return info.registry === PATR_REGISTRY;
	};

	const refetchDeploymentInfo = async () => {
		const wsId = workspaceId();
		if (wsId) {
			await queryClient.invalidateQueries({ queryKey: deploymentKeys.detail(wsId, props.deploymentId) });
		}
	};

	const onSubmitUpdate = async (e: EventT<SubmitEvent, HTMLFormElement>) => {
		e.preventDefault();
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("User not logged in", "error");
			return;
		}

		// The Update button is disabled when env/ports are invalid, but form
		// submission can still be triggered via Enter on another input or
		// programmatically. Block invalid payloads defensively.
		if (!portsValid()) {
			toast("Please fix the highlighted errors before saving", "error");
			return;
		}

		const info = localInfo();
		if (!info) {
			toast("Deployment info not available", "error");
			return;
		}

		const body = toUpdateRequest(info);

		setIsUpdating(true);
		try {
			const response = await httpRequest<UpdateDeploymentResponse>(
				`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId()}/deployment/${info.id}`,
				{
					method: "PATCH",
					body: JSON.stringify(body),
				}
			);

			if (!response.ok) {
				console.error("Failed to update deployment:", response.data.error);
				toast("Failed to update deployment", "error");
				refetchDeploymentInfo();
				return;
			}

			toast("Deployment updated successfully", "success");
			// Re-seed from what the server now holds, so anything it normalised
			// doesn't leave the form looking unsaved.
			await refetchDeploymentInfo();
			setLocalInfo(deploymentQuery.data);
		} finally {
			setIsUpdating(false);
		}
	};

	return (
		<form onSubmit={onSubmitUpdate} class="flex flex-col gap-6 justify-between w-full flex-1">
			<div class="flex flex-col gap-4 items-start w-full">
				<div class="flex gap-8 items-start w-full">
					<Label parentClass="flex-2 pt-2.5" for="deployment-id" label="ID" />
					<CopyableField
						value={localInfo()?.id ?? ""}
						variant={CopyableFieldVariant.Input}
						buttonPosition="start"
						class="flex-10"
					/>
				</div>

				<div class="flex gap-8 items-start w-full">
					<Label parentClass="flex-2 pt-2.5" for="deployment-name" label="Name" />
					<Input
						class="flex-10"
						name="deployment-name"
						placeholder="Deployment Name"
						type={InputType.Text}
						disabled={!deploymentPermissions().edit}
						value={localInfo()?.name}
						onInput={(e) => {
							updateLocal((prev) => (prev ? { ...prev, name: e.currentTarget.value } : undefined));
						}}
					/>
				</div>

				<div class="flex gap-8 items-start w-full">
					<Label
						parentClass="flex-2 pt-2.5"
						label="Current Digest"
						comments="Image hash running in production"
					/>
					<div class="flex-10">
						<Show
							when={localInfo()?.currentLiveDigest}
							fallback={<Input disabled={true} placeholder="No digest available" type={InputType.Text} />}
						>
							<CopyableField
								value={localInfo()!.currentLiveDigest!}
								variant={CopyableFieldVariant.Input}
								buttonPosition="start"
								class="font-log"
							/>
						</Show>
					</div>
				</div>

				<div class="flex gap-8 items-start w-full">
					<Label parentClass="flex-2 pt-2.5" for="deployment-runner" label="Runner" />

					<InputDropdown
						class="flex-10"
						name="deployment-runner"
						placeholder="Select Runner"
						disabled={!deploymentPermissions().edit}
						value={localInfo()?.runner ?? ""}
						startIcon={() => (
							// Follows the selected runner, saved or not, so it matches the field.
							<Show when={localInfo()?.runner}>
								{(runnerId) => (
									<button
										type="button"
										aria-label="Open runner"
										class="text-primary flex items-center justify-center pl-md cursor-pointer"
										// Keep the input from taking focus and opening the options.
										onMouseDown={(e) => e.preventDefault()}
										onClick={() =>
											navigate({
												to: "/runners/$id",
												params: { id: runnerId() },
												search: { tab: "deployments" },
											})
										}
									>
										<FiLink size={16} />
									</button>
								)}
							</Show>
						)}
						endIcon={() => (
							<button>
								<FiChevronDown size={16} />
							</button>
						)}
						options={runnerOptions()}
						onLoadMore={runnersQuery.hasNextPage ? () => runnersQuery.fetchNextPage() : undefined}
						isLoadingMore={() => runnersQuery.isFetchingNextPage || runnersQuery.isPlaceholderData}
						onSearch={setRunnerSearch}
						onSelect={(runnerId) => {
							// Moving deletes the volumes on the old runner, so ask first.
							if (hasVolumes() && runnerId !== deploymentQuery.data?.runner) {
								setPendingRunner(runnerId);
								return;
							}
							updateLocal((prev) => (prev ? { ...prev, runner: runnerId } : undefined));
						}}
					/>
				</div>

				<div class="flex gap-8 items-start w-full">
					<Label parentClass="flex-2 pt-2.5" for="deployment-registry" label="Image" />
					<div class="flex-10 flex items-center gap-4 w-full">
						<Input
							value={isPatrRegistry() ? registryHost() : (localInfo()?.registry ?? "")}
							disabled={true}
							class="flex-4"
							name="deployment-registry"
							placeholder="Select Registry"
						/>

						<Input
							disabled={true}
							class="flex-6"
							placeholder="Image Name"
							type={InputType.Text}
							startIcon={imageLinkIcon()}
							value={(() => {
								const info = localInfo();
								if (!info) return "";
								if (info.registry === PATR_REGISTRY) {
									return patrImageName();
								}
								return "imageName" in info ? info.imageName : "";
							})()}
						/>

						<Input
							class="flex-2"
							disabled={!deploymentPermissions().edit}
							placeholder="Image Tag"
							type={InputType.Text}
							value={localInfo()?.imageTag ?? "N/A"}
							onInput={(e) => {
								updateLocal((prev) =>
									prev ? { ...prev, imageTag: e.currentTarget.value } : undefined
								);
							}}
						/>
					</div>
				</div>

				{/* Divider */}
				<div class="border-t border-border-color w-full mt-2" />

				<div class="flex gap-8 items-center w-full">
					<Label
						parentClass="flex-2"
						label="Horizontal Scale"
						comments={
							hasVolumes() ? "Deployments with volumes run a single replica" : "Min & max replica count"
						}
					/>
					<div class="flex-10">
						<RangeSlider
							min={1}
							max={10}
							valueLow={() => localInfo()?.minHorizontalScale ?? 1}
							valueHigh={() => localInfo()?.maxHorizontalScale ?? 2}
							disabled={!deploymentPermissions().edit || hasVolumes()}
							onChangeLow={(val) => {
								updateLocal((prev) => (prev ? { ...prev, minHorizontalScale: val } : undefined));
							}}
							onChangeHigh={(val) => {
								updateLocal((prev) => (prev ? { ...prev, maxHorizontalScale: val } : undefined));
							}}
						/>
					</div>
				</div>

				<Show when={isPatrRegistry()}>
					<div class="flex gap-8 items-center w-full">
						<Label parentClass="flex-2" label="Deploy on Push" comments="Redeploy on new image push" />
						<div class="flex-10">
							<ToggleSwitch
								checked={() => localInfo()?.deployOnPush ?? false}
								disabled={!deploymentPermissions().edit}
								onChange={(val) => {
									updateLocal((prev) => (prev ? { ...prev, deployOnPush: val } : undefined));
								}}
							/>
						</div>
					</div>
				</Show>

				{/* Divider */}
				<div class="border-t border-border-color w-full mt-2" />

				<PortInput
					disabled={() => !deploymentPermissions().edit}
					value={() => (deploymentQuery.data?.ports ?? {}) as Record<string, ExposedPortType>}
					deploymentId={localInfo()?.id}
					onChange={(next) => {
						const numericPorts: Record<number, ExposedPortType> = {};
						for (const [k, v] of Object.entries(next)) {
							numericPorts[Number(k)] = v;
						}
						updateLocal((prev) => (prev ? { ...prev, ports: numericPorts } : undefined));
					}}
					onValidityChange={setPortsValid}
				/>
			</div>

			<Show when={deploymentPermissions().edit}>
				{/* Sticky, so saving doesn't mean scrolling to the end of a long form. */}
				<div class="sticky bottom-0 z-10 w-full flex justify-end items-center gap-4 py-4 bg-secondary-dark border-t border-border-color">
					<Show when={isDirty()}>
						<span class="text-sm text-grey">Unsaved changes</span>
					</Show>
					<Button
						disabled={!isDirty() || isUpdating() || !portsValid()}
						loading={isUpdating()}
						loadingContent={() => <span>Updating...</span>}
						type="submit"
						variant="contained"
					>
						Update
					</Button>
				</div>
			</Show>

			{/* Mounted only while asking: the dropdown picks on mousedown, and an
				already-mounted modal's click-outside listener would close it on that
				same event. */}
			<Show when={pendingRunner() !== undefined}>
				<Modal
					isOpen={() => pendingRunner() !== undefined}
					setIsOpen={(v) => {
						if (!v) setPendingRunner(undefined);
					}}
					renderTrigger={() => null}
					renderModalContent={(close) => (
						<ModalContainer closeFn={() => close(false)} class="w-full">
							<h2 class="text-md text-primary font-semibold mb-4">Change the runner?</h2>
							<p class="mb-6 text-sm text-white">
								Once you save, this deployment's volumes and the data in them are deleted from its
								current runner. It starts on the new runner with empty volumes.
							</p>
							<div class="flex w-full justify-end items-center gap-4">
								<Button
									variant={ButtonVariant.Plain}
									class="cursor-pointer"
									onClick={() => close(false)}
								>
									Cancel
								</Button>
								<Button
									variant={ButtonVariant.Outlined}
									color={Color.Error}
									onClick={() => {
										const runnerId = pendingRunner();
										if (runnerId) {
											updateLocal((prev) => (prev ? { ...prev, runner: runnerId } : undefined));
										}
										close(false);
									}}
								>
									Change runner
								</Button>
							</div>
						</ModalContainer>
					)}
				/>
			</Show>

			<UnsavedChangesGuard
				when={isDirty}
				message="You have unsaved changes to this deployment. If you leave now, they'll be lost."
			/>
		</form>
	);
};

export default DeploymentInfoUpdate;
