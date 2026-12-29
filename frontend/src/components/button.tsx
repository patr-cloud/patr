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
	 * Loading state for the button, if true, fades the label into a spinner and
	 * disables the button
	 */
	loading?: MaybeAccessor<boolean>;
	/**
	 * What the button is doing while it loads, such as "Deleting...". Only screen
	 * readers get it, since the spinner takes the label's place.
	 */
	loadingContent?: () => JSX.Element;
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

	const isBusy = () => !!get(props.loading);

	return (
		<button
			disabled={props.disabled || isBusy()}
			type={props.type}
			class={`${derivedClass()} ${props.loading === undefined ? "" : "busy-button"} ${isBusy() ? "disabled:opacity-100" : ""}`}
			data-busy={isBusy()}
			aria-label={props["aria-label"]}
			onClick={(e) => props.onClick?.(e)}
		>
			<Show when={props.loading !== undefined} fallback={props.children}>
				<span class="busy-button-label" aria-hidden={isBusy() && !!props.loadingContent}>
					{props.children}
				</span>
				<svg class="busy-button-spinner" viewBox="0 0 24 24" aria-hidden="true">
					<circle cx="12" cy="12" r="9" />
				</svg>
				<Show when={isBusy() && props.loadingContent}>
					<span class="sr-only">{props.loadingContent?.()}</span>
				</Show>
			</Show>
		</button>
	);
};

export default Button;
