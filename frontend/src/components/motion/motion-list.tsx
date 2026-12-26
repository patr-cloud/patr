import { mergeProps, ParentProps } from "solid-js";
import { TransitionGroup } from "solid-transition-group";
import type { PresenceKind } from "~/components/motion/presence";
import { onEnter, onExit } from "~/components/motion/settle";

interface MotionListProps {
	/**
	 * How items come and go. `collapse` is for stacked rows, and each item must be
	 * an element with the `motion-collapse` class around a single child. `pop` is
	 * for items that wrap, such as chips. Defaults to `collapse`.
	 */
	kind?: Extract<PresenceKind, "collapse" | "pop" | "toast">;
}

/**
 * Animates items being added to and removed from a list the user edits. Wrap a
 * `<For>` whose items keep their identity: one keyed on objects that get rebuilt,
 * or an `<Index>`, animates the wrong rows. Not for lists that a refetch or
 * paging can change.
 */
const MotionList = (rawProps: ParentProps<MotionListProps>) => {
	const props = mergeProps({ kind: "collapse" as const }, rawProps);

	return (
		<TransitionGroup name={`motion-${props.kind}`} moveClass="motion-move" onEnter={onEnter} onExit={onExit}>
			{props.children}
		</TransitionGroup>
	);
};

export default MotionList;
