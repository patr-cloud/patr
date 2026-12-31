import { For, JSX, onCleanup, Show } from "solid-js";
import { isServer } from "solid-js/web";
import { leaveSkeleton } from "~/components/motion/navigation";
import Table from "~/components/table";

/** What a column holds: a word or two, something that fills it such as an ID, a status, or a lone icon. */
type SkeletonCell = "text" | "long" | "chip" | "icon";

interface ListSkeletonProps {
	/** What is loading, such as "Loading deployments...". Only read out, not shown. */
	label: string;
	/** The `column_grids` of the list's `Table`. */
	column_grids: string[];
	/** The `headings` of the list's `Table`. */
	headings: JSX.Element[];
	/** What each column holds. */
	cells: SkeletonCell[];
	/** How many columns, from the first, are left-aligned. Rows centre their cells unless they say otherwise. */
	startAligned?: number;
	/** What the list's cards hold, if it shows cards instead of a table on small screens. */
	card?: {
		/** Whether there's a status beside the name. */
		chip?: boolean;
		/** The fields under the name. One that can be copied is taller, because of its button. */
		fields?: { label: string; copyable?: boolean }[];
		/** Whether the fields' values sit at the far edge, not beside their labels. */
		spread?: boolean;
	};
}

/**
 * How visible each row is, and how much of its column its name takes up. They
 * fade out downwards, since there's no telling how many will come.
 */
const ROWS = [
	{ opacity: 1, nameWidth: "46%" },
	{ opacity: 0.85, nameWidth: "36%" },
	{ opacity: 0.65, nameWidth: "54%" },
	{ opacity: 0.45, nameWidth: "42%" },
	{ opacity: 0.25, nameWidth: "50%" },
];

const Bar = (props: { width?: string; class?: string }) => (
	<span class={`shimmer block rounded-xs bg-white/12 ${props.class ?? "h-2.5"}`} style={{ width: props.width }} />
);

/** As tall as a `StatusChip`, whose text scales with the screen. */
const Chip = () => (
	<span class="shimmer w-19 max-w-full shrink-0 rounded-xs bg-white/8 border border-transparent py-1 text-xs">
		&nbsp;
	</span>
);

/**
 * Grey rows in the place of a list that's loading. They stay invisible for the
 * first 200ms, so a fast load never flashes them, then turn into the real rows
 * without anything moving.
 *
 * That only works if it's as tall as the real thing, so describe the list's own
 * columns and cards. `e2e/specs/navigation/skeleton.spec.ts` compares the two.
 */
const ListSkeleton = (props: ListSkeletonProps) => {
	let element!: HTMLDivElement;
	let wasShown = false;
	/** When it started to become visible. Unknown if that was before the page's code ran. */
	let visibleSince = -Infinity;

	if (!isServer) {
		requestAnimationFrame(() => (wasShown = element.isConnected));
		onCleanup(() => leaveSkeleton(element, wasShown, performance.now() - visibleSince));
	}

	const cell = (kind: SkeletonCell, column: number, nameWidth: string) => {
		if (kind === "chip") return <Chip />;
		if (kind === "icon") return <Bar class="h-4 w-4" />;
		if (kind === "long") return <Bar width="80%" />;
		return <Bar width={column === 0 ? nameWidth : "50%"} />;
	};

	const table = () => (
		<Table
			column_grids={props.column_grids}
			headings={props.headings}
			rows={ROWS}
			renderRow={({ opacity, nameWidth }) => (
				<tr class="table-row" style={{ opacity }}>
					<For each={props.cells}>
						{(kind, column) => (
							<td
								class={`${props.column_grids[column()]} min-w-0 ${
									column() < (props.startAligned ?? 0) ? "justify-start!" : ""
								}`}
							>
								{cell(kind, column(), nameWidth)}
							</td>
						)}
					</For>
				</tr>
			)}
		/>
	);

	return (
		<div
			ref={element}
			role="status"
			class="w-full pointer-events-none animate-skeleton-in"
			onAnimationStart={(e) => {
				// The shimmer of the bars inside bubbles up here too.
				if (e.target === e.currentTarget) visibleSince = performance.now();
			}}
		>
			<span class="sr-only">{props.label}</span>
			<div aria-hidden="true">
				<Show when={props.card} fallback={table()}>
					{(card) => (
						<>
							<div class="md:hidden flex flex-col gap-2">
								<For each={ROWS}>
									{({ opacity, nameWidth }) => (
										<div
											class="bg-secondary-light rounded-xs p-md border border-border-color"
											style={{ opacity }}
										>
											<div class="flex justify-between items-start gap-2 mb-2">
												<div class="flex-1 flex items-center">
													{/* Only there to be as tall as a line of text. */}
													<span class="w-0">&nbsp;</span>
													<Bar width={nameWidth} />
												</div>
												<Show when={card().chip}>
													<Chip />
												</Show>
											</div>
											<Show when={card().fields}>
												{(fields) => (
													<div class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-grey">
														<For each={fields()}>
															{(field) => (
																<>
																	<span>{field.label}</span>
																	<span
																		class={`flex items-center ${field.copyable ? "min-h-5.5" : ""} ${
																			card().spread ? "justify-end" : ""
																		}`}
																	>
																		<Bar width={field.copyable ? "80%" : "40%"} />
																	</span>
																</>
															)}
														</For>
													</div>
												)}
											</Show>
										</div>
									)}
								</For>
							</div>
							<div class="hidden md:block">{table()}</div>
						</>
					)}
				</Show>
			</div>
		</div>
	);
};

export default ListSkeleton;
