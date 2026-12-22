import { Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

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
	mounted: number;
	unmountedAt: number;
}

/** How soon a group has to remount to count as the same navigation. */
const REMOUNT_WINDOW_MS = 100;

const groups = new Map<string, GroupMemory>();

/**
 * Tracks the active item in a row of tabs or links, so that one marker can slide
 * between them. The active item must carry `data-active="true"`.
 *
 * Undefined until it has been measured, which is always the case on the server,
 * so mark the active item some other way until then.
 *
 * @param container  the positioned element holding the items and the marker
 * @param active     changes whenever a different item becomes active
 * @param group      a name shared by containers that replace each other, such as
 *                   tabs that are separate routes, so the marker slides from where
 *                   the previous one left it
 */
export const createIndicator = (
	container: Accessor<HTMLElement | undefined>,
	active: Accessor<unknown>,
	group?: string
): Accessor<IndicatorPosition | undefined> => {
	const [position, setPosition] = createSignal<IndicatorPosition>();

	const measure = (): IndicatorPosition | undefined => {
		const item = container()?.querySelector<HTMLElement>('[data-active="true"]');
		if (!item) return undefined;
		return {
			left: item.offsetLeft,
			top: item.offsetTop,
			width: item.offsetWidth,
			height: item.offsetHeight,
		};
	};

	const memory: GroupMemory = (group && groups.get(group)) || { mounted: 0, unmountedAt: -Infinity };
	if (group) groups.set(group, memory);

	const update = () => {
		memory.position = measure();
		setPosition(memory.position);
	};

	createEffect(() => {
		const element = container();
		if (!element) return;

		const isReplacing = memory.mounted > 0 || performance.now() - memory.unmountedAt < REMOUNT_WINDOW_MS;
		memory.mounted += 1;

		let frame: number | undefined;
		if (isReplacing && memory.position) {
			setPosition(memory.position);
			frame = requestAnimationFrame(() => {
				// The browser has to see the old position first, or there's nothing to slide from.
				void element.offsetWidth;
				update();
			});
		} else {
			update();
		}

		const observer = new ResizeObserver(() => update());
		observer.observe(element);

		onCleanup(() => {
			if (frame !== undefined) cancelAnimationFrame(frame);
			observer.disconnect();
			memory.mounted -= 1;
			memory.unmountedAt = performance.now();
		});
	});

	createEffect(on(active, update, { defer: true }));

	return position;
};
