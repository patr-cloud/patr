import { createSignal } from "solid-js";
import { useQueryClient } from "@tanstack/solid-query";
import { AcceptWorkspaceInviteRequest, AcceptWorkspaceInviteResponse, ErrorType } from "~/bindings";
import { useToast } from "~/components/toast";
import { httpRequest } from "~/utils/http-request";
import { useWorkspacesQuery } from "~/hooks/fetch";
import { userInviteKeys } from "~/hooks/query-keys";
import { useLastWorkspaceId } from "~/hooks/state-hooks";

/**
 * Shared accept-invite flow used by both the no-workspace screen and the page an
 * invite link opens. Joins the workspace and selects it.
 */
export function useAcceptInvite() {
	const [, setWorkspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const queryClient = useQueryClient();
	const workspacesQuery = useWorkspacesQuery();

	/** The invite being accepted right now. */
	const [joiningId, setJoiningId] = createSignal<string>();

	/** Returns the error if the user didn't get into the workspace. */
	const acceptInvite = async (invite: { id: string; workspaceName: string }): Promise<ErrorType | undefined> => {
		setJoiningId(invite.id);

		const body: AcceptWorkspaceInviteRequest = { inviteId: invite.id };
		const response = await httpRequest<AcceptWorkspaceInviteResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/user/workspace-invite/accept`,
			{ method: "POST", body: JSON.stringify(body) }
		);

		const isMember = response.ok || response.data.error === "userAlreadyMember";
		if (isMember) {
			// Before selecting the workspace, as the layout drops a selected
			// workspace that isn't in the list.
			const { data } = await workspacesQuery.refetch();
			const workspaceId = response.ok
				? response.data.id
				: data?.workspaces.find((workspace) => workspace.name === invite.workspaceName)?.id;
			if (workspaceId) setWorkspaceId(workspaceId);
			toast(response.ok ? "You've joined the workspace" : "You're already in this workspace", "success");
		}

		await queryClient.invalidateQueries({ queryKey: userInviteKeys.all() });
		setJoiningId();
		return response.ok || isMember ? undefined : response.data.error;
	};

	return { acceptInvite, joiningId };
}
