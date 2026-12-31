import { mergeProps, Show } from "solid-js";
import Button from "~/components/button";
import { ButtonVariant } from "~/utils/color";

interface ErrorStateProps {
	/** What went wrong, in full. */
	message: string;
	/** Tries again. Without it there is no Retry button. */
	onRetry?: () => void;
	/** `page` centres it with room around it. `inline` is for a small spot in a page that's already there. */
	size?: "page" | "inline";
}

/** Stands in for content that failed to load. */
const ErrorState = (rawProps: ErrorStateProps) => {
	const props = mergeProps({ size: "page" as const }, rawProps);

	return (
		<div
			role="alert"
			class={`flex flex-col animate-fade-in ${
				props.size === "page" ? "items-center justify-center gap-4 py-16" : "items-start gap-xs"
			}`}
		>
			<p class="text-error text-sm">{props.message}</p>
			<Show when={props.onRetry}>
				<Button
					type="button"
					variant={props.size === "page" ? ButtonVariant.Outlined : ButtonVariant.Plain}
					onClick={() => props.onRetry?.()}
					class="text-sm"
				>
					Retry
				</Button>
			</Show>
		</div>
	);
};

export default ErrorState;
