import { Accessor, createSignal, JSX } from "solid-js";
import Presence from "~/components/motion/presence";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

interface ExpandableRowProps {
	/**
	 * Renders the always-visible summary row's cells (the `<td>`s). Receives
	 * whether the row is open so the caller can draw a chevron that points the
	 * right way. An accessor, so the chevron turns instead of being replaced.
	 */
	summary: (open: Accessor<boolean>) => JSX.Element;
	/** The panel revealed below the summary row while it is open. */
	children: JSX.Element;
	/**
	 * When true the row is not expandable: it renders the summary with no toggle
	 * and never reveals a panel, and `summary` is told it's closed.
	 */
	disabled?: MaybeAccessor<boolean>;
	/** Start expanded. Defaults to collapsed. */
	defaultOpen?: boolean;
	/**
	 * Called whenever the row is toggled, with the new open state. Handy for
	 * lazily fetching the panel's data the first time it opens.
	 */
	onToggle?: (open: boolean) => void;
	/** Dims the row and its open panel and blocks them, such as while it's being deleted. */
	inert?: MaybeAccessor<boolean>;
	/** Additional classes for the summary `<tr>`. */
	class?: MaybeAccessor<string>;
}

/**
 * A table row that can expand in place to reveal a full-width detail panel
 * beneath it. Built to be returned from a {@link Table}'s `renderRow`, it keeps
 * its own open state (seeded by `defaultOpen`) and notifies `onToggle` on every
 * change. The caller owns the summary cells and the chevron so the row lines up
 * with the table's columns; this component only handles the toggle interaction
 * and the reveal.
 */
const ExpandableRow = (props: ExpandableRowProps) => {
	const [open, setOpen] = createSignal(props.defaultOpen ?? false);
	const isOpen = () => open() && !get(props.disabled);

	const toggle = (e: Event & { currentTarget: Element }) => {
		if (get(props.disabled)) return;
		// Meant for a button or link inside the row, such as a copy button.
		if ((e.target as Element).closest("a, button, input, [tabindex]") !== e.currentTarget) return;
		e.preventDefault();
		const next = !open();
		setOpen(next);
		props.onToggle?.(next);
	};

	return (
		<>
			<tr
				role="row"
				tabIndex={get(props.disabled) ? undefined : 0}
				onClick={toggle}
				onKeyDown={(e) => {
					if (e.key === "Enter" || e.key === " ") toggle(e);
				}}
				inert={get(props.inert)}
				class={`table-row ${get(props.disabled) ? "" : "cursor-pointer"} ${
					get(props.inert) ? "opacity-50" : ""
				} ${get(props.class) ?? ""}`}
			>
				{props.summary(isOpen)}
			</tr>
			{/* What `Collapse` does, on the row itself: its `div` can't go around a `<tr>`. */}
			<Presence when={isOpen()} kind="collapse">
				<tr
					role="row"
					inert={get(props.inert)}
					class={`motion-collapse group w-full ${get(props.inert) ? "opacity-50" : ""}`}
				>
					<td role="cell">
						<div class="p-md bg-secondary-dark border border-t-0 border-border-color group-last-of-type:rounded-b-xs">
							{props.children}
						</div>
					</td>
				</tr>
			</Presence>
		</>
	);
};

export default ExpandableRow;
