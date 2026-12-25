import { createSignal } from "solid-js";

/** How long the API waits between two code emails to an address. Mirrors `SIGN_UP_OTP_COOLDOWN`. */
export const SIGN_UP_CODE_COOLDOWN_MS = 5 * 60 * 1000;

interface PendingSignUp {
	email: string;
	password: string;
	/** When the last code was emailed, in milliseconds since the epoch. */
	codeSentAt: number;
}

/**
 * The sign-up started in this tab, for the code page to finish. The password is
 * only sent along with the code, so it waits here until then. Keep it in memory:
 * it must never reach web storage, the URL or the router's history state.
 */
export const [pendingSignUp, setPendingSignUp] = createSignal<PendingSignUp | null>(null);
