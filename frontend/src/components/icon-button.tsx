import { ParentProps } from "solid-js";
import { Color } from "~/utils/color";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

interface IconButtonProps {
	/** What the button does. Its tooltip, and its name for screen readers. */
	label: string;
	/** Click handler for the button */
	onClick?: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
	/** `Color.Error` for something destructive. Defaults to grey. */
	color?: Color.Grey | Color.Error | Color.Primary;
	/** Whether the button is disabled or not */
	disabled?: boolean;
	/** For a button that opens something: whether that is open now. */
	expanded?: boolean;
	/** Additional classes for the button. */
	class?: MaybeAccessor<string | undefined>;
}

/** A button that shows only an icon. Always `type="button"`, so it never submits a form it sits in. */
const IconButton = (props: ParentProps<IconButtonProps>) => {
	const colorClass = () => {
		switch (props.color) {
			case Color.Error:
				return "text-error";
			case Color.Primary:
				return "text-primary";
			default:
				return "text-grey not-disabled:hover:text-white";
		}
	};

	return (
		<button
			type="button"
			title={props.label}
			aria-label={props.label}
			aria-expanded={props.expanded}
			disabled={props.disabled}
			onClick={(e) => props.onClick?.(e)}
			class={`interactive inline-flex shrink-0 items-center justify-center p-1.5 rounded-xs not-disabled:cursor-pointer not-disabled:hover:bg-white/10 disabled:opacity-50 disabled:cursor-not-allowed ${colorClass()} ${get(props.class) ?? ""}`}
		>
			{props.children}
		</button>
	);
};

export default IconButton;
