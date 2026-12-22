import { FiX } from "solid-icons/fi";
import {
	Accessor,
	createEffect,
	createSignal,
	createUniqueId,
	JSX,
	mergeProps,
	onCleanup,
	onMount,
	ParentProps,
	Setter,
} from "solid-js";
import Presence from "~/components/motion/presence";

interface ModalProps {
	renderTrigger: (setClose: (prev: boolean) => void) => JSX.Element;
	renderModalContent: (setClose: (prev: boolean) => void) => JSX.Element;
	/** External signal to control modal open/closed state (optional) */
	isOpen?: Accessor<boolean>;
	/** External setter to control modal open/closed state (optional) */
	setIsOpen?: Setter<boolean>;
}

interface ModalContainerProps {
	style?: JSX.CSSProperties;
	class?: string;
	width?: string;
	height?: string;
	closeFn: (prev: boolean) => void;
	onClick?: (e: MouseEvent) => void;
}

const ModalContainer = (rawProps: ParentProps<ModalContainerProps>) => {
	const props = mergeProps(
		{
			style: {},
			class: "",
		},
		rawProps
	);

	let panel!: HTMLDivElement;
	const headingId = createUniqueId();

	onMount(() => {
		// The heading is whatever the caller rendered, so it can only be found here.
		const heading = panel.querySelector("h1, h2, h3");
		if (heading) {
			heading.id ||= headingId;
			panel.setAttribute("aria-labelledby", heading.id);
		}
		// Unless a field inside asked for the focus. Those mount first.
		if (!panel.contains(document.activeElement)) panel.focus({ preventScroll: true });
	});

	return (
		<div
			ref={panel}
			role="dialog"
			aria-modal="true"
			tabIndex={-1}
			onClick={(e) => {
				e.stopPropagation();
				props.onClick?.(e);
			}}
			style={{
				width: props.width || "auto",
				height: props.height || "auto",
				...props.style,
			}}
			class={`relative bg-secondary-light rounded-xs p-6 w-full mx-4 min-w-75 shadow-lg outline-none ${props.class}`}
		>
			<button
				type="button"
				aria-label="Close"
				onClick={() => props.closeFn(false)}
				class="interactive absolute w-5 h-5 top-4 right-4 bg-primary text-secondary rounded-full cursor-pointer flex justify-center items-center hover:bg-primary/80"
			>
				<FiX size="16" />
			</button>
			{props.children}
		</div>
	);
};

/** How many modals are open. The page behind them is inert until the last one closes. */
let openModals = 0;

const Modal = (props: ModalProps) => {
	const [internalIsOpen, internalSetIsOpen] = createSignal(false);
	let returnFocusTo: Element | null = null;

	// Use external state if provided, otherwise use internal state
	const isOpen = () => (props.isOpen ?? internalIsOpen)();
	const setIsOpen = (v: boolean) => (props.setIsOpen ?? internalSetIsOpen)(v);

	// An inert page keeps the keyboard and screen readers inside the modal.
	createEffect(() => {
		if (!isOpen()) return;
		// The modal takes the focus when it mounts, which is after this.
		returnFocusTo = document.activeElement;
		const app = document.getElementById("app");
		openModals += 1;
		app?.setAttribute("inert", "");
		onCleanup(() => {
			openModals -= 1;
			if (openModals === 0) app?.removeAttribute("inert");
		});
	});

	return (
		<>
			{props.renderTrigger(setIsOpen)}
			<Presence
				when={isOpen()}
				kind="dialog"
				portal
				onExited={() => {
					// Not any sooner, or a second Enter would land on the trigger and reopen the modal.
					if (returnFocusTo instanceof HTMLElement) returnFocusTo.focus();
				}}
			>
				<div
					onClick={(e) => {
						e.stopPropagation();
						setIsOpen(false);
					}}
					onKeyDown={(e) => {
						// The modal may belong to a clickable row, which has its own keys.
						e.stopPropagation();
						if (e.key === "Escape" && !e.defaultPrevented) setIsOpen(false);
					}}
					class="w-full min-h-screen fixed top-0 left-0 bg-black/50 flex justify-center items-center z-50 backdrop-blur-sm"
				>
					{props.renderModalContent(setIsOpen)}
				</div>
			</Presence>
		</>
	);
};

export { ModalContainer };
export default Modal;
