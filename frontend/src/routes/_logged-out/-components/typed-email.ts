import { createSignal } from "solid-js";

/**
 * The email typed into any of the logged out pages, so that it comes along when
 * going from one to another. Not the password: it isn't always the same one.
 */
export const [typedEmail, setTypedEmail] = createSignal("");
