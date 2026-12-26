import { createMemo, mergeProps, ParentProps, Show } from "solid-js";
import { Portal } from "solid-js/web";
import { Transition } from "solid-transition-group";
import { onEnter, onExit } from "~/components/motion/settle";

/** How an element enters and leaves. Each kind is a pair of classes in `app.css`. */
export type PresenceKind =
	/** Fades, without moving. */
	| "fade"
	/** Menus, dropdowns, popovers and tooltips. Set `transform-origin` to the trigger's side. */
	| "pop"
	/** A backdrop that fades around a panel that scales. */
	| "dialog"
	/** Drops in from above. */
	| "toast"
	/** Opens and closes its height. Use `Collapse`, which sets up the markup it needs. */
	| "collapse";

interface PresenceProps {
	/** Whether the child is on screen. It stays mounted until its exit has played. */
	when: boolean;
	/** The motion to use. Defaults to `fade`. */
	kind?: PresenceKind;
	/** Render into `document.body`, for overlays that no ancestor should clip. */
	portal?: boolean;
	/** Play the enter motion even when the child is there from the start. */
	appear?: boolean;
	/** Called once the child has left the page. */
	onExited?: () => void;
}

/**
 * A `<Show>` that animates its child in and out. The child must be one element:
 * anything after the first is dropped.
 *
 * The child is disposed as soon as it starts to leave, so it keeps showing what
 * it last rendered, even if the state behind it is cleared.
 */
const Presence = (rawProps: ParentProps<PresenceProps>) => {
	const props = mergeProps({ kind: "fade" as PresenceKind }, rawProps);

	// The portal mounts on first use, so a closed overlay leaves nothing in the
	// body. That puts its first enter at mount, hence `appear`.
	const wasShown = createMemo<boolean>((shown) => shown || props.when, false);

	const content = () => (
		<Transition
			name={`motion-${props.kind}`}
			appear={props.appear || props.portal}
			onEnter={onEnter}
			onExit={onExit}
			onAfterExit={() => props.onExited?.()}
		>
			<Show when={props.when}>{props.children}</Show>
		</Transition>
	);

	return (
		<Show when={props.portal} fallback={content()}>
			<Show when={wasShown()}>
				<Portal>{content()}</Portal>
			</Show>
		</Show>
	);
};

export default Presence;
