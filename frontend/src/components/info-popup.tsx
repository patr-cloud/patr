import { createSignal, JSX } from "solid-js";
import { useDismiss } from "~/hooks";
import IconButton from "~/components/icon-button";
import Presence from "~/components/motion/presence";

interface InfoPopupProps {
	triggerIcon: () => JSX.Element;
	title?: string;
	content: (close: () => void) => JSX.Element;
}

const InfoPopup = (props: InfoPopupProps) => {
	const [showInstructions, setShowInstructions] = createSignal(false);
	const [popupRef, setPopupRef] = createSignal<HTMLDivElement>();
	useDismiss(popupRef, showInstructions, () => setShowInstructions(false));

	return (
		<div ref={setPopupRef} class="relative inline-block">
			<IconButton
				label="Show verification instructions"
				expanded={showInstructions()}
				onClick={(e) => {
					e.stopPropagation();
					setShowInstructions(!showInstructions());
				}}
			>
				{props.triggerIcon()}
			</IconButton>
			<Presence when={showInstructions()} kind="pop">
				<div class="absolute z-10 mt-2 p-4 bg-secondary-light border border-white/10 rounded-lg shadow-lg w-80 right-0 origin-top-right">
					{props.title && <h4 class="text-white font-semibold mb-2">{props.title}</h4>}
					{props.content(() => setShowInstructions(false))}
				</div>
			</Presence>
		</div>
	);
};

export default InfoPopup;
