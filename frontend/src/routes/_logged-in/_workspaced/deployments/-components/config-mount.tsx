import { FiPlus, FiTrash } from "solid-icons/fi";
import { createEffect, createMemo, createSignal, createUniqueId, For, Show, untrack } from "solid-js";
import { Base64String } from "~/bindings";
import {
	Button,
	ButtonVariant,
	FieldError,
	FileInput,
	IconButton,
	Input,
	Label,
	InputType,
	MotionList,
} from "~/components";
import { Color } from "~/utils/color";
import { convertFileToBase64, get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

const MAX_SIZE_BYTES = 1 * 1024 * 1024; // 1 MB

interface ConfigMountProps {
	/** Current config mounts: path → base64-encoded file contents. */
	value: MaybeAccessor<Record<string, Base64String>>;
	/** Fires when the committed map changes. */
	onChange: (next: Record<string, Base64String>) => void;
	/** Fires whenever the validity of the rows changes. Parents gate submit on this. */
	onValidityChange?: (valid: boolean) => void;
	/**
	 * Whether to give the section a left gutter with its name. Off on the
	 * Configuration tab, where a heading above names the section and the rows
	 * run the full width.
	 */
	showLabel?: MaybeAccessor<boolean>;
	/** Disables all inputs. */
	disabled?: MaybeAccessor<boolean>;
}

type Row = { id: string; path: string; content: Base64String; fileLabel: string };

/**
 * The rows for `incoming`. A path that is already in `shown` keeps its row's ID, so
 * only rows that really come or go animate and a focused field keeps its focus.
 */
const seedRows = (incoming: Record<string, Base64String>, shown: Row[]): Row[] =>
	Object.entries(incoming).map(([path, content]) => ({
		id: shown.find((row) => row.path === path)?.id ?? createUniqueId(),
		path,
		content,
		fileLabel: "",
	}));

const ConfigMount = (props: ConfigMountProps) => {
	const initial = untrack(() => ({ ...get(props.value) }));
	const [rows, setRows] = createSignal<Row[]>(seedRows(initial, []));
	const [draftPath, setDraftPath] = createSignal<string>("");
	const [draftContent, setDraftContent] = createSignal<Base64String | null>(null);
	const [draftFileLabel, setDraftFileLabel] = createSignal<string>("");
	const [error, setError] = createSignal<string | null>(null);

	const showLabel = () => get(props.showLabel) ?? true;

	const committedMap = (): Record<string, Base64String> => {
		const out: Record<string, Base64String> = {};
		const counts = new Map<string, number>();
		for (const row of rows()) {
			if (row.path === "") continue;
			counts.set(row.path, (counts.get(row.path) ?? 0) + 1);
		}
		for (const row of rows()) {
			if (row.path === "") continue;
			if ((counts.get(row.path) ?? 0) > 1) continue;
			out[row.path] = row.content;
		}
		return out;
	};

	// Re-seed from props.value whenever the incoming map *itself* changes (e.g.
	// the parent refetches after a save). This effect must not read our own
	// committed state — doing so would make it re-run on every keystroke and
	// clobber the user's edits.
	let lastSeeded: Record<string, Base64String> = initial;
	createEffect(() => {
		const incoming = get(props.value) ?? {};
		const incomingKeys = Object.keys(incoming);
		const same =
			incomingKeys.length === Object.keys(lastSeeded).length &&
			incomingKeys.every((k) => incoming[k] === lastSeeded[k]);
		if (same) return;
		lastSeeded = { ...incoming };
		setRows((prev) => seedRows(incoming, prev));
	});

	const pathCounts = createMemo(() => {
		const counts = new Map<string, number>();
		for (const row of rows()) {
			if (row.path === "") continue;
			counts.set(row.path, (counts.get(row.path) ?? 0) + 1);
		}
		return counts;
	});

	const rowError = (row: Row): string | undefined => {
		if (row.path === "") return "Path required";
		if ((pathCounts().get(row.path) ?? 0) > 1) return "Duplicate path";
		return undefined;
	};

	const hasAnyError = createMemo(() => rows().some((r) => rowError(r) !== undefined));

	// Emit committed map + validity whenever rows change.
	createEffect(() => {
		props.onChange(committedMap());
		props.onValidityChange?.(!hasAnyError());
	});

	const handleDraftFileChange = async (e: Event & { currentTarget: HTMLInputElement }) => {
		const file = e.currentTarget.files?.[0];
		if (!file) return;
		if (file.size > MAX_SIZE_BYTES) {
			setError("File size exceeds the maximum limit of 1 MB.");
			return;
		}
		setError(null);
		const b64 = await convertFileToBase64(file);
		setDraftContent(b64);
		setDraftFileLabel(file.name);
	};

	const addDraft = () => {
		const path = draftPath().trim();
		const content = draftContent();
		if (!path || !content) {
			setError("Please provide both a file path and a file.");
			return;
		}
		if (pathCounts().get(path) ?? 0) {
			setError(`A mount with path "${path}" already exists.`);
			return;
		}
		setRows((prev) => [...prev, { id: createUniqueId(), path, content, fileLabel: draftFileLabel() }]);
		setDraftPath("");
		setDraftContent(null);
		setDraftFileLabel("");
		setError(null);
	};

	const updateRowPath = (id: string, path: string) => {
		setRows((prev) => prev.map((r) => (r.id === id ? { ...r, path } : r)));
	};

	const replaceRowFile = async (id: string, e: Event & { currentTarget: HTMLInputElement }) => {
		const file = e.currentTarget.files?.[0];
		if (!file) return;
		if (file.size > MAX_SIZE_BYTES) {
			setError("File size exceeds the maximum limit of 1 MB.");
			return;
		}
		setError(null);
		const b64 = await convertFileToBase64(file);
		setRows((prev) => prev.map((r) => (r.id === id ? { ...r, content: b64, fileLabel: file.name } : r)));
	};

	const removeRow = (id: string) => {
		setRows((prev) => prev.filter((r) => r.id !== id));
	};

	return (
		<div class="flex flex-col gap-0 w-full">
			<Show when={!get(props.disabled)}>
				<div class="flex gap-8 items-center w-full">
					<Show when={showLabel()}>
						<Label parentClass="flex-2" label="Config File" />
					</Show>
					<section class="flex-10 flex items-center gap-4 w-full">
						<Input
							type={InputType.Text}
							value={draftPath()}
							onInput={(e) => setDraftPath(e.currentTarget.value)}
							onKeyDown={(e) => {
								if (e.key === "Enter") {
									e.preventDefault();
									addDraft();
								}
							}}
							class="flex-5"
							id="deployment-config-filename"
							name="deployment-config-filename"
							placeholder="Mount path (e.g. /etc/my.conf)"
						/>
						<FileInput
							id="deployment-config"
							name="deployment-config"
							onChange={handleDraftFileChange}
							class="flex-7"
							fileName={draftFileLabel()}
							placeholder="Select Config File"
						/>

						<Button
							type="button"
							variant={ButtonVariant.Contained}
							class="flex-1"
							aria-label="Add config file"
							onClick={(e) => {
								e.preventDefault();
								addDraft();
							}}
						>
							<FiPlus size={16} />
						</Button>
					</section>
				</div>

				<div class="flex gap-8 w-full">
					<Show when={showLabel()}>
						<div class="flex-2" />
					</Show>
					<div class="flex-10">
						<FieldError message={error()} for="deployment-config-filename" />
					</div>
				</div>
			</Show>

			<Show when={showLabel() && get(props.disabled) && rows().length > 0}>
				<div class="flex gap-8 items-center w-full">
					<Label parentClass="flex-2" label="Config File" />
					<div class="flex-10" />
				</div>
			</Show>

			<MotionList>
				<For each={rows().map((r) => r.id)}>
					{(id) => {
						// A removed row keeps its last contents while it closes.
						const row = createMemo<Row>((last) => rows().find((r) => r.id === id) ?? last!);
						const err = () => rowError(row());
						return (
							<div class="motion-collapse">
								<div>
									<div class="flex gap-8 items-center w-full pt-3">
										<Show when={showLabel()}>
											<div class="flex-2" />
										</Show>
										<section class="flex-10 flex items-center gap-4 w-full">
											<Input
												id={`deployment-config-filename-${id}`}
												class={`flex-5 ${err() ? "border-error!" : ""}`}
												disabled={get(props.disabled)}
												type={InputType.Text}
												name="deployment-config-filename"
												placeholder="Mount path"
												value={row().path}
												onInput={(e) => updateRowPath(id, e.currentTarget.value)}
											/>
											<Show
												when={!get(props.disabled)}
												fallback={
													<Input
														type={InputType.Text}
														value={row().fileLabel || "File uploaded"}
														class="flex-7"
														disabled
													/>
												}
											>
												<FileInput
													name="deployment-config"
													onChange={(e) => replaceRowFile(id, e)}
													class="flex-7"
													fileName={row().fileLabel}
													placeholder="File uploaded"
												/>
											</Show>

											{/* As wide as the Add button above, so the columns line up. */}
											<div class="flex-1 min-w-13 px-4.5 flex justify-center">
												<Show when={!get(props.disabled)}>
													<IconButton
														label="Remove config file"
														color={Color.Error}
														onClick={() => removeRow(id)}
													>
														<FiTrash size={16} />
													</IconButton>
												</Show>
											</div>
										</section>
									</div>
									<div class="flex gap-8 w-full">
										<Show when={showLabel()}>
											<div class="flex-2" />
										</Show>
										<div class="flex-10">
											<FieldError message={err()} for={`deployment-config-filename-${id}`} />
										</div>
									</div>
								</div>
							</div>
						);
					}}
				</For>
			</MotionList>
		</div>
	);
};

export default ConfigMount;
