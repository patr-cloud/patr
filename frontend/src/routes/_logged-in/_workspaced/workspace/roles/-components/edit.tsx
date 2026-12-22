import {
	Alert,
	Button,
	ButtonVariant,
	FieldError,
	Input,
	LoadingState,
	UnsavedChangesGuard,
	useToast,
} from "~/components";
import { Color } from "~/utils/color";
import PermissionPicker from "./permission-picker";
import { createMemo, createSignal, Show, Suspense } from "solid-js";
import { useParams } from "@tanstack/solid-router";
import { httpRequest } from "~/utils/http-request";
import { UpdateRoleRequest } from "~/bindings/UpdateRoleRequest";
import { createDraft, createLoggedInAction, useIsAllowed } from "~/hooks";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useRoleInfoQuery } from "~/hooks/fetch";
import { roleKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";
import { validateNameField, validateRoleDescription } from "~/utils/validation";

/** What the form edits. */
interface RoleForm {
	name: string;
	description: string;
	permissions: Set<string>;
}

// Order-independent, so array order from the server never reads as a change.
const canonicalForm = (form: RoleForm) =>
	JSON.stringify([form.name.trim(), form.description.trim(), [...form.permissions].sort()]);

const EditPermissions = () => {
	const [roleNameError, setRoleNameError] = createSignal<string | undefined>(undefined);
	const [roleDescriptionError, setRoleDescriptionError] = createSignal<string | undefined>(undefined);
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const queryClient = useQueryClient();
	const params = useParams({ from: "/_logged-in/_workspaced/workspace/roles/$roleId" });

	const roleInfoQuery = useRoleInfoQuery(() => params().roleId);
	const isImmutable = () => roleInfoQuery.data?.isImmutable ?? false;
	const canModifyRoles = useIsAllowed("modifyRoles", "edit");
	const isReadOnly = () => isImmutable() || !canModifyRoles();

	const form = createDraft<RoleForm>({
		saved: () => {
			const role = roleInfoQuery.data;
			// Placeholder data is the previous role's.
			if (!role || roleInfoQuery.isPlaceholderData) return undefined;
			return {
				name: role.name,
				description: role.description ?? "",
				permissions: new Set(role.permissions),
			};
		},
		key: () => `${workspaceId() ?? ""}:${params().roleId}`,
		initial: { name: "", description: "", permissions: new Set() },
		isSame: (a, b) => canonicalForm(a) === canonicalForm(b),
	});
	// A memo, so typing a name doesn't touch the permission picker.
	const permissions = createMemo(() => form.draft().permissions);
	const setPermissions = (next: Set<string>) => form.setDraft((draft) => ({ ...draft, permissions: next }));

	const {
		execute: handleUpdateRole,
		isLoading: isUpdating,
		isDone: isUpdated,
	} = createLoggedInAction(async () => {
		const nameError = validateNameField(form.draft().name);
		const descError = validateRoleDescription(form.draft().description);
		setRoleNameError(nameError);
		setRoleDescriptionError(descError);
		if (nameError || descError) return;

		if (permissions().size === 0) {
			toast("Add at least one permission before saving", "error");
			return;
		}

		const requestBody: Omit<UpdateRoleRequest, "isImmutable"> = {
			name: form.draft().name.trim(),
			description: form.draft().description.trim(),
			permissions: [...permissions()],
		};

		const response = await httpRequest(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${workspaceId()}/rbac/role/${params().roleId}`,
			{
				method: "PATCH",
				body: JSON.stringify(requestBody),
			}
		);

		if (!response.ok) {
			console.error("Failed to update role:", response.data.error);
			toast(response.data.error || "Failed to update role", "error");
			return;
		}

		toast("Role updated successfully", "success");
		form.markSaved();
		const wsId = workspaceId();
		if (wsId) {
			queryClient.invalidateQueries({ queryKey: roleKeys.detail(wsId, params().roleId) });
		}
		return true;
	});

	return (
		<Suspense fallback={<LoadingState label="Loading role information..." />}>
			<div class="flex flex-col gap-4">
				<div class="flex justify-between items-center">
					<h3 class="text-lg text-white">{isReadOnly() ? "View Role" : "Edit Role"}</h3>

					<Show when={!isReadOnly()}>
						<div class="flex justify-end gap-4">
							<Button
								variant={ButtonVariant.Contained}
								onClick={() => handleUpdateRole().catch(() => {})}
								disabled={permissions().size === 0}
								loading={isUpdating()}
								done={isUpdated()}
								loadingContent={() => <span>Saving Changes...</span>}
							>
								Save Changes
							</Button>
						</div>
					</Show>
				</div>

				<Show when={isImmutable()}>
					<Alert message="This is a built-in role and cannot be edited or deleted." type="warning" />
				</Show>

				<div class="flex flex-col gap-2">
					<label class="text-white text-sm">Role Name</label>
					<div>
						<Input
							id="role-name"
							type="text"
							placeholder="Enter Name"
							value={form.draft().name}
							disabled={isReadOnly()}
							onInput={(e) => {
								const name = e.currentTarget.value;
								form.setDraft((draft) => ({ ...draft, name }));
								setRoleNameError(undefined);
							}}
						/>
						<FieldError message={roleNameError()} for="role-name" />
					</div>
				</div>

				<div class="flex flex-col gap-2">
					<label class="text-white text-sm">Description</label>
					<div>
						<Input
							id="role-description"
							type="text"
							placeholder="Enter Description (optional)"
							value={form.draft().description}
							disabled={isReadOnly()}
							onInput={(e) => {
								const description = e.currentTarget.value;
								form.setDraft((draft) => ({ ...draft, description }));
								setRoleDescriptionError(undefined);
							}}
						/>
						<FieldError message={roleDescriptionError()} for="role-description" />
					</div>
				</div>

				<div class="flex flex-col gap-2">
					<div class="flex justify-between items-center">
						<label class="text-white text-sm">
							{isReadOnly() ? "Permissions in role" : "Edit Permissions in role"}
						</label>
						<Show when={!isReadOnly()}>
							<Button
								variant={ButtonVariant.Plain}
								color={Color.Error}
								onClick={() => setPermissions(new Set())}
							>
								Clear All
							</Button>
						</Show>
					</div>
					<PermissionPicker
						workspaceId={workspaceId()!}
						selected={permissions()}
						onChange={setPermissions}
						disabled={isReadOnly()}
						// Ticks on load and on the refetch after a save, which is when the
						// picker re-ranks its columns. Local edits leave it untouched, so
						// the cards don't move while you work.
						sortToken={roleInfoQuery.dataUpdatedAt}
					/>
				</div>

				<UnsavedChangesGuard
					when={form.isDirty}
					message="You have unsaved changes to this role. If you leave now, they'll be lost."
				/>
			</div>
		</Suspense>
	);
};

export default EditPermissions;
