import { ParentProps } from "solid-js";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";
import Presence from "~/components/motion/presence";

interface CollapseProps {
	/** Whether the content is open. It is unmounted once it has closed. */
	when: boolean;
	/** Additional classes for the outer element. */
	class?: MaybeAccessor<string | undefined>;
}

/**
 * Opens and closes its content by height, so what's below slides instead of
 * jumping. Put spacing inside it: a parent's `gap` still appears all at once.
 */
const Collapse = (props: ParentProps<CollapseProps>) => {
	return (
		<Presence when={props.when} kind="collapse">
			<div class={`motion-collapse ${get(props.class) ?? ""}`}>
				<div>{props.children}</div>
			</div>
		</Presence>
	);
};

export default Collapse;
