import { useNavigate, useRouter } from "@tanstack/solid-router";
import { clearPendingInvite, readPendingInvite } from "~/utils/pending-invite";
import { useAuthState } from "~/hooks/state-hooks";

/**
 * The last step of every way to log in: stores the tokens and leaves the auth
 * pages, for the invite the user arrived with if there is one, or else for the
 * dashboard.
 */
export function useFinishLogin() {
	const [, setAuthState] = useAuthState();
	const router = useRouter();
	const navigate = useNavigate();

	return async (tokens: { accessToken: string; refreshToken: string }) => {
		const newAuth = {
			type: "LoggedIn" as const,
			accessToken: tokens.accessToken,
			refreshToken: tokens.refreshToken,
		};
		setAuthState(newAuth);
		router.update({
			...router.options,
			context: {
				...router.options.context,
				auth: newAuth,
			},
		});
		await router.invalidate();

		const invite = readPendingInvite();
		// Used up here, or every later login in this tab would come back to it.
		clearPendingInvite();
		if (invite) {
			await navigate({
				to: "/accept-invite",
				search: { inviteId: invite.inviteId, email: invite.email },
				replace: true,
			});
		} else {
			await navigate({ to: "/", replace: true });
		}
	};
}
