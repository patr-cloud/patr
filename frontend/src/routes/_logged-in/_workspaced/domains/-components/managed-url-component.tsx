import { createSignal, Show, untrack } from "solid-js";
import {
	GetDomainInfoInWorkspaceResponse,
	ManagedUrl,
	UpdateManagedURLRequest,
	UpdateManagedURLResponse,
	WithId,
} from "~/bindings";
import {
	Button,
	ButtonVariant,
	IconButton,
	Input,
	InputDropdown,
	Link,
	LoadingSpinner,
	useToast,
	InfoPopup,
} from "~/components";
import { createAuthenticatedAction, createFormAction, useGetPermissions } from "~/hooks";
import { useApiEnvironmentQuery } from "~/hooks/fetch";
import { Color } from "~/utils/color";
import { DEPLOYMENT_DOMAIN, IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { managedUrlName } from "~/utils/func";
import { EventT } from "~/utils/types";
import DeploymentOption from "./deployment-option";
import { domainTypeToTitle } from "./utils";
import { FiAlertCircle, FiEdit2, FiTrash, FiX } from "solid-icons/fi";

type urlTypeT = "proxyUrl" | "redirect" | "proxyDeployment";

interface ManageUrlRowProps {
	managedUrl: WithId<ManagedUrl>;
	domainInfo: GetDomainInfoInWorkspaceResponse;
	onUpdate: () => void | Promise<void>;
	/** Name of a deployment by id; "…" while loading, undefined if it's gone. */
	deploymentName: (deploymentId: string) => string | undefined;
}

const ManageUrlRow = (props: ManageUrlRowProps) => {
	// Both are undefined until first used, so that a row only fades in when it
	// comes back from one of them, not when the list loads.
	const [openEdit, setOpenEdit] = createSignal<boolean>();
	const [shouldDelete, setShouldDelete] = createSignal<boolean>();

	const toast = useToast();
	const apiEnvironment = useApiEnvironmentQuery();
	const permissions = useGetPermissions("managedURL", () => props.managedUrl.id);

	// Cloud points CNAMEs at `ingress.{deployment-domain}`; on self-hosted
	// the operator's `baseDomain` from /api/info IS the ingress host. Cloud
	// value is build-time constant, self-hosted value may still be loading.
	const ingressHost = () =>
		IS_CLOUD
			? DEPLOYMENT_DOMAIN
				? `ingress.${DEPLOYMENT_DOMAIN}`
				: "your ingress hostname"
			: apiEnvironment.data?.deploymentType === "selfHosted"
				? apiEnvironment.data.baseDomain
				: "Loading...";

	const { execute: deleteUrl, isLoading: isDeleting } = createAuthenticatedAction(async ({ workspaceId }) => {
		const response = await httpRequest<void>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId}/managed-url/${props.managedUrl.id}`,
			{
				method: "DELETE",
			}
		);

		if (!response.ok) {
			console.error("Failed to delete managed URL:", response.data.error);
			toast("Failed to delete managed URL", "error");
			return;
		}

		toast("Managed URL deleted successfully", "success");
		await props.onUpdate?.();
	});

	const onDelete = async (e: EventT<MouseEvent, HTMLButtonElement>) => {
		e.stopPropagation();
		await deleteUrl().catch(() => {});
	};

	return (
		<>
			{openEdit() ? (
				<tr class="flex items-center justify-center border border-border-color  min-h-10 w-full h animate-fade-in">
					<td class="w-full" colspan={4}>
						<ManagedUrlComponent
							domainInfo={props.domainInfo}
							managedUrl={props.managedUrl}
							close={() => setOpenEdit(false)}
							onUpdate={() => props.onUpdate()}
						/>
					</td>
				</tr>
			) : (
				<tr
					inert={isDeleting()}
					class={`table-row cursor-auto ${openEdit() === false ? "animate-fade-in" : ""} ${
						isDeleting() ? "opacity-50" : ""
					}`}
				>
					<td class="flex-4 flex items-center justify-center">
						<a
							href={`https://${managedUrlName(props.managedUrl.subDomain, props.domainInfo.name)}${props.managedUrl.path}`}
							target="_blank"
							rel="noopener noreferrer"
						>
							{managedUrlName(props.managedUrl.subDomain, props.domainInfo.name, props.managedUrl.path)}
						</a>
					</td>
					<td class="flex-4 flex items-center justify-center gap-1 min-w-0">
						{domainTypeToTitle(props.managedUrl.type)}
						<Show when={props.managedUrl.type === "proxyDeployment" && props.managedUrl}>
							{(url) => (
								<>
									&nbsp;·&nbsp;
									<Show
										when={props.deploymentName(url().deploymentId)}
										fallback={<span class="text-grey">Unknown deployment</span>}
									>
										{(name) => (
											<Link
												href={`/deployments/${url().deploymentId}`}
												class="inline hover:underline"
											>
												{name()}:{url().port}
											</Link>
										)}
									</Show>
								</>
							)}
						</Show>
					</td>

					<td class="flex-2 flex items-center justify-center">
						<div class="flex gap-2 items-center">
							{props.managedUrl.isActive ? (
								<span class="text-green-400 text-sm">Yes</span>
							) : (
								<>
									<span class="text-yellow-400 text-sm">No</span>
									<InfoPopup
										triggerIcon={() => <FiAlertCircle class="text-warning" size={18} />}
										title="Configuration Required"
										content={() => (
											<div>
												<p class="text-gray-300 text-sm mb-2">
													To configure this Managed URL, please update your DNS settings to
													point to our servers. If you have already updated your DNS settings,
													please allow some time for the changes to propagate.
												</p>

												<div class="bg-black/30 p-2 rounded text-xs text-gray-400 mb-2">
													<p>Type: CNAME</p>
													<p>
														Name:&nbsp;
														{managedUrlName(
															props.managedUrl.subDomain,
															props.domainInfo.name
														)}
													</p>
													<p>Value: {ingressHost()}</p>
												</div>
											</div>
										)}
									/>
								</>
							)}
						</div>
					</td>

					<td class="flex-2 flex items-center justify-center">
						{shouldDelete() ? (
							<div class="flex gap-2 items-center animate-fade-in">
								{isDeleting() ? (
									<>
										<LoadingSpinner size={20} />
									</>
								) : (
									<>
										<button
											onClick={onDelete}
											class="interactive text-red-500 cursor-pointer hover:opacity-75"
										>
											Delete
										</button>
										<button
											class="interactive cursor-pointer hover:opacity-75"
											onClick={() => setShouldDelete(false)}
										>
											Cancel
										</button>
									</>
								)}
							</div>
						) : (
							<div class={`flex gap-2 items-center ${shouldDelete() === false ? "animate-fade-in" : ""}`}>
								<Show when={permissions().edit}>
									<IconButton label="Edit managed URL" onClick={() => setOpenEdit(true)}>
										<FiEdit2 size={18} />
									</IconButton>
								</Show>
								<Show when={permissions().delete}>
									<IconButton
										label="Delete managed URL"
										color={Color.Error}
										onClick={() => setShouldDelete(true)}
									>
										<FiTrash size={18} />
									</IconButton>
								</Show>
							</div>
						)}
					</td>
				</tr>
			)}
		</>
	);
};

