import { FiPlus, FiTrash } from "solid-icons/fi";
import { createEffect, createMemo, createSignal, createUniqueId, For, Show, untrack } from "solid-js";
import { VolumeConfig } from "~/bindings";
import {
	Button,
	ButtonVariant,
	Collapse,
	FieldError,
	IconButton,
	Input,
	Label,
	InputType,
	MotionList,
} from "~/components";
import { Color } from "~/utils/color";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

const MAX_PATH_LENGTH = 4096;

interface VolumeMountProps {
	/** Current volumes: mount path → per-volume config (empty today). */
	value: MaybeAccessor<Record<string, VolumeConfig>>;
	/** Fires when the committed map changes. */
	onChange: (next: Record<string, VolumeConfig>) => void;
	/** Fires whenever the validity of the rows changes. Parents gate submit on this. */
	onValidityChange?: (valid: boolean) => void;
	/** Config mount paths on the same deployment — a volume can't share a path with one. */
	configMountPaths?: MaybeAccessor<string[]>;
	/**
	 * Whether to give the section a left gutter with its name. Off on the
	 * Configuration tab, where a heading above names the section and the rows
	 * run the full width.
	 */
	showLabel?: MaybeAccessor<boolean>;
	/** Disables all inputs. */
	disabled?: MaybeAccessor<boolean>;
}

type Row = { id: string; path: string };

/**
 * Mirrors the server's `deployment_volume` path CHECK: absolute, `/`-separated
 * non-empty segments, no trailing slash, no `.` or `..` segments.
 */
const pathError = (path: string): string | undefined => {
	if (path === "") return "Path required";
	if (!path.startsWith("/")) return "Must be an absolute path";
	if (path === "/") return "Cannot be the filesystem root";
	if (path.endsWith("/")) return "Must not end with a slash";
	if (path.length > MAX_PATH_LENGTH) return "Path is too long";
	for (const segment of path.split("/").slice(1)) {
		if (segment === "") return "Must not contain empty path segments";
		if (segment === "." || segment === "..") return "Must not contain . or .. segments";
	}
	return undefined;
};

/**
 * The rows for `paths`. A path that is already in `shown` keeps its row's ID, so
 * only rows that really come or go animate and a focused field keeps its focus.
 */
const seedRows = (paths: string[], shown: Row[]): Row[] =>
	paths.map((path) => ({ id: shown.find((row) => row.path === path)?.id ?? createUniqueId(), path }));

