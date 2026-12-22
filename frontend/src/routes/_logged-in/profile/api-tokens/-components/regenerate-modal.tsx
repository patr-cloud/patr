import { Accessor, createSignal, JSX, Setter } from "solid-js";
import { Button, ButtonVariant, Input, InputType, Modal, ModalContainer } from "~/components";
import { Color } from "~/utils/color";

const RegenerateModal = (props: {
	onClickRegenerate: (e: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
	resourceName: string;
	title: string;
	isOpen: Accessor<boolean>;
	setIsOpen: Setter<boolean>;
	message?: string;
	isLoading?: boolean;
	renderTrigger?: (open: (value: boolean) => void) => JSX.Element;
}) => {
	const [resourceNameInput, setResourceNameInput] = createSignal("");
	const [internalIsOpen, internalSetIsOpen] = createSignal(false);

	// Use external state if provided, otherwise use internal state
	const isOpen = () => (props.isOpen ?? internalIsOpen)();
	return (
		<Modal
			isOpen={isOpen}
			setIsOpen={(v) => (props.setIsOpen ?? internalSetIsOpen)(v)}
			renderModalContent={(close) => (
				<ModalContainer closeFn={() => close(false)} class="w-full max-w-200">
					<form class="w-full">
						<h2 class="text-md text-primary font-semibold mb-4">{props.title}</h2>
						<p class="mb-4 text-sm text-white">
							{props.message ?? "This action will invalidate the old token and generate a new one."} To
							confirm, type &nbsp;
							<b>"{props.resourceName}"</b> below.
						</p>

						<Input
							type={InputType.Text}
							styleVariant="medium"
							class="mb-3"
							value={resourceNameInput()}
							onInput={(e) => setResourceNameInput((e.target as HTMLInputElement).value)}
						/>
						<div class="flex w-full justify-end items-center">
							<Button
								variant={ButtonVariant.Contained}
								type="submit"
								onClick={props.onClickRegenerate}
								disabled={!props.resourceName || resourceNameInput() !== props.resourceName}
								loading={props.isLoading}
								loadingContent={() => <span>Regenerating...</span>}
							>
								REGENERATE
							</Button>
						</div>
					</form>
				</ModalContainer>
			)}
			renderTrigger={(open) =>
				props.renderTrigger ? (
					props.renderTrigger(open)
				) : (
					<Button onClick={() => open(true)} variant={ButtonVariant.Outlined} color={Color.Error}>
						REGENERATE
					</Button>
				)
			}
		/>
	);
};

export default RegenerateModal;
