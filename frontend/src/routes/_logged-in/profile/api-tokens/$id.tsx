import { createFileRoute } from "@tanstack/solid-router";
import { useCachedRow } from "~/hooks/cached-row";
import { useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createEffect, createSignal, For, Show, Suspense } from "solid-js";
import { GetApiTokenInfoResponse, UpdateApiTokenRequest, UserApiToken, WithId } from "~/bindings";
import {
	canonicalPermissions,
	PermissionGrant,
	toPermissionGrants,
	toWorkspacePermission,
} from "./-components/token-permissions/editor";
import {
	Button,
	ButtonVariant,
	DeleteModal,
	Input,
	InputType,
	InputWithLabel,
	LoadingState,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	Presence,
	useToast,
	fadeNextPage,
	ErrorState,
} from "~/components";
import { useQueryClient } from "@tanstack/solid-query";
import { createAsyncAction, useAuthState } from "~/hooks";
import { useUserInfo } from "~/hooks/state-hooks";
import { useApiTokenInfoQuery, useWorkspacesQuery } from "~/hooks/fetch";
import { apiTokenKeys } from "~/hooks/query-keys";
import { httpRequest } from "~/utils/http-request";
import RegenerateModal from "./-components/regenerate-modal";
import { RegenerateApiTokenResponse } from "~/bindings/RegenerateApiTokenResponse";
import ApiTokenModal from "./-components/api-token-modal";
import TokenGrantsItem from "./-components/token-grants-item";
import { requireUuidParam } from "~/utils/validation";

