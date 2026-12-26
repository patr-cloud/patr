import { Accessor, createMemo, createSignal, For, JSX, Show, Suspense } from "solid-js";
import Button from "~/components/button";
import Input from "~/components/input";
import InputDropdown, { InputDropdownOption } from "~/components/input-dropdown";
import ScopePicker from "~/components/binding-rows/scope-picker";
import BindingRow, { BINDING_GRID } from "~/components/binding-rows/row";
import Collapse from "~/components/motion/collapse";
import MotionList from "~/components/motion/motion-list";
import { createDraft } from "~/hooks";
import { useResourcesInfoQuery } from "~/hooks/fetch";
import { ButtonVariant } from "~/utils/color";
import { Scope } from "~/utils/scope";

/** One binding: who or what is granted, and where it applies. */
export interface Binding {
	subjectId: string;
	scope: Scope;
}

/** A stable string form of a binding list, so two lists compare equal regardless of order. */
const canonicalBindings = (bindings: Binding[]) =>
	JSON.stringify(
		bindings
			.map((binding) => [
				binding.subjectId,
				binding.scope.scopeType === "workspace" ? "workspace" : [...binding.scope.resources].sort(),
			])
			.sort(([a], [b]) => String(a).localeCompare(String(b)))
	);

/** A draft of a saved binding list, for pages that save it with one button. See [createDraft]. */
export const createBindingsDraft = (saved: Accessor<Binding[]>, key: Accessor<string>) =>
	createDraft({
		saved,
		key,
		initial: [],
		isSame: (a, b) => canonicalBindings(a) === canonicalBindings(b),
	});

interface BindingRowsProps {
	workspaceId: string;
	bindings: Binding[];
	/** Called with the complete next list on every edit. */
	onChange: (next: Binding[]) => void;
	/**
	 * What a binding grants. Members and invites pick the role, with the actor
	 * fixed; a role's users tab picks the user, with the role fixed.
	 */
	subjectOptions: InputDropdownOption[];
	subjectPlaceholder: string;
	/** Names a subject, for subjects `subjectOptions` may not hold yet (paged lists). */
	subjectLabel?: (subjectId: string) => string;
	/** For paged `subjectOptions`: loads the next page, near the dropdown's bottom. */
	onLoadMoreSubjects?: () => void;
	isLoadingMoreSubjects?: () => boolean;
	/** For paged `subjectOptions`: searches on the server with the typed text. */
	onSearchSubjects?: (text: string) => void;
	/**
	 * The role whose permissions bound a binding's resource types, given its
	 * subject. Identity on the member screens (the subject *is* the role); the
	 * fixed role on a role's users tab.
	 */
	scopeRoleId: (subjectId: string) => string;
	addLabel?: string;
	emptyText?: string;
	/** Hides the add row and the row actions. */
	readOnly?: boolean;
	/** Rendered under the box — e.g. a link off to create a new role. */
	footer?: () => JSX.Element;
}

/**
 * Edits a list of bindings like the API token editor: an add row on top, and a
 * table of bindings below, editable one row at a time. Every change goes
 * through `onChange`; saving is the page's job.
 *
 * A subject already bound is not offered again: two bindings for the same role
 * would be two grants the backend merges anyway, and a scope already takes a
 * set of resources.
 */
