import { Accessor, createEffect, createSignal, onCleanup } from "solid-js";

/** Where the active item sits inside its container. */
export interface IndicatorPosition {
	left: number;
	top: number;
	width: number;
	height: number;
}

/** The last position of a group's marker, and when its last container went away. */
interface GroupMemory {
	position?: IndicatorPosition;
	/** The newest container. One it replaced can outlive it for a moment, and mustn't write its position. */
	container?: HTMLElement;
	mounted: number;
	unmountedAt: number;
}

/** How soon a group has to remount to count as the same navigation. */
const REMOUNT_WINDOW_MS = 100;

const groups = new Map<string, GroupMemory>();

const isSamePosition = (a: IndicatorPosition | undefined, b: IndicatorPosition | undefined) =>
	a?.left === b?.left && a?.top === b?.top && a?.width === b?.width && a?.height === b?.height;

/**
 * Tracks the active item in a row of tabs or links, so that one marker can slide
 * between them. Every item must carry `data-active`, set to `"true"` on the active
 * one.
 *
 * Undefined until it has been measured, which is always the case on the server,
 * so mark the active item some other way until then.
 *
 * It watches the DOM rather than a signal: Solid holds effects back while a tab's
 * content is loading, by which time the tab itself already looks active.
 *
 * @param container  the positioned element holding the items and the marker
 * @param group      a name shared by containers that replace each other, such as
 *                   tabs that are separate routes, so the marker slides from where
 *                   the previous one left it. Must be a constant
 */
export const createIndicator = (
	container: Accessor<HTMLElement | undefined>,
	group?: string
): Accessor<IndicatorPosition | undefined> => {
	const [position, setPosition] = createSignal<IndicatorPosition | undefined>(undefined, { equals: isSamePosition });

	const memory: GroupMemory = (group && groups.get(group)) || { mounted: 0, unmountedAt: -Infinity };
	if (group) groups.set(group, memory);

	createEffect(() => {
		const element = container();
		if (!element) return;

		const update = () => {
			const item = element.querySelector<HTMLElement>('[data-active="true"]');
			const next = item && {
				left: item.offsetLeft,
				top: item.offsetTop,
				width: item.offsetWidth,
				height: item.offsetHeight,
			};
			setPosition(next ?? undefined);
			if (next && memory.container === element) memory.position = next;
		};

		const isReplacing = memory.mounted > 0 || performance.now() - memory.unmountedAt < REMOUNT_WINDOW_MS;
		memory.mounted += 1;
		memory.container = element;

		let frame: number | undefined;
		if (isReplacing && memory.position) {
			setPosition(memory.position);
			frame = requestAnimationFrame(() => {
				frame = undefined;
				// The browser has to see the old position first, or there's nothing to slide from.
				void element.offsetWidth;
				update();
			});
		} else {
			update();
		}

		const updateOnceShown = () => {
			if (frame === undefined) update();
		};

		// Items change size without the container doing so, when the web font loads.
		const sizes = new ResizeObserver(updateOnceShown);
		const watchSizes = () => {
			sizes.disconnect();
			sizes.observe(element);
			for (const item of element.querySelectorAll("[data-active]")) sizes.observe(item);
		};
		watchSizes();

		const changes = new MutationObserver((records) => {
			if (records.some((record) => record.type === "childList")) watchSizes();
			updateOnceShown();
		});
		changes.observe(element, { subtree: true, childList: true, attributeFilter: ["data-active"] });

		onCleanup(() => {
			if (frame !== undefined) cancelAnimationFrame(frame);
			sizes.disconnect();
			changes.disconnect();
			memory.mounted -= 1;
			memory.unmountedAt = performance.now();
		});
	});

	return position;
};
