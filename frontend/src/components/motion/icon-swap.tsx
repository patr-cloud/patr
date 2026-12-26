import { JSX } from "solid-js";

interface IconSwapProps {
	/** Which icon to show: `on` when true, `off` when false. */
	active: boolean;
	on: JSX.Element;
	off: JSX.Element;
}

/** Two icons in one spot, one fading and shrinking away as the other takes its place. */
const IconSwap = (props: IconSwapProps) => {
	const iconClass = (shown: boolean) =>
		`[grid-area:1/1] transition-[opacity,scale] ${shown ? "" : "opacity-0 scale-(--motion-icon-scale)"}`;

	return (
		<span class="inline-grid place-items-center">
			<span class={iconClass(props.active)}>{props.on}</span>
			<span class={iconClass(!props.active)}>{props.off}</span>
		</span>
	);
};

export default IconSwap;
