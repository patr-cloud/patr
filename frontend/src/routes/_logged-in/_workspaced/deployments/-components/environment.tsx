import { useQueryClient } from "@tanstack/solid-query";
import { createEffect, createMemo, createSignal, Show } from "solid-js";
import { GetDeploymentInfoResponse, UpdateDeploymentResponse } from "~/bindings";
import { Button, Presence, UnsavedChangesGuard, useToast } from "~/components";
import { createAsyncAction, useAuthState, useIsMounted } from "~/hooks";
import { useDeploymentInfoQuery, useUserPermissionsQuery } from "~/hooks/fetch";
import { useGetPermissions } from "~/hooks/is-allowed";
import { deploymentKeys } from "~/hooks/query-keys";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { httpRequest } from "~/utils/http-request";
import { EventT } from "~/utils/types";
import ConfigMount from "./config-mount";
import EnvList from "./env-list";
import { isSameUpdate, toUpdateRequest } from "./utils";
import VolumeMount from "./volume-mount";

interface DeploymentEnvironmentProps {
	deploymentId: string;
}

/** Tells a user who can't edit the deployment why a section has no way to add to it. */
const NoEditAccess = (props: { section: string }) => (
	<p class="w-full text-center text-sm text-grey font-bold italic animate-fade-in">
		You don't have access to edit {props.section}.
	</p>
);

