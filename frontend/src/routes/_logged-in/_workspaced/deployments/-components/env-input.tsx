import { FiTrash2 } from "solid-icons/fi";
import {
	Accessor,
	createEffect,
	createMemo,
	createSignal,
	createUniqueId,
	For,
	JSX,
	on,
	Show,
	untrack,
} from "solid-js";
import { EnvironmentVariableValue } from "~/bindings";
import { Collapse, IconButton, Input, InputDropdown, InputType, Label, MotionList } from "~/components";
import { Color } from "~/utils/color";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";
import ValueTypeToggle, { type ValueType } from "./value-type-toggle";

interface EnvInputProps {
	/** Current environment variables (source of truth). */
	value: MaybeAccessor<Record<string, EnvironmentVariableValue>>;
	/** Fires whenever the committed (validated) map changes. */
	onChange: (next: Record<string, EnvironmentVariableValue>) => void;
	/** Fires whenever the validity of the rows changes. Parents use this to gate submit. */
	onValidityChange?: (valid: boolean) => void;
	/** Disables all inputs. */
	disabled?: MaybeAccessor<boolean>;
	/** Additional class for the root container. */
	class?: MaybeAccessor<string>;
	/**
	 * Label for the left gutter, matching the other fields on a form that has
	 * one. Omitted on the Configuration tab, where a heading already names the
	 * section and the rows run the full width.
	 */
	label?: MaybeAccessor<string>;
	/**
	 * Rendered at the end of each row, under the inputs and any validation
	 * error. Lets a parent annotate a row without this component knowing what
	 * the annotation means. Called once per row, so read the row where it's used.
	 */
	rowHint?: (row: Accessor<{ key: string; value: EnvironmentVariableValue }>) => JSX.Element;
	/** Secrets a row can point at. Passed in so this stays query-free. */
	secrets?: MaybeAccessor<Array<{ id: string; name: string }>>;
}

// Row value preserves the full EnvironmentVariableValue union so that
// `fromSecret` references coming from the server round-trip untouched unless
// the user actively replaces them.
//
// `mode` is which editor is showing, and is deliberately *not* the same thing
// as the shape of `value`: flipping the toggle swaps the editor without
// touching the value, so nothing is converted until the user picks a secret or
// types a literal.
type Row = { id: string; key: string; value: EnvironmentVariableValue; mode: ValueType };

const isSecretValue = (value: EnvironmentVariableValue): value is { fromSecret: string } =>
	typeof value === "object" && value !== null && "fromSecret" in value;

const valueIsEmpty = (value: EnvironmentVariableValue): boolean => typeof value === "string" && value === "";

// The runner turns each variable into `KEY=value`, so a key can't hold `=` or
// whitespace, and a value can't be blank. The API refuses both too.
const VALID_KEY = /^[^\s=\0]+$/;

const secretId = (value: EnvironmentVariableValue): string => (isSecretValue(value) ? value.fromSecret : "");

const modeOf = (value: EnvironmentVariableValue): ValueType => (isSecretValue(value) ? "secret" : "string");

// Stable string for comparing incoming vs last-seeded values (detects secret
// vs secret, secret vs string, etc.).
const valueKey = (value: EnvironmentVariableValue): string =>
	typeof value === "string" ? `s:${value}` : `r:${value.fromSecret}`;

const makeDraftRow = (): Row => ({ id: createUniqueId(), key: "", value: "", mode: "string" });

/**
 * The rows for `incoming`, with the blank draft row at the end. A variable that
 * is already in `shown` keeps its row's ID, and so does the draft row, so only
 * rows that really come or go animate and a focused field keeps its focus.
 */
const seedRows = (incoming: Record<string, EnvironmentVariableValue>, shown: Row[]): Row[] => {
	const draft = shown[shown.length - 1];
	const seeded: Row[] = Object.entries(incoming).map(([key, value]) => ({
		id: shown.find((row) => row !== draft && row.key === key)?.id ?? createUniqueId(),
		key,
		value,
		mode: modeOf(value),
	}));
	seeded.push(draft ? { ...makeDraftRow(), id: draft.id } : makeDraftRow());
	return seeded;
};

