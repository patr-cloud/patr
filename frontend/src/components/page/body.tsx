import { createEffect, mergeProps, on, ParentProps, Show, Suspense } from "solid-js";
import LoadingState from "~/components/loading-state";
import { cascade } from "~/components/motion/navigation";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

interface PageContainerBodyProps {
	/**
	 * Additional Classes for the body.
	 */
	class?: MaybeAccessor<string>;
	/**
	 * The tab it shows, on pages that have tabs. Switching animates the new one in.
	 */
	tab?: string;
}

/*
 * `flex-1 min-h-0`, not `h-full`: as a flex item, `height: 100%` gets shrunk to
 * fit beside the head and collapses to a few pixels once the page is bound to
 * the viewport. `min-h-0` is what lets it scroll instead of growing.
 *
 * It waits for data by itself, so the head and its buttons work meanwhile.
 */
const PageContainerBody = (rawProps: ParentProps<PageContainerBodyProps>) => {
	const props = mergeProps(
		{
			class: "",
		},
		rawProps
	);

	let body!: HTMLDivElement;
	createEffect(
		on(
			() => props.tab,
			() => cascade(body),
			{ defer: true }
		)
	);

	return (
		<section class="min-h-0 bg-secondary-dark p-sm md:p-md rounded-b-xs text-white flex-1 text-sm relative flex flex-col">
			<div ref={body} data-page-body class={`mx-auto w-full max-w-300 flex-1 min-h-0 ${get(props.class)}`}>
				{/* Keyed: a boundary that has loaded once would hold the old tab on screen until the new one has. */}
				<Show when={`tab ${props.tab}`} keyed>
					<Suspense fallback={<LoadingState label="Loading..." />}>{props.children}</Suspense>
				</Show>
			</div>
		</section>
	);
};

export default PageContainerBody;