const BindingRows = (props: BindingRowsProps) => {
	const [newSubjectId, setNewSubjectId] = createSignal<string>();
	const [newScope, setNewScope] = createSignal<Scope>({ scopeType: "workspace" });

	const subjectLabels = createMemo(() => new Map(props.subjectOptions.map((o) => [o.value, o.label])));
	const subjectLabel = (subjectId: string) =>
		props.subjectLabel?.(subjectId) ?? subjectLabels().get(subjectId) ?? subjectId;

	const subjectIds = createMemo(() => props.bindings.map((binding) => binding.subjectId));

	/** The subjects not bound by any row other than the one for `own`. */
	const freeSubjects = (own?: string) => {
		const taken = new Set(subjectIds().filter((subjectId) => subjectId !== own));
		const free = props.subjectOptions.filter((option) => !taken.has(option.value));
		// A paged list may not hold the row's own subject yet; its editor still has to show it.
		if (own === undefined || free.some((option) => option.value === own)) return free;
		return [{ label: subjectLabel(own), value: own }, ...free];
	};

	// Resolve scoped resource ids to names for the table, in one lookup.
	const resourceIds = createMemo(() => [
		...new Set(
			props.bindings.flatMap((binding) =>
				binding.scope.scopeType === "resources" ? binding.scope.resources : []
			)
		),
	]);
	const resourcesInfoQuery = useResourcesInfoQuery(
		() => resourceIds(),
		() => props.workspaceId
	);
	const resourceName = (resourceId: string) => {
		// Checked through status first so a cold lookup doesn't suspend the table.
		if (!resourcesInfoQuery.isSuccess || resourcesInfoQuery.isPlaceholderData) return "…";
		return resourcesInfoQuery.data?.get(resourceId)?.name || "Unknown resource";
	};

	// Another subject can reach other resource types, so its scope starts over.
	const selectNewSubject = (subjectId: string) => {
		setNewSubjectId(subjectId);
		setNewScope({ scopeType: "workspace" });
	};

	const canAdd = () => {
		const scope = newScope();
		return !!newSubjectId() && (scope.scopeType === "workspace" || scope.resources.length > 0);
	};

	/** The list the last edit made here produced. */
	let edited: Binding[] | undefined;

	const change = (next: Binding[]) => {
		edited = next;
		props.onChange(next);
	};

	/**
	 * Goes up whenever the bindings are replaced from outside, such as by loading
	 * another person's. The table then starts over, so that only edits made here
	 * animate their rows.
	 */
	const loads = createMemo<number>((count) => (props.bindings === edited ? count : count + 1), 0);

	const add = () => {
		const subjectId = newSubjectId();
		if (!subjectId) return;
		change([...props.bindings, { subjectId, scope: newScope() }]);
		setNewSubjectId();
		setNewScope({ scopeType: "workspace" });
	};

	const replace = (subjectId: string, next: Binding) =>
		change(props.bindings.map((binding) => (binding.subjectId === subjectId ? next : binding)));

	const remove = (subjectId: string) => change(props.bindings.filter((binding) => binding.subjectId !== subjectId));

	return (
		<div class="flex flex-col gap-2 w-full">
			<div class="flex flex-col gap-3 w-full border border-border-color rounded-xs p-4">
				<Show when={!props.readOnly}>
					<div class={`${BINDING_GRID} items-start p-sm border border-border-color rounded-xs`}>
						<InputDropdown
							styleVariant="medium"
							placeholder={props.subjectPlaceholder}
							options={freeSubjects()}
							value={() => newSubjectId()}
							onSelect={selectNewSubject}
							onLoadMore={props.onLoadMoreSubjects}
							isLoadingMore={props.isLoadingMoreSubjects}
							onSearch={props.onSearchSubjects}
						/>
						<div class="sm:col-span-2 min-w-0">
							{/* Scope needs a subject first: without one there are no
							  permissions to derive resource types from. */}
							<Show
								when={newSubjectId()}
								fallback={<Input styleVariant="medium" value="Entire workspace" disabled />}
							>
								{(subjectId) => (
									<div class="animate-fade-in">
										<ScopePicker
											orientation="inline"
											styleVariant="medium"
											workspaceId={props.workspaceId}
											roleId={props.scopeRoleId(subjectId())}
											scope={newScope()}
											onChange={setNewScope}
										/>
									</div>
								)}
							</Show>
						</div>
						<Button type="button" variant={ButtonVariant.Contained} disabled={!canAdd()} onClick={add}>
							{props.addLabel ?? "Add"}
						</Button>
					</div>
				</Show>

				{/* Own boundary: the names of scoped resources suspend for a moment when
				  they're already cached, which would take the whole page with them. */}
				<Suspense>
					<Show when={loads()} keyed>
						{(_load) => {
							const [editingId, setEditingId] = createSignal<string>();

							return (
								<div>
									<Collapse when={props.bindings.length === 0}>
										<p class="text-grey text-sm italic">{props.emptyText ?? "Nothing assigned."}</p>
									</Collapse>
									<ul class="flex flex-col">
										<MotionList>
											<For each={subjectIds()}>
												{(subjectId) => {
													const binding = createMemo<Binding>(
														(last) =>
															props.bindings.find((b) => b.subjectId === subjectId) ??
															last!
													);

													return (
														<BindingRow
															workspaceId={props.workspaceId}
															binding={binding()}
															subjectLabel={subjectLabel}
															subjectOptions={freeSubjects(subjectId)}
															subjectPlaceholder={props.subjectPlaceholder}
															onLoadMoreSubjects={props.onLoadMoreSubjects}
															isLoadingMoreSubjects={props.isLoadingMoreSubjects}
															onSearchSubjects={props.onSearchSubjects}
															scopeRoleId={props.scopeRoleId}
															resourceName={resourceName}
															editing={editingId() === subjectId}
															readOnly={!!props.readOnly}
															onEdit={() => setEditingId(subjectId)}
															onDone={(next) => {
																replace(subjectId, next);
																setEditingId();
															}}
															onCancel={() => setEditingId()}
															onRemove={() => remove(subjectId)}
														/>
													);
												}}
											</For>
										</MotionList>
									</ul>
								</div>
							);
						}}
					</Show>
				</Suspense>
			</div>

			<Show when={!props.readOnly && props.footer}>{(footer) => footer()()}</Show>
		</div>
	);
};

export default BindingRows;
