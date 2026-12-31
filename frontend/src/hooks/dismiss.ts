import { Accessor, createEffect, onCleanup } from "solid-js";
import useClickOutside from "~/hooks/click-outside";

/**
 * Closes a menu on a click outside it or on Escape. Escape puts the focus back on
 * the menu's trigger, which must carry `aria-expanded`.
 *
 * @param root    the element holding both the trigger and the menu
 * @param isOpen  whether the menu is open
 * @param close   closes it
 */
const useDismiss = (root: Accessor<HTMLElement | undefined>, isOpen: Accessor<boolean>, close: () => void) => {
	useClickOutside(root, () => close());

	createEffect(() => {
		if (!isOpen()) return;
		const listener = (e: KeyboardEvent) => {
			if (e.key !== "Escape" || e.defaultPrevented) return;
			close();
			root()?.querySelector<HTMLElement>("[aria-expanded]")?.focus();
		};
		document.addEventListener("keydown", listener);
		onCleanup(() => document.removeEventListener("keydown", listener));
	});
};

export default useDismiss;
