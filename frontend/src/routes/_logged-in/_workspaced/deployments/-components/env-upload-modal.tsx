import { FiUploadCloud } from "solid-icons/fi";
import { Accessor, createSignal, Setter } from "solid-js";
import { Button, ButtonVariant, Modal, ModalContainer, useToast } from "~/components";
import { ENV_FILE_MAX_BYTES } from "./env-file";

interface EnvUploadModalProps {
	isOpen: Accessor<boolean>;
	setIsOpen: Setter<boolean>;
	/** Fires with the picked file's text, once the modal has closed. */
	onFile: (text: string) => void;
}

/**
 * Picks a .env file to upload. Reviewing it happens in the file editor, which
 * opens with the file merged into the existing variables.
 */
const EnvUploadModal = (props: EnvUploadModalProps) => {
	const toast = useToast();
	const [isDragging, setIsDragging] = createSignal(false);
	let fileInputRef: HTMLInputElement | undefined;

	const close = () => {
		setIsDragging(false);
		if (fileInputRef) fileInputRef.value = "";
		props.setIsOpen(false);
	};

	const ingestFile = async (file: File) => {
		if (file.size > ENV_FILE_MAX_BYTES) {
			toast("The file is larger than 1 MB.", "error");
			return;
		}
		const text = await file.text();
		close();
		props.onFile(text);
	};

	const onFileChange = async (e: Event & { currentTarget: HTMLInputElement }) => {
		const file = e.currentTarget.files?.[0];
		if (!file) return;
		await ingestFile(file);
	};

	const onDrop = async (e: DragEvent) => {
		e.preventDefault();
		setIsDragging(false);
		const file = e.dataTransfer?.files?.[0];
		if (!file) return;
		await ingestFile(file);
	};

	return (
		<Modal
			isOpen={props.isOpen}
			setIsOpen={props.setIsOpen}
			renderTrigger={() => <></>}
			renderModalContent={() => (
				<ModalContainer closeFn={close} width="min(640px, 100%)">
					<h2 class="text-lg text-primary font-semibold mb-1">Upload .env file</h2>
					<p class="text-sm text-white mb-4">
						It opens in the file editor, added to your variables, for you to review before saving.
					</p>

					<input
						ref={fileInputRef}
						type="file"
						name="env-file"
						accept=".env,text/plain"
						class="hidden"
						onChange={onFileChange}
					/>
					<div
						role="button"
						tabindex="0"
						onClick={() => fileInputRef?.click()}
						onKeyDown={(e) => {
							if (e.key === "Enter" || e.key === " ") {
								e.preventDefault();
								fileInputRef?.click();
							}
						}}
						onDragOver={(e) => {
							e.preventDefault();
							setIsDragging(true);
						}}
						onDragLeave={() => setIsDragging(false)}
						onDrop={onDrop}
						class={`flex flex-col items-center justify-center gap-3 px-6 py-10 border-2 border-dashed rounded-md cursor-pointer transition-colors ${
							isDragging()
								? "border-primary bg-primary/8"
								: "border-primary/30 hover:border-primary/60 hover:bg-primary/4"
						}`}
					>
						<FiUploadCloud size={40} class="text-white" />
						<div class="text-center">
							<p class="text-base font-medium text-white">Drag a .env file here</p>
							<p class="text-sm text-white/70 mt-1">
								or <span class="underline">click to browse</span>
							</p>
						</div>
					</div>

					<div class="flex justify-start mt-6">
						<Button type="button" variant={ButtonVariant.Plain} onClick={close} class="cursor-pointer">
							Cancel
						</Button>
					</div>
				</ModalContainer>
			)}
		/>
	);
};

export default EnvUploadModal;