const ApiTokenInfo = () => {
	const [authState] = useAuthState();
	const userInfo = useUserInfo();
	const toast = useToast();
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const params = Route.useParams();
	const [isDeleteModalOpen, setIsDeleteModalOpen] = createSignal(false);
	const [isRegenerateModalOpen, setIsRegenerateModalOpen] = createSignal(false);
	const [isApiTokenModalOpen, setIsApiTokenModalOpen] = createSignal(false);
	const [newApiToken, setNewApiToken] = createSignal<string>("");

	const apiTokenInfoQuery = useApiTokenInfoQuery(() => params().id);
	const workspacesQuery = useWorkspacesQuery();

	// Not read while it's pending, which would suspend the whole page.
	const apiTokenInfo = () => (apiTokenInfoQuery.isPending ? undefined : apiTokenInfoQuery.data);
	const cachedRow = useCachedRow<WithId<UserApiToken>>(
		() => [...apiTokenKeys.all(), "list"],
		"tokens",
		() => params().id
	);

	// Token-name draft. Seeded once from the query when data arrives; user
	// edits drive the input. Saving sends the full token object (see saveToken).
	const [tokenName, setTokenName] = createSignal<string | undefined>();

	createEffect(() => {
		const persisted = apiTokenInfo()?.name;
		if (persisted !== undefined && tokenName() === undefined) {
			setTokenName(persisted);
		}
	});

	// Ceiling editing state: which workspaces the token reaches, and per
	// workspace either super-admin or a set of role grants.
	const [enabledWorkspaces, setEnabledWorkspaces] = createSignal<Set<string>>(new Set());
	const [superAdminWorkspaces, setSuperAdminWorkspaces] = createSignal<Set<string>>(new Set());
	const [workspaceGrants, setWorkspaceGrants] = createSignal<{ [workspaceId: string]: PermissionGrant[] }>({});
	const [initialized, setInitialized] = createSignal(false);

	// Initialize from fetched token info. Any successful query counts as
	// initialised — even with an empty ceiling the section should render so
	// the user can tick a workspace and author grants from scratch.
	createEffect(() => {
		const info = apiTokenInfo();
		if (!info || initialized()) return;

		const enabled = new Set<string>();
		const superAdmin = new Set<string>();
		const grants: { [key: string]: PermissionGrant[] } = {};

		for (const [wsId, permission] of Object.entries(info.permissions ?? {})) {
			enabled.add(wsId);
			if (permission.type === "superAdmin") {
				superAdmin.add(wsId);
			} else {
				grants[wsId] = toPermissionGrants(permission);
			}
		}

		setEnabledWorkspaces(enabled);
		setSuperAdminWorkspaces(superAdmin);
		setWorkspaceGrants(grants);
		setInitialized(true);
	});

	const handleWorkspaceToggle = (workspaceId: string, enabled: boolean) => {
		const newEnabled = new Set(enabledWorkspaces());
		if (enabled) {
			newEnabled.add(workspaceId);
		} else {
			newEnabled.delete(workspaceId);
		}
		// Before the rest is cleared, so the permissions close as they were.
		setEnabledWorkspaces(newEnabled);
		if (enabled) return;

		const newSuperAdmin = new Set(superAdminWorkspaces());
		newSuperAdmin.delete(workspaceId);
		setSuperAdminWorkspaces(newSuperAdmin);
		const newGrants = { ...workspaceGrants() };
		delete newGrants[workspaceId];
		setWorkspaceGrants(newGrants);
	};

	const handleSuperAdminChange = (workspaceId: string, superAdmin: boolean) => {
		const next = new Set(superAdminWorkspaces());
		if (superAdmin) next.add(workspaceId);
		else next.delete(workspaceId);
		setSuperAdminWorkspaces(next);
	};

	const handleGrantsChange = (workspaceId: string, grants: PermissionGrant[]) => {
		setWorkspaceGrants((prev) => ({ ...prev, [workspaceId]: grants }));
	};

	const { execute: deleteToken, isLoading: isDeleting } = createAsyncAction(async () => {
		const auth = authState();

		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to delete an API Token", "error");
			return;
		}

		const response = await httpRequest<void>(`${import.meta.env.VITE_BASE_URL}/api/user/api-token/${params().id}`, {
			method: "DELETE",
		});

		if (!response.ok) {
			console.error("Failed to delete API Token:", response.data.error);
			toast("Failed to delete API Token", "error");
			return;
		}

		toast("API Token deleted successfully", "success");
		fadeNextPage();
		navigate({ to: "/profile/api-tokens" });
	});

	const { execute: regenerateToken, isLoading: isRegenerating } = createAsyncAction(async () => {
		const auth = authState();

		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to regenerate an API Token", "error");
			return;
		}

		const response = await httpRequest<RegenerateApiTokenResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/user/api-token/${params().id}/regenerate`,
			{
				method: "POST",
			}
		);

		if (!response.ok) {
			console.error("Failed to regenerate API Token:", response.data.error);
			toast("Failed to regenerate API Token", "error");
			return;
		}

		toast("API Token regenerated successfully", "success");
		setNewApiToken(response.data.token);
		setIsRegenerateModalOpen(false);
		setIsApiTokenModalOpen(true);
	});

	/** The ceiling as currently edited, in wire shape. */
	const draftPermissions = () =>
		Object.fromEntries(
			[...enabledWorkspaces()].map((wsId) => [
				wsId,
				toWorkspacePermission(superAdminWorkspaces().has(wsId), workspaceGrants()[wsId] ?? []),
			])
		);

	/** Whether the name or the ceiling differ from what was last saved. */
	const isDirty = () => {
		const info = apiTokenInfo();
		if (!info || !initialized()) return false;
		return (
			(tokenName() ?? info.name).trim() !== info.name ||
			canonicalPermissions(draftPermissions()) !== canonicalPermissions(info.permissions ?? {})
		);
	};

	// Single save for the whole token: the full object (name + permissions +
	// carried nbf/exp/allowedIps) is sent on every update.
	const {
		execute: saveToken,
		isLoading: isSaving,
		isDone: isSaved,
	} = createAsyncAction(async () => {
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to update an API Token", "error");
			return;
		}

		const info = apiTokenInfo();
		const name = (tokenName() ?? info?.name ?? "").trim();
		if (!name) {
			toast("Token name is required", "error");
			return;
		}

		if (enabledWorkspaces().size === 0) {
			toast("At least one workspace permission is required", "error");
			return;
		}

		// Every enabled workspace must contribute something to the ceiling —
		// super-admin, or at least one role grant.
		const missingGrants = [...enabledWorkspaces()].some(
			(wsId) => !superAdminWorkspaces().has(wsId) && (workspaceGrants()[wsId] ?? []).length === 0
		);
		if (missingGrants) {
			toast("Every enabled workspace needs super admin or at least one role", "error");
			return;
		}

		const permissions = draftPermissions();

		const body: UpdateApiTokenRequest = {
			name,
			permissions,
			tokenNbf: info?.tokenNbf,
			tokenExp: info?.tokenExp,
			allowedIps: info?.allowedIps,
			created: info?.created ?? new Date(),
		};

		const response = await httpRequest<null>(`${import.meta.env.VITE_BASE_URL}/api/user/api-token/${params().id}`, {
			method: "PATCH",
			body: JSON.stringify(body),
		});

		if (!response.ok) {
			console.error("Failed to update API Token:", response.data.error);
			toast(response.data?.error || "Failed to update API Token", "error");
			return;
		}

		queryClient.setQueryData<GetApiTokenInfoResponse>(apiTokenKeys.detail(params().id), (prev) =>
			prev ? { ...prev, name, permissions: body.permissions } : prev
		);
		toast("API Token updated successfully", "success");
		return true;
	});

	return (
		<>
			<Title>API Token Details | Patr</Title>
			<PageContainer>
				<Show
					when={apiTokenInfo() || !apiTokenInfoQuery.isError}
					fallback={
						<ErrorState
							message={`Error loading API token: ${apiTokenInfoQuery.error?.message}`}
							onRetry={() => apiTokenInfoQuery.refetch()}
						/>
					}
				>
					<PageContainerHead
						breadcrumbs={[
							{
								label: "API Tokens",
								url: "/profile/api-tokens",
							},
							{
								label: apiTokenInfo()?.name ?? cachedRow()?.name,
								morphId: params().id,
							},
						]}
						subText="Manage API Token here"
						actions={() => (
							<Show when={apiTokenInfo()}>
								<div class="flex gap-2 px-2">
									<RegenerateModal
										title="Regenerate API Token"
										isLoading={isRegenerating()}
										onClickRegenerate={(e) => {
											e.preventDefault();
											regenerateToken();
										}}
										resourceName={apiTokenInfo()?.name || ""}
										isOpen={isRegenerateModalOpen}
										setIsOpen={setIsRegenerateModalOpen}
									/>
									<DeleteModal
										title="Delete API Token"
										isLoading={isDeleting()}
										onClickDelete={(e) => {
											e.preventDefault();
											deleteToken();
										}}
										resourceName={apiTokenInfo()?.name || ""}
										isOpen={isDeleteModalOpen}
										setIsOpen={setIsDeleteModalOpen}
									/>
								</div>
							</Show>
						)}
					/>
					<PageContainerBody class="flex flex-col gap-8">
						<Show when={apiTokenInfo()} fallback={<LoadingState label="Loading API Token Info..." />}>
							<div class="flex flex-col gap-4 items-start w-full">
								<InputWithLabel for="token-id" label="ID">
									<Input
										value={apiTokenInfo()?.id || ""}
										disabled={true}
										id="token-id"
										name="token-id"
										placeholder="Token ID"
										type={InputType.Text}
									/>
								</InputWithLabel>

								<form
									onSubmit={(e) => {
										e.preventDefault();
										if (isDirty() && !isSaving()) saveToken();
									}}
									class="w-full"
								>
									<InputWithLabel for="token-name" label="Name">
										<Input
											value={tokenName() ?? ""}
											class="w-full"
											id="token-name"
											name="token-name"
											placeholder="Token Name"
											type={InputType.Text}
											onInput={(e) => setTokenName(e.currentTarget.value)}
										/>
									</InputWithLabel>
								</form>
							</div>

							{/* Workspace Permissions Section */}
							<Suspense fallback={<LoadingState label="Loading workspaces..." size="inline" />}>
								<Show when={initialized()}>
									<div class="flex flex-col gap-4 items-start w-full">
										<h3 class="text-lg text-white">Workspace Permissions</h3>

										<p class="text-grey text-sm">
											<span class="text-white">This token can never do more than you can.</span>{" "}
											Whatever you select here is checked against your own permissions each time
											the token is used — if you lose access to something, so does the token.
										</p>

										<For
											each={workspacesQuery.data?.workspaces || []}
											fallback={<div class="text-gray-400">No workspaces available</div>}
										>
											{(ws) => (
												<TokenGrantsItem
													workspace={ws}
													isSuperAdmin={userInfo()?.id === ws.superAdminId}
													enabled={enabledWorkspaces().has(ws.id)}
													superAdmin={superAdminWorkspaces().has(ws.id)}
													grants={workspaceGrants()[ws.id] ?? []}
													onToggle={handleWorkspaceToggle}
													onSuperAdminChange={handleSuperAdminChange}
													onGrantsChange={handleGrantsChange}
												/>
											)}
										</For>
									</div>
								</Show>
							</Suspense>

							<div class="flex items-center justify-end gap-3">
								<Presence when={isDirty()}>
									<span class="text-grey text-sm">Unsaved changes</span>
								</Presence>
								<Button
									variant={ButtonVariant.Contained}
									onClick={saveToken}
									loading={isSaving()}
									done={isSaved()}
									disabled={
										!isDirty() ||
										enabledWorkspaces().size === 0 ||
										(tokenName() ?? "").trim() === ""
									}
								>
									Save Changes
								</Button>
							</div>
						</Show>
					</PageContainerBody>
				</Show>

				<ApiTokenModal
					isOpen={isApiTokenModalOpen}
					setIsOpen={setIsApiTokenModalOpen}
					token={newApiToken}
					onClose={() => {
						setNewApiToken("");
						navigate({ to: "/profile/api-tokens" });
					}}
				/>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/profile/api-tokens/$id")({
	beforeLoad: ({ params }) => requireUuidParam(params.id),
	component: ApiTokenInfo,
});