const EnvInput = (props: EnvInputProps) => {
	const initial = untrack(() => ({ ...get(props.value) }));
	const [rows, setRows] = createSignal<Row[]>(seedRows(initial, []));

	// Re-seed from props.value whenever the incoming map *itself* changes (e.g.
	// the parent refetches after a save). This effect must not read our own
	// committed state — doing so would make it re-run on every keystroke and
	// clobber the user's edits.
	let lastSeeded: Record<string, EnvironmentVariableValue> = initial;
	createEffect(() => {
		const incoming = get(props.value) ?? {};
		const incomingKeys = Object.keys(incoming);
		const same =
			incomingKeys.length === Object.keys(lastSeeded).length &&
			incomingKeys.every((k) => k in lastSeeded && valueKey(incoming[k]) === valueKey(lastSeeded[k]));
		if (same) return;
		lastSeeded = { ...incoming };
		setRows((prev) => seedRows(incoming, prev));
	});

	const keyCounts = createMemo(() => {
		const counts = new Map<string, number>();
		for (const row of rows()) {
			if (row.key === "") continue;
			counts.set(row.key, (counts.get(row.key) ?? 0) + 1);
		}
		return counts;
	});

	type RowErrors = { key?: string; value?: string };
	const rowError = (row: Row): RowErrors => {
		const errs: RowErrors = {};
		const keyEmpty = row.key === "";
		const isEmpty = valueIsEmpty(row.value);
		if (keyEmpty && isEmpty) return errs; // draft row
		if (keyEmpty) errs.key = "Key required";
		else if (!VALID_KEY.test(row.key)) errs.key = "Key can't contain spaces or =";
		// The editor showing has to match what would be saved: a row switched to
		// Secret still holds its plain value until a secret is picked, and saving
		// it would store that value as plaintext.
		if (row.mode !== modeOf(row.value)) errs.value = row.mode === "secret" ? "Pick a secret" : "Value required";
		else if (isEmpty) errs.value = "Value required";
		else if (typeof row.value === "string" && (row.value.trim() === "" || row.value.includes("\0")))
			errs.value = "Value can't be blank";
		if (!keyEmpty && (keyCounts().get(row.key) ?? 0) > 1) errs.key = "Duplicate key";
		return errs;
	};

	const hasAnyError = createMemo(() => rows().some((r) => Object.keys(rowError(r)).length > 0));

	// The blank draft row is how a variable gets added, so it's left out when nothing can be.
	const visibleRows = () =>
		get(props.disabled) ? rows().filter((r) => r.key !== "" || !valueIsEmpty(r.value)) : rows();

	const committedMap = (): Record<string, EnvironmentVariableValue> => {
		const out: Record<string, EnvironmentVariableValue> = {};
		const counts = keyCounts();
		for (const row of rows()) {
			if (row.key === "" || valueIsEmpty(row.value)) continue;
			if (row.mode !== modeOf(row.value)) continue;
			if ((counts.get(row.key) ?? 0) > 1) continue;
			out[row.key] = row.value;
		}
		return out;
	};

	// Emit committed map + validity on every row change.
	createEffect(() => {
		props.onChange(committedMap());
		props.onValidityChange?.(!hasAnyError());
	});

	const updateRow = (id: string, patch: Partial<Pick<Row, "key" | "value" | "mode">>) => {
		setRows((prev) => {
			const next = prev.map((r) => (r.id === id ? { ...r, ...patch } : r));
			// Ensure exactly one trailing empty draft row at the end.
			const last = next[next.length - 1];
			if (!last || last.key !== "" || !valueIsEmpty(last.value)) {
				next.push(makeDraftRow());
			}
			return next;
		});
	};

	const removeRow = (id: string) => {
		setRows((prev) => {
			const next = prev.filter((r) => r.id !== id);
			const last = next[next.length - 1];
			if (!last || last.key !== "" || !valueIsEmpty(last.value)) {
				next.push(makeDraftRow());
			}
			return next;
		});
	};

	const handleBlur = (id: string) => {
		setRows((prev) => {
			const row = prev.find((r) => r.id === id);
			if (!row) return prev;
			if (row.key !== "" || !valueIsEmpty(row.value)) return prev;
			// Row is empty on blur — remove it unless it's the sole trailing draft.
			if (prev.length === 1) return prev;
			if (prev[prev.length - 1].id === id) return prev; // keep trailing draft
			return prev.filter((r) => r.id !== id);
		});
	};

	return (
		<div class={`flex gap-8 items-start w-full ${get(props.class) ?? ""}`}>
			<Show when={get(props.label)}>{(label) => <Label parentClass="flex-2 mt-6" label={label()} />}</Show>
			<div class="flex flex-col flex-10 w-full">
				{/* Column headings, mirroring the row's columns below. */}
				<Show when={visibleRows().length > 0}>
					<div class="flex items-center gap-4 w-full min-h-9 text-sm text-grey">
						<span class="flex-5 ml-0.75">Key</span>
						<span class="flex-7 ml-0.75">Value</span>
						<div class="invisible flex" aria-hidden="true">
							<ValueTypeToggle value={() => "string"} onChange={() => {}} />
						</div>
						<div class="flex-1 min-w-7" />
					</div>
				</Show>

				{/* Keyed, so becoming editable starts a new list. The draft row would
				    otherwise open in on every load, as permissions arrive after the rows. */}
				<Show when={get(props.disabled) ? "readonly" : "editable"} keyed>
					<MotionList>
						<For each={visibleRows().map((r) => r.id)}>
							{(id) => {
								// A removed row keeps its last contents while it closes.
								const row = createMemo<Row>((last) => rows().find((r) => r.id === id) ?? last!);
								const mode = createMemo(() => row().mode);
								// Not on the first editor, or every field would fade in with the list.
								const editorFade = createMemo(on(mode, () => "animate-fade-in", { defer: true }));
								const errs = () => rowError(row());
								const keyErr = () => errs().key;
								const valueErr = () => errs().value;
								const displayValue = () =>
									typeof row().value === "string" ? (row().value as string) : "";
								const isDraftTrailing = () =>
									row().key === "" &&
									valueIsEmpty(row().value) &&
									rows()[rows().length - 1]?.id === id;

								return (
									<div
										class="motion-collapse"
										// Moving between a blank row's own fields isn't leaving it.
										onFocusOut={(e) => {
											if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
												handleBlur(id);
											}
										}}
									>
										<div>
											<div class="flex items-center gap-4 pt-1">
												<Input
													class={`flex-5 ${keyErr() ? "border-error!" : ""}`}
													disabled={get(props.disabled)}
													placeholder="Enter Env Name"
													type={InputType.Text}
													value={row().key}
													onInput={(e) => updateRow(id, { key: e.currentTarget.value })}
													onKeyDown={(e) => {
														if (e.key === "Enter") e.preventDefault();
													}}
												/>
												<Show
													when={mode() === "secret"}
													fallback={
														<Input
															class={`flex-7 ${editorFade() ?? ""} ${valueErr() ? "border-error!" : ""}`}
															disabled={get(props.disabled)}
															placeholder="Enter Env Value"
															type={InputType.Text}
															value={displayValue()}
															onInput={(e) =>
																updateRow(id, { value: e.currentTarget.value })
															}
															onKeyDown={(e) => {
																if (e.key === "Enter") e.preventDefault();
															}}
														/>
													}
												>
													<InputDropdown
														class={`flex-7 ${editorFade() ?? ""} ${valueErr() ? "border-error!" : ""}`}
														disabled={get(props.disabled)}
														placeholder="Select a secret"
														value={() => secretId(row().value) || undefined}
														options={(get(props.secrets) ?? []).map((secret) => ({
															value: secret.id,
															label: secret.name,
														}))}
														onSelect={(value) =>
															updateRow(id, { value: { fromSecret: value } })
														}
													/>
												</Show>

												<ValueTypeToggle
													value={mode}
													disabled={get(props.disabled)}
													onChange={(next) => updateRow(id, { mode: next })}
												/>

												<div class="flex-1 min-w-7 flex justify-center">
													<Show when={!get(props.disabled) && !isDraftTrailing()}>
														<IconButton
															label="Remove variable"
															color={Color.Error}
															onClick={() => removeRow(id)}
														>
															<FiTrash2 size={16} />
														</IconButton>
													</Show>
												</div>
											</div>

											<Collapse when={!!(keyErr() || valueErr())}>
												<div class="flex gap-4 pt-1 text-error text-sm">
													<span class="flex-5">{keyErr()}</span>
													<Show when={valueErr()}>
														<span class="flex-7">{valueErr()}</span>
													</Show>
													<div class="invisible flex" aria-hidden="true">
														<ValueTypeToggle value={() => "string"} onChange={() => {}} />
													</div>
													<div class="flex-1 min-w-7" />
												</div>
											</Collapse>

											{props.rowHint?.(row)}
										</div>
									</div>
								);
							}}
						</For>
					</MotionList>
				</Show>
			</div>
		</div>
	);
};

export default EnvInput;
