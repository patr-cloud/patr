import type { AnyRouter, ParsedLocation } from "@tanstack/solid-router";
import { Accessor, createEffect, onCleanup } from "solid-js";
import { isServer } from "solid-js/web";
import { isWithin, SIDEBAR_ITEMS } from "~/components/sidebar/items";

/**
 * How one page in the sidebar gives way to another. `directional` slides the
 * way the sidebar's marker moves, `rise` always lifts. Changing this word is all
 * it takes to switch.
 */
const LIST_MOTION = "directional" as "directional" | "rise";

/** How a page comes in. The page it replaces always leaves at once. */
type PageMotion =
	| "none"
	| "fade"
	/** From below and from above, for pages further down and up the sidebar. */
	| "down"
	| "up"
	| "rise"
	/** From the right when going into something, from the left when coming back out. */
	| "forward"
	| "back"
	/** A tab: its blocks follow each other in while the header stays put. */
	| "cascade"
	/** A list and one of its items: the item's name travels between the two. */
	| "morph";

/** Where a page is in the sidebar, or -1 if it isn't, like the profile. */
const sidebarIndex = (path: string) => SIDEBAR_ITEMS.findIndex((item) => isWithin(item.href, path));

const segments = (path: string) => path.split("/").slice(1);

/** What a resource's name is marked with, in its list and in the heading of its page. The two become one that moves. */
export const morphTarget = (id: string) => `name-${id}`;

/**
 * The resource that opens or closes by going between these pages, if one of them
 * is its list. Its name has to be on screen, or there's nothing to move.
 */
const morphedId = (from: string, to: string) => {
	const [list, page] = from.length < to.length ? [from, to] : [to, from];
	const id = page.startsWith(`${list}/`) ? page.slice(list.length + 1) : "";
	const isShown = /^[0-9a-f]{32}$/.test(id) && !!document.querySelector(`[data-morph="${morphTarget(id)}"]`);
	return isShown ? id : undefined;
};

const REVERSED: Partial<Record<PageMotion, PageMotion>> = { up: "down", down: "up", forward: "back", back: "forward" };
const reverse = (motion: PageMotion) => REVERSED[motion] ?? motion;

const motionBetween = (from: string, to: string): PageMotion => {
	const fromIndex = sidebarIndex(from);
	const toIndex = sidebarIndex(to);
	const isSameSection = fromIndex === toIndex && segments(from)[0] === segments(to)[0];

	if (isSameSection) {
		if (morphedId(from, to)) return "morph";
		return segments(to).length < segments(from).length ? "back" : "forward";
	}
	if (fromIndex === -1 || toIndex === -1) return "fade";
	// A link to something inside another section.
	if (to !== SIDEBAR_ITEMS[toIndex].href) return "forward";
	if (LIST_MOTION === "rise") return "rise";
	return toIndex > fromIndex ? "down" : "up";
};

const prefersReducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * Whether the browser can limit a view transition to some navigations. Without
 * that the router would run one on every navigation.
 */
const canMorph =
	!isServer &&
	"startViewTransition" in document &&
	CSS.supports("selector(:root:active-view-transition-type(morph))");

let fadesNext = false;

/**
 * Makes the next navigation a plain fade. For leaving a page whose resource was
 * just deleted, or its name would fly into a row that's about to vanish.
 */
export const fadeNextPage = () => {
	fadesNext = true;
};

const pickMotion = (from: ParsedLocation | undefined, to: ParsedLocation): PageMotion => {
	if (!from || from.pathname === to.pathname) return "none";
	if (fadesNext) return "fade";

	// The browser's back button undoes whatever got us here.
	const isBack = to.state.__TSR_index < from.state.__TSR_index;
	const motion = isBack
		? reverse(motionBetween(to.pathname, from.pathname))
		: motionBetween(from.pathname, to.pathname);

	if (motion === "morph" && prefersReducedMotion()) return "fade";
	if (motion === "morph" && !canMorph) return to.pathname.length > from.pathname.length ? "forward" : "back";
	return motion;
};

const morphStyles = canMorph ? new CSSStyleSheet() : undefined;
if (morphStyles) document.adoptedStyleSheets.push(morphStyles);