/** What the deployment's container is given at startup: env vars, config files and volumes. */
const DeploymentEnvironment = (props: DeploymentEnvironmentProps) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const queryClient = useQueryClient();

	const deploymentQuery = useDeploymentInfoQuery(() => props.deploymentId);
	const deploymentPermissions = useGetPermissions("deployment", () => props.deploymentId);
	const userPermissionsQuery = useUserPermissionsQuery();
	const isMounted = useIsMounted();

	// Permissions read as all-false until they load, so wait for them, or editors
	// see the no-access note flash on page load.
	const showNoEditAccess = () => isMounted() && !!userPermissionsQuery.data && !deploymentPermissions().edit;

	// Local draft, seeded once from the query. The update sends the whole
	// deployment, so the fields this tab doesn't touch ride along unchanged.
	const [localInfo, setLocalInfo] = createSignal<GetDeploymentInfoResponse | undefined>(undefined);

	createEffect(() => {
		if (deploymentQuery.data && !localInfo()) {
			setLocalInfo(deploymentQuery.data);
		}
	});

	const [envValid, setEnvValid] = createSignal(true);
	const [configMountsValid, setConfigMountsValid] = createSignal(true);
	const [volumesValid, setVolumesValid] = createSignal(true);

	// Whether the draft would change anything if saved. Update stays disabled
	// until it would.
	const isDirty = createMemo(() => {
		const info = localInfo();
		const saved = deploymentQuery.data;
		return !!info && !!saved && !isSameUpdate(info, saved);
	});

	const refetchDeploymentInfo = async () => {
		const wsId = workspaceId();
		if (wsId) {
			await queryClient.invalidateQueries({ queryKey: deploymentKeys.detail(wsId, props.deploymentId) });
		}
	};

	const {
		execute: updateDeployment,
		isLoading: isUpdating,
		isDone: isUpdated,
	} = createAsyncAction(async (info: GetDeploymentInfoResponse) => {
		const response = await httpRequest<UpdateDeploymentResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId()}/deployment/${info.id}`,
			{
				method: "PATCH",
				body: JSON.stringify(toUpdateRequest(info)),
			}
		);

		if (!response.ok) {
			console.error("Failed to update deployment:", response.data.error);
			toast("Failed to update deployment", "error");
			refetchDeploymentInfo();
			return false;
		}

		toast("Deployment updated successfully", "success");
		// Re-seed from what the server now holds, so anything it normalised
		// doesn't leave the form looking unsaved.
		await refetchDeploymentInfo();
		setLocalInfo(deploymentQuery.data);
		return true;
	});

	const onSubmitUpdate = async (e: EventT<SubmitEvent, HTMLFormElement>) => {
		e.preventDefault();
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("User not logged in", "error");
			return;
		}

		if (!envValid() || !configMountsValid()) {
			toast("Please fix the highlighted errors before saving", "error");
			return;
		}

		const info = localInfo();
		if (!info) {
			toast("Deployment info not available", "error");
			return;
		}

		await updateDeployment(info);
	};

	return (
		<form onSubmit={onSubmitUpdate} class="flex flex-col gap-6 justify-between w-full flex-1">
			<div class="flex flex-col gap-4 items-start w-full">
				<section class="flex flex-col gap-4 items-start w-full">
					<div class="flex flex-col gap-1 w-full">
						<h2 class="text-lg text-white font-semibold">Environment Variables</h2>
						<p class="text-sm text-grey">
							Passed to the container on startup. Anything sensitive can be stored as a workspace secret
							instead, so the value never lives on the deployment.
						</p>
					</div>

					<EnvList
						disabled={() => !deploymentPermissions().edit}
						value={() => deploymentQuery.data?.environmentVariables ?? {}}
						onChange={(next) =>
							setLocalInfo((prev) => (prev ? { ...prev, environmentVariables: next } : undefined))
						}
						onValidityChange={setEnvValid}
						onSecretCreated={() =>
							toast("Secret created. Update the deployment to start using it.", "success")
						}
					/>
					<Show when={showNoEditAccess()}>
						<NoEditAccess section="environment variables" />
					</Show>
				</section>

				<div class="border-t border-border-color w-full" />

				<section class="flex flex-col gap-4 items-start w-full">
					<div class="flex flex-col gap-1 w-full">
						<h2 class="text-lg text-white font-semibold">Config Files</h2>
						<p class="text-sm text-grey">Files mounted into the container at the given paths.</p>
					</div>

					<ConfigMount
						showLabel={false}
						disabled={() => !deploymentPermissions().edit}
						value={() => deploymentQuery.data?.configMounts ?? {}}
						onChange={(next) =>
							setLocalInfo((prev) => (prev ? { ...prev, configMounts: next } : undefined))
						}
						onValidityChange={setConfigMountsValid}
					/>
					<Show when={showNoEditAccess()}>
						<NoEditAccess section="config files" />
					</Show>
				</section>

				<div class="border-t border-border-color w-full" />

				<section class="flex flex-col gap-4 items-start w-full">
					<div class="flex flex-col gap-1 w-full">
						<h2 class="text-lg text-white font-semibold">Volumes</h2>
						<p class="text-sm text-grey">
							Directories whose contents survive restarts and redeploys. A deployment with volumes runs a
							single replica.
						</p>
					</div>

					<VolumeMount
						showLabel={false}
						disabled={() => !deploymentPermissions().edit}
						value={() => deploymentQuery.data?.volumes ?? {}}
						configMountPaths={() => Object.keys(localInfo()?.configMounts ?? {})}
						onChange={(next) => setLocalInfo((prev) => (prev ? { ...prev, volumes: next } : undefined))}
						onValidityChange={setVolumesValid}
					/>
					<Show when={showNoEditAccess()}>
						<NoEditAccess section="volumes" />
					</Show>
				</section>
			</div>

			<Show when={deploymentPermissions().edit}>
				{/* Sticky, so saving doesn't mean scrolling to the end of a long form. */}
				<div class="sticky bottom-0 z-10 w-full flex justify-end items-center gap-4 py-4 bg-secondary-dark border-t border-border-color">
					<Presence when={isDirty()}>
						<span class="text-sm text-grey">Unsaved changes</span>
					</Presence>
					<Button
						disabled={!isDirty() || isUpdating() || !envValid() || !configMountsValid() || !volumesValid()}
						loading={isUpdating()}
						done={isUpdated()}
						loadingContent={() => <span>Updating...</span>}
						type="submit"
						variant="contained"
					>
						Update
					</Button>
				</div>
			</Show>

			<UnsavedChangesGuard
				when={isDirty}
				message="You have unsaved changes to this deployment. If you leave now, they'll be lost."
			/>
		</form>
	);
};

export default DeploymentEnvironment;
