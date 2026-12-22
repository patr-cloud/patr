import { mergeProps, onCleanup } from "solid-js";
import { isServer } from "solid-js/web";
import { LoadingSpinner } from "~/components/loading-spinner";

interface LoadingStateProps {
	/** What is loading, such as "Loading deployments..." */
	label: string;
	/** `page` centres it with room around it. `inline` is for a small spot in a page that's already there. */
	size?: "page" | "inline";
}

/** Fades in what takes the element's place in its parent. Call it just before that happens. */
const fadeInReplacement = (element: Element) => {
	const parent = element.parentElement;
	const before = new Set(parent?.children);

	queueMicrotask(() => {
		for (const child of parent?.children ?? []) {
			if (!before.has(child)) child.animate([{ opacity: 0, offset: 0 }], { duration: 150, easing: "ease" });
		}
	});
};

/**
 * A spinner for content that hasn't arrived yet. It stays invisible for the first
 * 150ms, so a fast load never flashes one.
 *
 * What replaces it fades in by itself. Content that was there all along, because
 * it was cached, doesn't: this never makes it to the screen then.
 */
const LoadingState = (rawProps: LoadingStateProps) => {
	const props = mergeProps({ size: "page" as const }, rawProps);

	let element!: HTMLDivElement;
	let wasShown = false;

	if (!isServer) {
		requestAnimationFrame(() => (wasShown = element.isConnected));
		onCleanup(() => {
			if (wasShown) fadeInReplacement(element);
		});
	}

	return (
		<div
			ref={element}
			role="status"
			class={`flex items-center gap-2 text-grey animate-fade-in-late ${
				props.size === "page" ? "justify-center py-16" : ""
			}`}
		>
			<LoadingSpinner size={props.size === "page" ? 20 : 16} />
			<span class="text-sm">{props.label}</span>
		</div>
	);
};

export default LoadingState;