/**
 * The router's `defaultViewTransition`: opts out for everything but a morph. Only
 * the resource being opened gets a `view-transition-name`, or every row in the
 * list would be lifted out of the page.
 */
export const viewTransition = canMorph && {
	types: ({ fromLocation, toLocation }: { fromLocation?: ParsedLocation; toLocation: ParsedLocation }) => {
		if (!fromLocation || pickMotion(fromLocation, toLocation) !== "morph") return false as const;

		const id = morphedId(fromLocation.pathname, toLocation.pathname);
		morphStyles?.replaceSync(`[data-morph="${morphTarget(id!)}"]{view-transition-name:morph-name}`);
		return ["morph"];
	},
};

/** The motion the navigation under way calls for, until a page has played it. */
let pending: { motion: PageMotion; since: number; card?: CardLayout } | undefined;

/** How long a navigation has to put its page on screen. Later changes aren't its doing. */
const PENDING_MS = 1000;

/** How long after switching tabs content that had to load still belongs to the switch. */
const CASCADE_MS = 1000;
let cascadedAt = -Infinity;

/** Works out the motion of every navigation, just before its page mounts. Call once per router. */
export const trackNavigation = (router: AnyRouter) => {
	const isTab = ({ pathname }: ParsedLocation) =>
		!!router.getMatchedRoutes(pathname)[0].at(-1)?.options.staticData?.isTab;

	router.subscribe("onBeforeRouteMount", ({ fromLocation, toLocation }) => {
		// Reloading a page, as logging in does, still leaves it the motion it came with.
		if (fromLocation?.pathname === toLocation.pathname) return;

		const isTabSwitch = fromLocation && isTab(fromLocation) && isTab(toLocation);
		const motion = isTabSwitch ? "cascade" : pickMotion(fromLocation, toLocation);
		pending = { motion, since: performance.now(), card: motion === "none" ? undefined : measureCard() };
		fadesNext = false;
		cascadedAt = -Infinity;
	});
};

/** The web animations here outlive an element being taken out and put back, which restarts a CSS animation. */
const enter = (element: Element, translate: string, duration: number, delay = 0) =>
	element.animate([{ offset: 0, opacity: 0, translate: prefersReducedMotion() ? "none" : translate }], {
		duration,
		delay,
		easing: translate === "none" ? "ease" : "cubic-bezier(0.23, 1, 0.32, 1)",
		fill: "backwards",
	});

/** The pieces a tab's content visibly consists of: at least four, if it has that many. */
const blocksIn = (body: Element) => {
	const blocks = [...body.children];
	while (blocks.length > 0 && blocks.length < 4) {
		const tallest = blocks.reduce((a, b) => (b.clientHeight > a.clientHeight ? b : a));
		if (!(tallest instanceof HTMLElement) || tallest.childElementCount === 0) break;
		blocks.splice(blocks.indexOf(tallest), 1, ...tallest.children);
	}
	return blocks;
};

const stagger = (content: Element) => {
	blocksIn(content).forEach((block, index) => enter(block, "0 10px", 220, Math.min(index, 8) * 25));
};

/** Brings a tab's content in, one block after the other. */
export const cascade = (body: Element) => {
	cascadedAt = performance.now();
	stagger(body);
};

/**
 * Brings in what takes the place of a loading state in its parent. Call it just
 * before that happens. It fades, or cascades if it's what a tab was waiting for.
 *
 * @param wasShown  whether the loading state has been on screen. If not, the
 *                  content was there all along and has nothing to come in from
 */
export const enterReplacement = (loadingState: Element, wasShown: boolean) => {
	const isCascading = performance.now() - cascadedAt < CASCADE_MS;
	if (!wasShown && !isCascading) return;

	const parent = loadingState.parentElement;
	const before = new Set(parent?.children);
	queueMicrotask(() => {
		for (const child of parent?.children ?? []) {
			if (before.has(child)) continue;
			if (isCascading) stagger(child);
			else enter(child, "none", 150);
		}
	});
};

/** How long a skeleton takes to turn into rows, at least and at most, and to go when there are none. */
const SKELETON_MIN_FADE_MS = 150;
const SKELETON_MAX_FADE_MS = 500;
const SKELETON_EXIT_MS = 100;

