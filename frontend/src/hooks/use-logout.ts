import { httpRequest } from "~/utils/http-request";
import { createAsyncAction } from "~/hooks/actions";
import { useAuthState } from "~/hooks/state-hooks";

/** How long logging out waits for the server before going ahead without it. */
const LOGOUT_TIMEOUT_MS = 5000;

/**
 * Ends the session and goes to the login page. `beforeLeaving` runs once the
 * session is over, right before the page is left: renewing an expired access
 * token clears the tab's session storage, so anything the login page should
 * find there has to be written then.
 */
export function useLogout(beforeLeaving?: () => void) {
	const [, setAuthState] = useAuthState();

	const { execute: logout, isLoading: isLoggingOut } = createAsyncAction(async () => {
		// A race rather than an abort signal, so the limit also covers renewing an
		// expired access token, which `httpRequest` does first.
		const response = await Promise.race([
			httpRequest(`${import.meta.env.VITE_BASE_URL}/api/auth/sign-out`, { method: "POST" }),
			new Promise<undefined>((resolve) => setTimeout(resolve, LOGOUT_TIMEOUT_MS)),
		]);
		if (!response) {
			console.error("Timed out ending the session");
		} else if (!response.ok) {
			console.error("Failed to end the session:", response.data.error);
		}

		// Whatever the server said, or nobody could log out while it's down
		setAuthState({ type: "LoggedOut" });
		beforeLeaving?.();
		window.location.href = "/login";
	});

	return { logout, isLoggingOut };
}
