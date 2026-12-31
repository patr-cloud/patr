import { createFileRoute } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, For, Suspense } from "solid-js";
import {
	Button,
	ButtonVariant,
	ChipInput,
	Collapse,
	Input,
	InputType,
	InputWithLabel,
	LoadingState,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	useToast,
} from "~/components";
import { httpRequest } from "~/utils/http-request";
import { createAsyncAction, useAuthState } from "~/hooks";
import { useUserInfo } from "~/hooks/state-hooks";
import { useWorkspacesQuery } from "~/hooks/fetch";
import { CreateApiTokenRequest, CreateApiTokenResponse } from "~/bindings";
import { PermissionGrant, toWorkspacePermission } from "./-components/token-permissions/editor";
import { useNavigate } from "@tanstack/solid-router";
import ApiTokenModal from "./-components/api-token-modal";
import TokenGrantsItem from "./-components/token-grants-item";

const CreateApiTokens = () => {
	const [authState] = useAuthState();
	const userInfo = useUserInfo();
	const toast = useToast();
	const navigate = useNavigate();

	const [openCopyModal, setOpenCopyModal] = createSignal<boolean>(false);
	const [apiToken, setApiToken] = createSignal<string>("");

	const workspacesQuery = useWorkspacesQuery();

	const [name, setName] = createSignal<string>("");
	const [allowedIps, setAllowedIps] = createSignal<string[]>([]);
	const [fromDate, setFromDate] = createSignal<Date | null>(null);
	const [toDate, setToDate] = createSignal<Date | null>(null);

	const validateIp = (value: string): string | undefined => {
		// Match IPv4, IPv4/CIDR, IPv6, IPv6/CIDR
		const ipv4 = /^(\d{1,3}\.){3}\d{1,3}(\/\d{1,2})?$/;
		const ipv6 = /^([0-9a-fA-F]{0,4}:){2,7}[0-9a-fA-F]{0,4}(\/\d{1,3})?$/;
		if (!ipv4.test(value) && !ipv6.test(value)) {
			return "Invalid IP address or CIDR notation";
		}
		// Validate IPv4 octets
		if (ipv4.test(value)) {
			const [ip, cidr] = value.split("/");
			const octets = ip.split(".").map(Number);
			if (octets.some((o) => o < 0 || o > 255)) {
				return "Invalid IP address: octets must be 0-255";
			}
			if (cidr !== undefined && (Number(cidr) < 0 || Number(cidr) > 32)) {
				return "Invalid CIDR: must be 0-32 for IPv4";
			}
		} else {
			const cidr = value.split("/")[1];
			if (cidr !== undefined && (Number(cidr) < 0 || Number(cidr) > 128)) {
				return "Invalid CIDR: must be 0-128 for IPv6";
			}
		}
		return undefined;
	};

	const [enabledWorkspaces, setEnabledWorkspaces] = createSignal<Set<string>>(new Set());
	const [superAdminWorkspaces, setSuperAdminWorkspaces] = createSignal<Set<string>>(new Set());
	const [workspaceGrants, setWorkspaceGrants] = createSignal<{ [workspaceId: string]: PermissionGrant[] }>({});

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

	const hasEnabledWorkspaces = () => enabledWorkspaces().size > 0;

	const { execute: createToken, isLoading: isCreating } = createAsyncAction(async () => {
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("User is not logged in", "error");
			return;
		}

		if (!hasEnabledWorkspaces()) {
			toast("Please enable at least one workspace and configure permissions", "error");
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

		const permissions = Object.fromEntries(
			[...enabledWorkspaces()].map((wsId) => [
				wsId,
				toWorkspacePermission(superAdminWorkspaces().has(wsId), workspaceGrants()[wsId] ?? []),
			])
		);

		const requestBody: Omit<CreateApiTokenRequest, "created"> = {
			name: name(),
			tokenNbf: fromDate() || undefined,
			tokenExp: toDate() || undefined,
			allowedIps: allowedIps().length > 0 ? allowedIps() : undefined,
			permissions,
		};

		const response = await httpRequest<CreateApiTokenResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/user/api-token`,
			{
				method: "POST",
				body: JSON.stringify(requestBody),
			}
		);

		if (!response.ok) {
			console.error("Failed to create API token:", response.data.error);
			toast("Failed to create API token", "error");
			return;
		}

		if (response?.data?.token) {
			setOpenCopyModal(true);
			setApiToken(response.data.token);
		}
	});

	const onSubmit = (e: Event) => {
		e.preventDefault();
		if (!isCreating()) createToken();
	};

	return (
		<>
			<Title>New API Token | Patr</Title>
			<PageContainer>
				<PageContainerHead
					breadcrumbs={[
						{
							label: "Profile",
							url: "/profile",
						},
						{
							label: "API Token",
							url: "/profile/api-tokens",
						},
						{
							label: "New",
						},
					]}
					subText="Create API Token"
				/>
				<PageContainerBody class="flex flex-col justify-between gap-8">
					<form onSubmit={onSubmit} class="flex w-full flex-col justify-between gap-8 h-full flex-1">
						<div class="flex flex-col gap-6 items-start w-full">
							<InputWithLabel for="token-name" label="Token Name">
								<Input
									value={name()}
									onInput={(e) => {
										setName(e.currentTarget.value);
									}}
									name="token-name"
									placeholder="Enter Token Name"
									type={InputType.Text}
								/>
							</InputWithLabel>

							<InputWithLabel label="Allowed IP(s)" comments="Leave empty to allow all IPs.">
								<ChipInput
									values={allowedIps}
									onChange={setAllowedIps}
									validate={validateIp}
									placeholder="Type an IP address and press Enter, Space, or Comma"
								/>
							</InputWithLabel>

							<InputWithLabel
								label="Token Validity"
								comments="By default, the token will be valid forever from the date created."
							>
								<div class="flex flex-col md:flex-row md:items-center gap-2 md:gap-4 w-full">
									<InputWithLabel for="token-validity-from" label="Valid From" class="md:flex-1">
										<Input
											value={fromDate() ? (fromDate()?.toISOString().split("T")[0] ?? "") : ""}
											onInput={(e) => {
												setFromDate(e.currentTarget.valueAsDate);
											}}
											name="token-nbf"
											placeholder="Enter Token Validity in days"
											type={InputType.Date}
										/>
									</InputWithLabel>

									<InputWithLabel for="token-validity-to" label="to" class="md:flex-1">
										<Input
											onInput={(e) => {
												setToDate(e.currentTarget.valueAsDate);
											}}
											value={toDate() ? toDate()!.toISOString().split("T")[0] : ""}
											name="token-exp"
											placeholder="Enter Token Validity in days"
											type={InputType.Date}
										/>
									</InputWithLabel>
								</div>
							</InputWithLabel>

							<Suspense fallback={<LoadingState label="Loading workspaces..." size="inline" />}>
								<div class="w-full">
									<InputWithLabel label="Workspace Permissions">
										<div class="flex flex-col gap-4 w-full">
											<p class="text-grey text-sm">
												<span class="text-white">
													This token can never do more than you can.
												</span>{" "}
												Whatever you select here is checked against your own permissions each
												time the token is used — if you lose access to something, so does the
												token.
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
									</InputWithLabel>

									<Collapse
										when={
											!hasEnabledWorkspaces() &&
											(workspacesQuery.data?.workspaces?.length ?? 0) > 0
										}
									>
										<p class="pt-6 text-sm text-gray-400 md:ml-[16.66%] md:pl-4">
											Enable at least one workspace to create an API token.
										</p>
									</Collapse>
								</div>
							</Suspense>
						</div>

						<div class="flex justify-end">
							<Button
								type="submit"
								variant={ButtonVariant.Contained}
								loading={isCreating()}
								loadingContent={() => <span>Creating...</span>}
								disabled={!hasEnabledWorkspaces()}
							>
								Create Token
							</Button>
						</div>
					</form>
					<ApiTokenModal
						isOpen={openCopyModal}
						setIsOpen={setOpenCopyModal}
						token={apiToken}
						onClose={() => {
							setApiToken("");
							navigate({ to: "/profile/api-tokens" });
						}}
					/>
				</PageContainerBody>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/profile/api-tokens/new")({
	component: CreateApiTokens,
});