/**
 * Turns a list's skeleton into the list. A copy of the skeleton stays on top of
 * the rows and slowly fades away. If there turn out to be no rows it goes quickly,
 * and an empty state waits for it to be gone. Call it just before the skeleton is
 * removed.
 *
 * @param wasShown    see `enterReplacement`, which this leaves it to if the
 *                    skeleton hasn't become visible yet
 * @param visibleFor  how long it has been visible, in milliseconds. The fade takes
 *                    as long, or a glimpse of a skeleton would hold up the rows
 */
export const leaveSkeleton = (skeleton: HTMLElement, wasShown: boolean, visibleFor: number) => {
	const visibility = Number(getComputedStyle(skeleton).opacity);
	const parent = skeleton.parentElement;
	const container = skeleton.offsetParent;
	if (!visibility || !parent || !container) {
		enterReplacement(skeleton, wasShown);
		return;
	}

	const leftAt = performance.now();
	const fade = Math.min(Math.max(visibleFor, SKELETON_MIN_FADE_MS), SKELETON_MAX_FADE_MS);
	const before = new Set(parent.children);
	const { left, top, width } = skeleton.getBoundingClientRect();
	const origin = container.getBoundingClientRect();
	const headHeight = skeleton.querySelector("thead")?.offsetHeight ?? 0;
	const shimmer = skeleton
		.getAnimations({ subtree: true })
		.find((animation) => animation instanceof CSSAnimation && animation.animationName === "motion-shimmer");

	const copy = skeleton.lastElementChild!.cloneNode(true) as HTMLElement;
	copy.style.opacity = String(visibility);
	copy.style.setProperty("--shimmer-delay", `-${shimmer?.currentTime ?? 0}ms`);

	const overlay = document.createElement("div");
	overlay.inert = true;
	overlay.ariaHidden = "true";
	overlay.append(copy);
	Object.assign(overlay.style, {
		position: "absolute",
		overflow: "hidden",
		left: `${left - origin.left}px`,
		top: `${top - origin.top}px`,
		width: `${width}px`,
		bottom: "0",
	});

	queueMicrotask(() => {
		// The page was left, or the tab was and the new one is already coming in.
		if (!container.isConnected || cascadedAt >= leftAt) return;

		const added = [...parent.children].filter((child) => !before.has(child));
		const hasRows = added.some((child) => child.querySelector("tbody .table-row"));
		if (added.some((child) => child.querySelector("table"))) {
			// The headings are the same in both, so only what's under them is covered.
			overlay.style.top = `${top - origin.top + headHeight}px`;
			overlay.style.background = getComputedStyle(container).backgroundColor;
			copy.style.marginTop = `-${headHeight}px`;
			const head = copy.querySelector("thead");
			if (head) {
				head.textContent = "";
				head.style.height = `${headHeight}px`;
			}
			for (const child of added) {
				child.querySelector("thead")?.animate([{ opacity: visibility }], { duration: fade });
			}
		} else {
			for (const child of added) enter(child, "none", 150, SKELETON_EXIT_MS);
		}

		container.append(overlay);
		overlay
			.animate([{ opacity: 1 }, { opacity: 0 }], {
				duration: hasRows ? fade : SKELETON_EXIT_MS,
				easing: "ease",
				fill: "forwards",
			})
			.finished.catch(() => {})
			.finally(() => overlay.remove());
	});
};

/**
 * Slides a page in. A `PageContainer` stays in place and moves what's in it, so
 * that it can cut off what sticks out. That would otherwise flash a scrollbar.
 */
const slide = (page: HTMLElement, translate: string, duration: number) => {
	if (!page.hasAttribute("data-page")) {
		enter(page, translate, duration);
		return;
	}
	const animations = [...page.children].map((child) => enter(child, translate, duration));
	page.style.overflow = "clip";
	void Promise.allSettled(animations.map((animation) => animation.finished)).then(() => {
		page.style.overflow = "";
	});
};

/** The card of a logged out page. Between two pages that have one, it resizes instead of the page moving. */
const CARD = "[data-card]";

/** How the card looked before a change: its height, and where in it each `data-morph` part was. */
interface CardLayout {
	height: number;
	parts: Map<string, { x: number; y: number }>;
}

