import { For, Show } from "solid-js";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";
import type { PaginationState } from "~/hooks/pagination";

interface PaginationProps {
	/** The pagination state object returned by createPaginationState() */
	state: PaginationState;
	/** Whether the list is currently loading — disables all controls. */
	loading?: MaybeAccessor<boolean>;
	/** Additional classes for the root element */
	class?: MaybeAccessor<string>;
	/**
	 * Rows pinned outside the paginated set and rendered only on the first page
	 * (the members page pins the workspace owner and every pending invite).
	 * They count toward the total and shift the displayed range, but not the
	 * page math — that still belongs to the paginated list alone.
	 */
	pinnedCount?: MaybeAccessor<number>;
}

/**
 * Builds a compact page-window array with at most 7 entries.
 * e.g. for totalPages=20, currentPage=10:  [1, "...", 9, 10, 11, "...", 20]
 */
const buildPageWindow = (current: number, total: number): (number | "...")[] => {
	if (total <= 7) {
		return Array.from({ length: total }, (_, i) => i + 1);
	}

	const first = 1;
	const last = total;
	const cur = current + 1; // convert to 1-indexed for display

	const showLeftEllipsis = cur > 4;
	const showRightEllipsis = cur < total - 3;

	if (!showLeftEllipsis && showRightEllipsis) {
		// near the start: [1 2 3 4 5 ... last]
		return [1, 2, 3, 4, 5, "...", last];
	}

	if (showLeftEllipsis && !showRightEllipsis) {
		// near the end: [1 ... last-4 last-3 last-2 last-1 last]
		return [first, "...", total - 4, total - 3, total - 2, total - 1, last];
	}

	// middle: [1 ... cur-1 cur cur+1 ... last]
	return [first, "...", cur - 1, cur, cur + 1, "...", last];
};

const Pagination = (props: PaginationProps) => {
	const isLoading = () => get(props.loading) ?? false;

	const pageWindow = () => buildPageWindow(props.state.page(), props.state.totalPages());

	const pinned = () => get(props.pinnedCount) ?? 0;
	const totalCount = () => props.state.totalCount() + pinned();

	// The pinned rows all sit on page 0, so they shift every later page's range
	// along by their count without ever being part of one.
	const rangeStart = () => props.state.page() * props.state.count() + 1 + (props.state.page() === 0 ? 0 : pinned());
	const rangeEnd = () => Math.min((props.state.page() + 1) * props.state.count() + pinned(), totalCount());

	const btnBase =
		"interactive h-8 flex items-center justify-center rounded-xs text-sm font-medium enabled:cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed";
	const btnPage = `${btnBase} w-8`;
	const btnInactive = `${btnPage} bg-secondary-light text-grey enabled:hover:bg-secondary-medium enabled:hover:text-white`;
	const btnActive = `${btnPage} bg-primary text-secondary font-semibold`;
	const btnFirstLast = `${btnBase} px-sm gap-xxs bg-secondary-light text-white enabled:hover:bg-secondary-medium`;

	return (
		<div
			class={`flex flex-col gap-sm sm:grid sm:grid-cols-[1fr_auto_1fr] sm:items-center mt-md ${get(props.class) ?? ""}`}
		>
			{/* Left: item range label */}
			<p class="text-sm text-grey">
				<Show when={totalCount() > 0} fallback={<span>No results</span>}>
					Showing&nbsp;
					<span class="text-white">
						{rangeStart()}–{rangeEnd()}
					</span>
					&nbsp;of <span class="text-white">{totalCount()}</span>
				</Show>
			</p>

			{/* Centre: page buttons */}
			<Show when={props.state.totalPages() > 1}>
				<div class="flex items-center gap-xs flex-wrap">
					{/* First page */}
					<button
						type="button"
						class={btnFirstLast}
						disabled={!props.state.canPrev() || isLoading()}
						onClick={() => props.state.setPage(0)}
						aria-label="First page"
					>
						<span aria-hidden="true">«</span>First
					</button>

					<For each={pageWindow()}>
						{(entry) => (
							<Show
								when={entry !== "..."}
								fallback={
									<span class="w-8 h-8 flex items-center justify-center text-grey text-sm select-none">
										…
									</span>
								}
							>
								<button
									class={(entry as number) - 1 === props.state.page() ? btnActive : btnInactive}
									disabled={isLoading()}
									onClick={() => props.state.setPage((entry as number) - 1)}
									aria-label={`Page ${entry}`}
									aria-current={(entry as number) - 1 === props.state.page() ? "page" : undefined}
								>
									{entry as number}
								</button>
							</Show>
						)}
					</For>

					{/* Last page */}
					<button
						type="button"
						class={btnFirstLast}
						disabled={!props.state.canNext() || isLoading()}
						onClick={() => props.state.setPage(props.state.totalPages() - 1)}
						aria-label="Last page"
					>
						Last<span aria-hidden="true">»</span>
					</button>
				</div>
			</Show>
		</div>
	);
};

export default Pagination;
