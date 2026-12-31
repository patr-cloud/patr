import { createMemo, createSignal, Show, untrack } from "solid-js";
import { FiX } from "solid-icons/fi";
import IconButton from "~/components/icon-button";
import Input from "~/components/input";
import InputDropdown, { InputDropdownOption } from "~/components/input-dropdown";
import ListResources from "~/components/list-resources";
import { Scope, scopableResourceType, scopeResources } from "~/utils/scope";
import type { PermissionInfo } from "./editor";

/** The scope choices for a permission, narrowed to what it can actually be scoped to. */
export const scopeOptions = (resourceType: string | undefined): InputDropdownOption[] => [
	{ label: "Entire workspace", value: "workspace" },
	...(resourceType ? [{ label: "Specific resources", value: "resources" }] : []),
];

/** Columns shared by the add row and every table row, so they line up. */
export const PERMISSION_GRID =
	"grid grid-cols-1 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1.5fr)_auto] items-center gap-2 sm:gap-3";

interface TokenPermissionRowProps {
	workspaceId: string;
	permissionId: string;
	scope: Scope;
	catalogue: Map<string, PermissionInfo>;
	/** The grouped permission options, shared with the add row. */
	options: InputDropdownOption[];
	/** Resolves a scoped resource id to a display name. */
	resourceName: (resourceId: string) => string;
	/** Whether the table's filter leaves this row out. */
	hidden: boolean;
	editing: boolean;
	onEdit: () => void;
	/** Commits the edit, with the row's permission and the resource ids it now covers. */
	onDone: (permissionId: string, scopeIds: string[]) => void;
	onCancel: () => void;
	onRemove: () => void;
}

/**
 * One granted permission in the token editor's table. Read-only until Edit,
 * which swaps the cells for dropdowns at the same row height.
 */
const TokenPermissionRow = (props: TokenPermissionRowProps) => {
	const permission = () => props.catalogue.get(props.permissionId);
	const label = () => permission()?.label ?? props.permissionId;

	const scopeText = () =>
		props.scope.scopeType === "workspace"
			? "All resources"
			: props.scope.resources.map(props.resourceName).join(", ") || "None";

	// Going back to read-only fades in, but a row that was never edited is just there.
	const wasEdited = createMemo<boolean>((edited) => edited || props.editing, false);

	return (
		<li class="group motion-collapse" hidden={props.hidden}>
			<div>
				<div class="border-b border-border-color group-last:border-0">
					<Show
						when={props.editing}
						fallback={
							<div class={`${PERMISSION_GRID} py-xs min-h-12 ${wasEdited() ? "animate-fade-in" : ""}`}>
								<span class="text-sm truncate">
									<span class="text-white">{label()}</span>
									<span class="text-grey">&nbsp;·&nbsp;{permission()?.typeLabel}</span>
								</span>
								<span class="text-grey text-sm truncate">
									{props.scope.scopeType === "workspace" ? "Entire workspace" : "Specific resources"}
								</span>
								<span class="text-grey text-sm truncate" title={scopeText()}>
									{scopeText()}
								</span>
								<div class="flex items-center justify-end gap-3">
									<button
										type="button"
										onClick={() => props.onEdit()}
										class="interactive text-grey hover:text-white text-sm cursor-pointer"
									>
										Edit
									</button>
									<IconButton label={`Remove ${label()}`} onClick={() => props.onRemove()}>
										<FiX size={14} />
									</IconButton>
								</div>
							</div>
						}
					>
						<RowEditor {...props} />
					</Show>
				</div>
			</div>
		</li>
	);
};

/** The edit-mode cells of a row. Holds the draft until Done. */
const RowEditor = (props: TokenPermissionRowProps) => {
	// The draft is seeded once, when Edit is pressed; later prop changes don't reset it.
	const initial = untrack(() => ({
		permissionId: props.permissionId,
		scopeType: props.scope.scopeType,
		resources: props.scope.scopeType === "resources" ? props.scope.resources : [],
	}));
	const [permissionId, setPermissionId] = createSignal(initial.permissionId);
	const [scopeType, setScopeType] = createSignal(initial.scopeType);
	const [resources, setResources] = createSignal(initial.resources);

	const resourceType = () => scopableResourceType([props.catalogue.get(permissionId())?.resourceType ?? ""]);

	// A permission on a different resource type can't keep the old resources.
	const selectPermission = (id: string) => {
		const before = resourceType();
		setPermissionId(id);
		if (resourceType() !== before) {
			setScopeType("workspace");
			setResources([]);
		}
	};

	const toggleResource = (resourceId: string) =>
		setResources((current) =>
			current.includes(resourceId) ? current.filter((id) => id !== resourceId) : [...current, resourceId]
		);

	const draftScope = (): Scope =>
		scopeType() === "workspace" ? { scopeType: "workspace" } : { scopeType: "resources", resources: resources() };

	const unchanged = () =>
		permissionId() === initial.permissionId &&
		scopeType() === initial.scopeType &&
		JSON.stringify([...resources()].sort()) === JSON.stringify([...initial.resources].sort());

	// Done with nothing changed leaves the grants untouched, so a merged row's
	// extra resource ids aren't collapsed by a no-op edit.
	const done = () => {
		if (unchanged()) props.onCancel();
		else props.onDone(permissionId(), scopeResources(draftScope(), props.workspaceId));
	};

	return (
		<div class={`${PERMISSION_GRID} py-xs min-h-12 animate-fade-in`}>
			<InputDropdown
				styleVariant="medium"
				options={props.options}
				value={permissionId}
				onSelect={selectPermission}
			/>
			<InputDropdown
				styleVariant="medium"
				options={scopeOptions(resourceType())}
				value={scopeType}
				onSelect={(value) => setScopeType(value as Scope["scopeType"])}
			/>
			<Show
				when={scopeType() === "resources" && resourceType()}
				fallback={<Input class="animate-fade-in" styleVariant="medium" value="All resources" disabled />}
			>
				{(type) => (
					<div class="min-w-0 animate-fade-in">
						<ListResources
							styleVariant="medium"
							workspaceId={props.workspaceId}
							resourceType={type()}
							selectedResources={new Set(resources())}
							toggleResource={toggleResource}
							placeholder={resources().length > 0 ? `${resources().length} selected` : undefined}
						/>
					</div>
				)}
			</Show>
			<div class="flex items-center justify-end gap-3">
				<button
					type="button"
					onClick={done}
					disabled={scopeType() === "resources" && resources().length === 0}
					class="interactive text-primary text-sm not-disabled:cursor-pointer not-disabled:hover:opacity-75 disabled:text-disabled disabled:cursor-not-allowed"
				>
					Done
				</button>
				<IconButton label="Cancel editing" onClick={() => props.onCancel()}>
					<FiX size={14} />
				</IconButton>
			</div>
		</div>
	);
};

export default TokenPermissionRow;
