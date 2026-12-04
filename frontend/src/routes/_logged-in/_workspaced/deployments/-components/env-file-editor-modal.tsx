import { FiCommand, FiCornerDownLeft } from "solid-icons/fi";
import { Accessor, createEffect, createMemo, createSignal, For, on, Setter, Show } from "solid-js";
import { EnvironmentVariableValue } from "~/bindings";
import {
	Alert,
	Button,
	ButtonVariant,
	CodeEditor,
	type CodeEditorCompletions,
	type CodeEditorHandle,
	Modal,
	ModalContainer,
	useToast,
} from "~/components";
import { ENV_FILE_MAX_BYTES, mergeEnvText, parseEnvFile, secretRef, serializeEnvFile } from "./env-file";

interface EnvFileEditorModalProps {
	isOpen: Accessor<boolean>;
	setIsOpen: Setter<boolean>;
	/** The variables the file opens with. */
	vars: Accessor<Record<string, EnvironmentVariableValue>>;
	/** A .env file just uploaded. It's merged into the variables when this opens. */
	upload: Accessor<string | null>;
	/** The workspace's secrets, which a `<secret:ID>` value can point at. */
	secrets: Accessor<Array<{ id: string; name: string }>>;
	/** Fires with every variable in the file. They replace the deployment's. */
	onSave: (vars: Record<string, EnvironmentVariableValue>) => void;
}

/**
 * Edits the deployment's variables as one .env file.
 *
 * - Saving replaces them: a line removed from the file is a variable removed.
 * - A secret-backed one shows as `KEY=<secret:name>`. Giving it a value of its
 *   own turns it into a plain string.
 * - An uploaded file arrives merged into the variables. A file opened or
 *   dropped here replaces the text instead. Either way, undo brings it back.
 */
