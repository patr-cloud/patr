import { For } from "solid-js";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

/** Which side of the union an environment variable's value sits on. */
export type ValueType = "string" | "secret";

interface ValueTypeToggleProps {
	/** The currently selected side. */
	value: MaybeAccessor<ValueType>;
	/** Fires with the side the user picked. */
	onChange: (value: ValueType) => void;
	/** Whether the toggle can be operated. */
	disabled?: MaybeAccessor<boolean>;
	/** Additional class for the container. */
	class?: MaybeAccessor<string>;
}

const OPTIONS: Array<{ value: ValueType; label: string }> = [
	{ value: "string", label: "String" },
	{ value: "secret", label: "Secret" },
];

/** A two-segment switch between a literal value and a secret reference. */
const ValueTypeToggle = (props: ValueTypeToggleProps) => {
	const isDisabled = () => get(props.disabled) ?? false;

	return (
		<div
			role="radiogroup"
			class={`relative grid grid-cols-2 self-stretch shrink-0 p-0.5 rounded-xs bg-secondary-light ${
				get(props.class) ?? ""
			}`}
		>
			{/* The two halves are the same width, so moving by one of them lands on the other. */}
			<span
				aria-hidden="true"
				class={`absolute inset-y-0.5 left-0.5 w-[calc(50%-2px)] rounded-xs bg-secondary-dark transition-[translate] duration-200 ease-out-quint motion-reduce:transition-none ${
					get(props.value) === OPTIONS[1].value ? "translate-x-full" : ""
				}`}
			/>
			<For each={OPTIONS}>
				{(option) => (
					<button
						type="button"
						role="radio"
						aria-checked={get(props.value) === option.value}
						disabled={isDisabled()}
						onClick={() => props.onChange(option.value)}
						class={`relative interactive-flat px-3 text-xs rounded-xs ${
							get(props.value) === option.value ? "text-white" : "text-grey hover:text-white"
						} ${isDisabled() ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`}
					>
						{option.label}
					</button>
				)}
			</For>
		</div>
	);
};

export default ValueTypeToggle;
