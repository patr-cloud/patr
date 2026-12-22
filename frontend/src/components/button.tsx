import { JSX, ParentProps, Show, mergeProps } from "solid-js";
import { Color, ButtonVariantEnum, ButtonVariant } from "~/utils/color";
import { buttonVariantClass, get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

type ButtonProps = {
	/**
	 * The Type of the button, defaults to 'button'.
	 */
	type?: "button" | "submit" | "reset";
	/**
	 * Additional Classes for the button.
	 */
	class?: MaybeAccessor<string | undefined>;
	/**
	 * The color of the button, defaults to Color.Primary.
	 */
	color?: Color;
	/**
	 * Whether the button is disabled or not
	 */
	disabled?: boolean;
	/**
	 * Button Variant, defaults to ButtonVariant.Plain
	 */
	variant?: ButtonVariantEnum;
	/**
	 * Click handler for the button
	 */
	onClick?: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
	/**
	 * Loading state for the button, if true, rolls the label away for a spinner and
	 * disables the button
	 */
	loading?: MaybeAccessor<boolean>;
	/**
	 * What the button is doing while it loads, such as "Deleting...". Only screen
	 * readers get it, since the spinner takes the label's place.
	 */
	loadingContent?: () => JSX.Element;
	/**
	 * Set for a moment after the action has worked, to close the spinner into a tick.
	 * The `isDone` of an action does this. Needs `loading` to be passed as well.
	 */
	done?: MaybeAccessor<boolean>;
	/**
	 * Accessible label for screen readers / a11y tools, forwarded to the
	 * underlying `<button>` element. Use this when the button's visual content
	 * (icon-only, for example) doesn't describe its purpose.
	 */
	"aria-label"?: string;
};

const Button = (rawProps: ParentProps<ButtonProps>) => {
	const props = mergeProps(
		{
			disabled: false,
			class: "",
			variant: ButtonVariant.Plain,
			color: Color.Primary,
		},
		rawProps
	);

	const derivedClass = () => {
		const weight = props.variant === ButtonVariant.Plain ? "" : "font-thin";
		return `flex items-center justify-center ${weight} ${buttonVariantClass(props.variant, props.color)} ${get(props.class) ?? ""}`;
	};

	const state = () => {
		if (get(props.loading)) return "busy";
		return get(props.done) ? "done" : undefined;
	};

	return (
		<button
			disabled={props.disabled || state() !== undefined}
			type={props.type}
			class={`${derivedClass()} ${props.loading === undefined ? "" : "busy-button"} ${state() ? "disabled:opacity-100" : ""}`}
			data-state={state()}
			aria-label={props["aria-label"]}
			onClick={(e) => props.onClick?.(e)}
		>
			<Show when={props.loading !== undefined} fallback={props.children}>
				<span class="busy-button-label" aria-hidden={!!state() && !!props.loadingContent}>
					{props.children}
				</span>
				<svg class="busy-button-ring" viewBox="0 0 24 24" aria-hidden="true">
					<g
						fill="none"
						stroke="currentColor"
						stroke-width="2.6"
						stroke-linecap="round"
						stroke-linejoin="round"
					>
						<circle cx="12" cy="12" r="9" />
						<path d="M8 12.4l2.8 2.7L16 9.6" />
					</g>
				</svg>
				<Show when={state() && props.loadingContent}>
					<span class="sr-only">{props.loadingContent?.()}</span>
				</Show>
			</Show>
		</button>
	);
};

export default Button;