interface ManagedUrlComponentProps {
	domainInfo: GetDomainInfoInWorkspaceResponse;
	managedUrl: WithId<ManagedUrl>;
	close: () => void;
	onUpdate: () => void | Promise<void>;
}

const ManagedUrlComponent = (props: ManagedUrlComponentProps) => {
	const toast = useToast();

	const [path, setPath] = createSignal(untrack(() => props.managedUrl.path));
	const [urlType, setUrlType] = createSignal<urlTypeT>(untrack(() => props.managedUrl.type as urlTypeT));
	const [target, setTarget] = createSignal<string | null>(
		untrack(() => (props.managedUrl.type === "proxyDeployment" ? props.managedUrl.deploymentId : null))
	);
	const [deploymentPort, setDeploymentPort] = createSignal<number | null>(
		untrack(() => (props.managedUrl.type === "proxyDeployment" ? props.managedUrl.port : null))
	);

	const { onSubmit, isLoading } = createFormAction(
		async ({ workspaceId }) => {
			const requestBody: UpdateManagedURLRequest = {
				path: path(),
				type: "proxyDeployment",
				deploymentId: target()!,
				port: deploymentPort() || 80,
			};

			const response = await httpRequest<UpdateManagedURLResponse>(
				`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId}/managed-url/${props.managedUrl.id}`,
				{
					method: "POST",
					body: JSON.stringify(requestBody),
				}
			);

			if (!response.ok) {
				console.error("Failed to update managed URL:", response.data.error);
				toast("Failed to update managed URL", "error");
				return;
			}

			toast("Managed URL updated successfully", "success");
			await props.onUpdate?.();
			props.close();
		},
		() => {
			const urlTypeVal = urlType();
			const targetVal = target();
			if (!urlTypeVal || !targetVal) {
				toast("Please fill in all required fields", "error");
				return false;
			}
			return true;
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
		<form class="w-full p-lg bg-secondary-light rounded-xs" onSubmit={onSubmit}>
			<div class="mb-3 w-full flex items-center justify-between">
				<h1 class="text-lg">Update Managed URL</h1>

				<IconButton label="Close" color={Color.Primary} onClick={() => props.close()}>
					<FiX size={18} />
				</IconButton>
			</div>
			<div class="flex flex-col items-start justify-center gap-2 w-full">
				<div class="flex items-center justify-center gap-3 w-full">
					<Input
						disabled={true}
						value={props.managedUrl.subDomain}
						styleVariant="medium"
						class="flex-2"
						placeholder="Sub-domain"
					/>
					<span class="h-full">.</span>
					<Input disabled={true} value={props.domainInfo?.name} class="flex-2" placeholder="Domain" />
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
						class="flex-2 m-0"
						styleVariant="medium"
						placeholder="Type"
						onSelect={(value) => setUrlType(value as urlTypeT)}
						value={urlType() || undefined}
						options={[
							{
								label: "Deployments",
								value: "proxyDeployment",
							},
						]}
					/>
					<div class="flex-10">{urlInput()}</div>
				</div>

				<div class="w-full flex justify-end mt-4">
					<Button
						loading={isLoading}
						loadingContent={() => <span>Updating...</span>}
						variant={ButtonVariant.Contained}
					>
						Update
					</Button>
				</div>
			</div>
		</form>
	);
};

export { ManagedUrlComponent };
export default ManageUrlRow;