const VolumeMount = (props: VolumeMountProps) => {
	const initial = untrack(() => Object.keys(get(props.value) ?? {}));
	const [rows, setRows] = createSignal<Row[]>(seedRows(initial, []));
	const [draftPath, setDraftPath] = createSignal<string>("");
	const [error, setError] = createSignal<string | null>(null);

	const showLabel = () => get(props.showLabel) ?? true;

	const committedMap = (): Record<string, VolumeConfig> => {
		const out: Record<string, VolumeConfig> = {};
		for (const row of rows()) {
			if (rowError(row) !== undefined) continue;
			out[row.path] = {};
		}
		return out;
	};

	// Re-seed from props.value whenever the incoming map *itself* changes (e.g.
	// the parent refetches after a save). This effect must not read our own
	// committed state — doing so would make it re-run on every keystroke and
	// clobber the user's edits.
	let lastSeeded = initial;
	createEffect(() => {
		const incoming = Object.keys(get(props.value) ?? {});
		const same = incoming.length === lastSeeded.length && incoming.every((path, i) => path === lastSeeded[i]);
		if (same) return;
		lastSeeded = incoming;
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

	// Compared by content, not identity: the parent can derive these from the
	// same state our `onChange` writes to, and a fresh Set on every write would
	// re-run the emit effect below forever.
	const configMountPaths = createMemo(() => new Set(get(props.configMountPaths) ?? []), undefined, {
		equals: (prev, next) => prev.size === next.size && [...next].every((path) => prev.has(path)),
	});

	const rowError = (row: Row): string | undefined => {
		const err = pathError(row.path);
		if (err) return err;
		if ((pathCounts().get(row.path) ?? 0) > 1) return "Duplicate path";
		if (configMountPaths().has(row.path)) return "A config file is already mounted at this path";
		return undefined;
	};

	const hasAnyError = createMemo(() => rows().some((r) => rowError(r) !== undefined));

	// Emit committed map + validity whenever rows change.
	createEffect(() => {
		props.onChange(committedMap());
		props.onValidityChange?.(!hasAnyError());
	});

	const addDraft = () => {
		const path = draftPath().trim();
		const err = pathError(path);
		if (err) {
			setError(err);
			return;
		}
		if (pathCounts().get(path) ?? 0) {
			setError(`A volume at "${path}" already exists.`);
			return;
		}
		setRows((prev) => [...prev, { id: createUniqueId(), path }]);
		setDraftPath("");
		setError(null);
	};

	const updateRowPath = (id: string, path: string) => {
		setRows((prev) => prev.map((r) => (r.id === id ? { ...r, path } : r)));
	};

	const removeRow = (id: string) => {
		setRows((prev) => prev.filter((r) => r.id !== id));
	};

	return (
		<div class="flex flex-col gap-0 w-full">
			<Show when={!get(props.disabled)}>
				{/* Top-aligned, with the error inside the input column: the label
				    is taller than the input, so hanging the error off the row would
				    leave it closer to the next row than to the input it belongs to. */}
				<div class="flex gap-8 items-start w-full">
					<Show when={showLabel()}>
						<Label
							parentClass="flex-2"
							label="Volumes"
							comments="Directories kept across restarts and stops. Single replica only."
						/>
					</Show>
					<div class="flex-10 w-full">
						<section class="flex items-center gap-4 w-full">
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
								class="flex-12"
								id="deployment-volume-path"
								name="deployment-volume-path"
								placeholder="Mount path (e.g. /data)"
							/>

							<Button
								type="button"
								variant={ButtonVariant.Contained}
								class="flex-1"
								aria-label="Add volume"
								onClick={(e) => {
									e.preventDefault();
									addDraft();
								}}
							>
								<FiPlus size={16} />
							</Button>
						</section>

						<FieldError message={error()} for="deployment-volume-path" />
					</div>
				</div>
			</Show>

			<Show when={showLabel() && get(props.disabled) && rows().length > 0}>
				<div class="flex gap-8 items-center w-full">
					<Label parentClass="flex-2" label="Volumes" />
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
												id={`deployment-volume-path-${id}`}
												class={`flex-12 ${err() ? "border-error!" : ""}`}
												disabled={get(props.disabled)}
												type={InputType.Text}
												name="deployment-volume-path"
												placeholder="Mount path"
												value={row().path}
												onInput={(e) => updateRowPath(id, e.currentTarget.value)}
											/>

											{/* As wide as the Add button above, so the columns line up. */}
											<div class="flex-1 min-w-13 px-4.5 flex justify-center">
												<Show when={!get(props.disabled)}>
													<IconButton
														label="Remove volume"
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
											<FieldError message={err()} for={`deployment-volume-path-${id}`} />
										</div>
									</div>
								</div>
							</div>
						);
					}}
				</For>
			</MotionList>

			<Show when={!get(props.disabled)}>
				<Collapse when={rows().length > 0}>
					<div class="flex gap-8 w-full pt-2">
						<Show when={showLabel()}>
							<div class="flex-2" />
						</Show>
						<small class="flex-10 text-xxs text-grey">
							Volumes are kept while the deployment is stopped and deleted with it. Moving it to another
							runner deletes them from the old runner; the data isn't copied over. Removing a path keeps
							its volume, and re-adding the path restores it.
						</small>
					</div>
				</Collapse>
			</Show>
		</div>
	);
};

export default VolumeMount;
