import { Show } from "solid-js";
import { get, parseCamelCase } from "~/utils/func";
import { useWorkspaceResourcesQuery } from "~/hooks/fetch/resources";
import InputDropdownCheckbox from "~/components/input-dropdown-checkbox";
import { MaybeAccessor } from "~/utils/types";

const ListResources = (props: {
	workspaceId: MaybeAccessor<string>;
	resourceType: MaybeAccessor<string>;
	selectedResources: MaybeAccessor<Set<string>>;
	toggleResource: (resourceId: string) => void;
	/** Overrides the default "Select <type>" placeholder. */
	placeholder?: MaybeAccessor<string>;
	/** The colour variant of the dropdown. */
	styleVariant?: "light" | "medium" | "dark";
}) => {
	const resourcesQuery = useWorkspaceResourcesQuery(
		() => get(props.workspaceId),
		() => get(props.resourceType)
	);

	// Guarded on status rather than reading `data` straight: a cold fetch would
	// otherwise suspend and take the surrounding editor row down with it, which
	// closes this very dropdown the moment a type is picked.
	const allResources = () =>
		resourcesQuery.isSuccess ? (resourcesQuery.data?.pages.flatMap((page) => page.items) ?? []) : [];

	const getResourceTypeLabel = () => {
		if (!props.resourceType) return "Resources";
		return parseCamelCase(get(props.resourceType));
	};

	return (
		<Show
			when={allResources().length > 0 || resourcesQuery.isFetching}
			fallback={
				<span class="text-gray-400 text-sm animate-fade-in">
					No {getResourceTypeLabel().toLowerCase()} found
				</span>
			}
		>
			<InputDropdownCheckbox
				onToggle={props.toggleResource}
				checked={() => Array.from(get(props.selectedResources))}
				placeholder={get(props.placeholder) ?? `Select ${getResourceTypeLabel()}`}
				styleVariant={props.styleVariant}
				options={() =>
					allResources().map((resource) => ({
						label: resource.name,
						value: resource.id,
					}))
				}
				onLoadMore={resourcesQuery.hasNextPage ? () => resourcesQuery.fetchNextPage() : undefined}
				isLoadingMore={() => resourcesQuery.isFetchingNextPage}
			/>
		</Show>
	);
};

export default ListResources;