const measureCard = (): CardLayout | undefined => {
	const card = document.querySelector(CARD);
	if (!card) return undefined;

	const { left, top, height } = card.getBoundingClientRect();
	const parts = [...card.querySelectorAll<HTMLElement>("[data-morph]")].map((part) => {
		const rect = part.getBoundingClientRect();
		return [part.dataset.morph!, { x: rect.left - left, y: rect.top - top }] as const;
	});
	return { height, parts: new Map(parts) };
};

const playCard = (card: HTMLElement, before: CardLayout) => {
	if (prefersReducedMotion()) {
		enter(card, "none", 150);
		return;
	}
	const timing = { duration: 260, easing: "cubic-bezier(0.23, 1, 0.32, 1)" };
	const { left, top, height } = card.getBoundingClientRect();
	const wasThere = (part: Element) => before.parts.has((part as HTMLElement).dataset.morph ?? "");

	const animateChildren = (parent: Element) => {
		for (const child of parent.children) {
			if (wasThere(child)) {
				const from = before.parts.get((child as HTMLElement).dataset.morph!)!;
				const rect = child.getBoundingClientRect();
				const translate = `${from.x - (rect.left - left)}px ${from.y - (rect.top - top)}px`;
				child.animate([{ offset: 0, translate }], timing);
			} else if ([...child.querySelectorAll("[data-morph]")].some(wasThere)) {
				animateChildren(child);
			} else {
				enter(child, "none", 200, 60);
			}
		}
	};
	animateChildren(card);

	card.style.overflow = "clip";
	const resize = card.animate([{ height: `${before.height}px` }, { height: `${height}px` }], timing);
	void resize.finished
		.catch(() => {})
		.then(() => {
			card.style.overflow = "";
		});
};

/**
 * Changes what the logged out card shows. It resizes in place, the parts that are
 * there before and after (`data-morph`) travel to their new spot, and the rest
 * fades in. Moving between its pages does the same by itself.
 */
export const morphCard = (change: () => void) => {
	const before = measureCard();
	change();
	const card = document.querySelector<HTMLElement>(CARD);
	if (card && before) playCard(card, before);
};

const play = (motion: PageMotion, page: HTMLElement) => {
	switch (motion) {
		case "fade":
			return enter(page, "none", 150);
		case "down":
			return slide(page, "0 14px", 220);
		case "up":
			return slide(page, "0 -14px", 220);
		case "rise":
			return slide(page, "0 8px", 200);
		case "forward":
			return slide(page, "20px 0", 220);
		case "back":
			return slide(page, "-20px 0", 220);
		case "cascade": {
			const body = page.querySelector("[data-page-body]");
			return body ? cascade(body) : undefined;
		}
	}
};

/**
 * Animates the pages an `<Outlet />` swaps inside `container`.
 *
 * It watches the DOM, because Solid only puts a page on screen some time after
 * the route has changed, and the animation has to start in that same frame.
 */
export const createPageMotion = (container: Accessor<HTMLElement | undefined>) => {
	createEffect(() => {
		const element = container();
		if (!element) return;

		const observer = new MutationObserver((records) => {
			const removed = records.flatMap((record) => [...record.removedNodes]);
			const added = new Set(records.flatMap((record) => [...record.addedNodes]));
			const pages = [...added].filter((node) => node instanceof HTMLElement && node.isConnected) as HTMLElement[];
			if (pages.length === 0 || !pending) return;

			const { motion, since, card: before } = pending;
			pending = undefined;
			if (performance.now() - since >= PENDING_MS) return;
			const cardIn = (page: HTMLElement) => (page.matches(CARD) ? page : page.querySelector<HTMLElement>(CARD));
			const isCardChange = !!before && pages.some(cardIn);
			for (const page of pages) {
				// What both pages have in common holds still, such as the footer of the sign-in pages.
				const isUnchanged = removed.some((node) => node !== page && node.isEqualNode(page));
				if (isUnchanged) continue;

				const card = cardIn(page);
				if (card && before) playCard(card, before);
				else play(isCardChange ? "rise" : motion, page);
			}
		});
		observer.observe(element, { childList: true });
		onCleanup(() => observer.disconnect());
	});
};