const EnvFileEditorModal = (props: EnvFileEditorModalProps) => {
	const toast = useToast();
	const [text, setText] = createSignal("");
	const [editor, setEditor] = createSignal<CodeEditorHandle>();
	const [isDragging, setIsDragging] = createSignal(false);
	let fileInputRef: HTMLInputElement | undefined;

	const secretNames = createMemo(() => new Map(props.secrets().map((secret) => [secret.id, secret.name])));

	// What a `<secret:…>` may point at. The secrets the deployment already uses
	// count even if they aren't in the loaded list, so their lines stay valid;
	// with no name known, those are written by id.
	const fileSecrets = createMemo(() => ({
		ids: new Set([
			...secretNames().keys(),
			...Object.values(props.vars()).flatMap((value) => (typeof value === "string" ? [] : [value.fromSecret])),
		]),
		idByName: new Map(props.secrets().map((secret) => [secret.name.toLowerCase(), secret.id])),
	}));

	// Start from the current variables every time it opens. The modal only
	// renders in the browser, so `window` is there.
	createEffect(
		on(
			() => props.isOpen(),
			(open) => {
				if (!open) return;
				setEditor(undefined);
				setText(
					serializeEnvFile(props.vars(), (secretId) => ({
						name: secretNames().get(secretId),
						url: `${window.location.origin}/secrets/${secretId}`,
					}))
				);
			}
		)
	);

	// An upload is merged in as an edit once the editor is up, so undo goes
	// back to the variables as they were.
	const onEditorReady = (handle: CodeEditorHandle) => {
		setEditor(handle);
		const upload = props.upload();
		if (upload !== null) handle.replaceAll(mergeEnvText(text(), upload));
	};

	const parsed = createMemo(() => parseEnvFile(text(), fileSecrets()));

	/**
	 * Suggests secrets inside a `<secret:…` value, and the deployment's keys at
	 * the start of a line. Keys already set in the file aren't offered again.
	 */
	const completions = (line: string, column: number): CodeEditorCompletions | undefined => {
		const before = line.slice(0, column);
		const after = line.slice(column);

		// `KEY=<…` up to the cursor. Picking one also replaces the rest of the
		// reference after the cursor, up to its `>`.
		const reference = /^(\s*(?:export\s+)?[^\s=#]+\s*=\s*)<[^>]*$/.exec(before);
		if (reference) {
			const rest = /^[^>#]*>/.exec(after)?.[0] ?? "";
			return {
				start: reference[1].length,
				end: column + rest.length,
				items: props.secrets().map((secret) => {
					const text = secretRef(secret.name, secret.id);
					return {
						label: secret.name,
						insertText: text,
						filterText: text,
						detail: secret.id,
						kind: "reference",
					};
				}),
			};
		}

		// A key being typed at the start of a line. `=` is added unless it's there.
		const key = /^(\s*(?:export\s+)?)([^\s=#]*)$/.exec(before);
		if (key) {
			const rest = /^[^\s=#]*/.exec(after)?.[0] ?? "";
			const hasEquals = after.slice(rest.length).trimStart().startsWith("=");
			const used = new Set(Object.keys(parsed().vars));
			return {
				start: key[1].length,
				end: column + rest.length,
				items: Object.keys(props.vars())
					.filter((name) => !used.has(name))
					.map((name) => ({
						label: name,
						insertText: hasEquals ? name : `${name}=`,
						detail: "On this deployment",
						kind: "variable",
					})),
			};
		}

		return undefined;
	};

	// Tints each line that reads from a secret, with a key in the gutter.
	const secretLineDecorations = () =>
		parsed().secretLines.map(({ line, secretId }) => {
			const name = secretNames().get(secretId);
			return {
				line,
				className: "env-secret-line",
				glyphClassName: "env-secret-glyph",
				hover: name ? `Value from the secret \`${name.replace(/`/g, "'")}\`` : "Value from a secret",
			};
		});

	// Replaces the text with a file opened or dropped here.
	const openFile = async (file: File) => {
		if (file.size > ENV_FILE_MAX_BYTES) {
			toast("The file is larger than 1 MB.", "error");
			return;
		}
		editor()?.replaceAll(await file.text());
	};

	// Listens in the capture phase, ahead of Monaco, and only for files: a
	// file dropped on Monaco would otherwise make the browser open it.
	const watchFileDrops = (zone: HTMLDivElement) => {
		const hasFiles = (e: DragEvent) => e.dataTransfer?.types.includes("Files") ?? false;
		zone.addEventListener(
			"dragover",
			(e) => {
				if (!hasFiles(e)) return;
				e.preventDefault();
				e.stopPropagation();
				setIsDragging(true);
			},
			true
		);
		zone.addEventListener(
			"dragleave",
			(e) => {
				if (!zone.contains(e.relatedTarget as Node | null)) setIsDragging(false);
			},
			true
		);
		zone.addEventListener(
			"drop",
			(e) => {
				if (!hasFiles(e)) return;
				e.preventDefault();
				e.stopPropagation();
				setIsDragging(false);
				const file = e.dataTransfer?.files?.[0];
				if (file) void openFile(file);
			},
			true
		);
	};

	const close = () => props.setIsOpen(false);

	// Monaco binds Cmd on macOS and Ctrl elsewhere; the hint follows suit.
	const isMac = () => /Mac|iPhone|iPad/.test(navigator.platform);

	const handleSave = () => {
		const { vars, errors } = parsed();
		if (errors.length > 0) return;
		props.onSave(vars);
		close();
	};

	return (
		<Modal
			isOpen={props.isOpen}
			setIsOpen={props.setIsOpen}
			closeOnOutsideClick={false}
			renderTrigger={() => <></>}
			renderModalContent={() => (
				<ModalContainer closeFn={close} width="min(800px, 100%)">
					<h2 class="text-lg text-primary font-semibold mb-1">Edit as a file</h2>
					<ul class="list-disc pl-5 mb-4 flex flex-col gap-0.5 text-sm text-white">
						<li>One KEY=value per line.</li>
						<li>
							Saving replaces the variables with exactly what's here, so removing a line removes that
							variable.
						</li>
						<li>&lt;secret:name&gt; or &lt;secret:ID&gt; reads the value from that secret.</li>
						<li>Give a secret's key a value of its own to store it as plain text instead.</li>
					</ul>

					<div
						ref={watchFileDrops}
						class={`rounded-xs ${isDragging() ? "outline-2 outline-dashed outline-primary" : ""}`}
					>
						<CodeEditor
							value={text}
							onChange={setText}
							language="dotenv"
							errors={() => parsed().errors}
							lineDecorations={secretLineDecorations}
							wordWrap
							autofocus
							onReady={onEditorReady}
							completions={completions}
							completionTriggers={["<", ":"]}
							height="min(420px, 50vh)"
							ariaLabel="Environment variables file"
							onSubmit={handleSave}
						/>
					</div>

					<input
						ref={fileInputRef}
						type="file"
						name="env-file-open"
						accept=".env,text/plain"
						class="hidden"
						onChange={(e) => {
							const file = e.currentTarget.files?.[0];
							e.currentTarget.value = "";
							if (file) void openFile(file);
						}}
					/>
					<p class="text-sm text-grey mt-2">
						Drop a .env file on the editor, or&nbsp;
						<button
							type="button"
							class="text-primary hover:underline cursor-pointer"
							disabled={!editor()}
							onClick={() => fileInputRef?.click()}
						>
							open one
						</button>
						, to replace what's here. Undo brings it back.
					</p>

					<Show when={parsed().errors.length > 0}>
						<div class="flex flex-col gap-0.5 mt-3 max-h-24 overflow-y-auto">
							<For each={parsed().errors}>
								{(error) => <Alert type="error" message={`Line ${error.line}: ${error.message}`} />}
							</For>
						</div>
					</Show>

					<div class="flex justify-between gap-3 mt-6">
						<Button type="button" variant={ButtonVariant.Plain} onClick={close} class="cursor-pointer">
							Discard
						</Button>
						<Button
							type="button"
							variant={ButtonVariant.Contained}
							disabled={parsed().errors.length > 0}
							onClick={handleSave}
							class="gap-2 cursor-pointer"
						>
							Save
							{/* Hidden from screen readers, so the button's name stays "Save". */}
							<kbd
								aria-hidden="true"
								class="flex items-center gap-0.5 px-1 py-0.5 border border-current rounded-xs font-log text-xs opacity-70"
							>
								<Show when={isMac()} fallback={<span>Ctrl</span>}>
									<FiCommand size={12} />
								</Show>
								<FiCornerDownLeft size={12} />
							</kbd>
						</Button>
					</div>
				</ModalContainer>
			)}
		/>
	);
};

export default EnvFileEditorModal;
