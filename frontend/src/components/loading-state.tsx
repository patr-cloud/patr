import { mergeProps, onCleanup } from "solid-js";
import { isServer } from "solid-js/web";
import { LoadingSpinner } from "~/components/loading-spinner";
import { enterReplacement } from "~/components/motion/navigation";

interface LoadingStateProps {
	/** What is loading, such as "Loading deployments..." */
	label: string;
	/** `page` centres it with room around it. `inline` is for a small spot in a page that's already there. */
	size?: "page" | "inline";
}

/**
 * A spinner for content that hasn't arrived yet. It stays invisible for the first
 * 150ms, so a fast load never flashes one.
 *
 * What replaces it comes in by itself. Content that was there all along, because
 * it was cached, doesn't: this never makes it to the screen then.
 */
const LoadingState = (rawProps: LoadingStateProps) => {
	const props = mergeProps({ size: "page" as const }, rawProps);

	let element!: HTMLDivElement;
	let wasShown = false;

	if (!isServer) {
		requestAnimationFrame(() => (wasShown = element.isConnected));
		onCleanup(() => enterReplacement(element, wasShown));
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
