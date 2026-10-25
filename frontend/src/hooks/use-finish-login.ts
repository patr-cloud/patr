import { useNavigate, useRouter } from "@tanstack/solid-router";
import { clearPendingInvite, readPendingInvite } from "~/utils/pending-invite";
import { useAuthState } from "./state-hooks";

/**
 * The last step of every way to log in: stores the tokens and leaves the auth
 * pages, for `returnTo` if the login page was given one, for the invite the user
 * arrived with if there is one, or else for the dashboard.
 */
export function useFinishLogin() {
	const [, setAuthState] = useAuthState();
	const router = useRouter();
	const navigate = useNavigate();

	return async (tokens: { accessToken: string; refreshToken: string }, returnTo?: string) => {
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

		// `returnTo` is user-controlled, so it's only followed to a page on this
		// origin.
		let returnUrl: URL | undefined;
		try {
			returnUrl = returnTo ? new URL(returnTo, window.location.origin) : undefined;
		} catch {
			// ignore a `returnTo` that isn't a URL
		}
		if (returnUrl?.origin === window.location.origin) {
			await navigate({ to: `${returnUrl.pathname}${returnUrl.search}${returnUrl.hash}`, replace: true });
			return;
		}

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
