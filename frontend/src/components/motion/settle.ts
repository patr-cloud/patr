/**
 * Calls `done` once the element's enter or exit animation is over, and straight
 * away when there isn't one.
 *
 * `solid-transition-group` would otherwise wait for an `animationend` event. That
 * never comes for an element that is hidden or has its animation turned off, and
 * an exiting element would stay in the DOM for good. Only our own animations
 * count, because the element can hold others that run for hours, such as
 * spinners and the browser's autofill colour.
 */
const settle = (element: Element, done: () => void) => {
	const endTimes = element
		.getAnimations({ subtree: true })
		.filter((animation) => animation instanceof CSSAnimation && animation.animationName.startsWith("motion-"))
		.map((animation) => Number(animation.effect?.getComputedTiming().endTime ?? 0));
	const longest = Math.max(0, ...endTimes);

	if (longest === 0) done();
	else setTimeout(done, longest);
};

/** Waits for an element's enter animation. */
export const onEnter = settle;

/**
 * Waits for an element's exit animation, making it `inert` for the duration. Its
 * handlers still work after Solid disposes it, so a second click or Enter would
 * otherwise repeat whatever closed it.
 */
export const onExit = (element: Element, done: () => void) => {
	element.setAttribute("inert", "");
	// `inert` only drops the focus on the next frame, and an Enter can beat that.
	const focused = document.activeElement;
	if (focused instanceof HTMLElement && element.contains(focused)) focused.blur();
	settle(element, done);
};
