import { FiSearch } from "solid-icons/fi";
import { onCleanup, onMount } from "solid-js";
import Button from "~/components/button";
import EmptyState from "~/components/empty-state";
import Input, { InputType } from "~/components/input";
import { ButtonVariant } from "~/utils/color";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

interface SearchInputProps {
	/** The input's element ID, so the keyboard shortcut can focus it. */
	id: string;
	/** The placeholder text, e.g. "Search runners". */
	placeholder: string;
	/** What's in the box. */
	value: MaybeAccessor<string>;
	/** Called with the text on every keystroke. */
	onInput: (text: string) => void;
	/** Additional classes for the box. */
	class?: string;
}

/**
 * A list page's search box. Pressing "/" anywhere on the page focuses it,
 * unless the user is already typing somewhere; a hint for that shows while
 * the box doesn't have focus. Use one per page, or "/" goes to the last.
 */
const SearchInput = (props: SearchInputProps) => {
	onMount(() => {
		const onKeyDown = (e: KeyboardEvent) => {
			if (e.key !== "/" || e.metaKey || e.ctrlKey || e.altKey) return;
			const target = e.target as HTMLElement | null;
			if (target?.isContentEditable || target?.closest("input, textarea, select")) return;
			const box = document.getElementById(props.id);
			if (!box) return;
			e.preventDefault();
			box.focus();
		};
		window.addEventListener("keydown", onKeyDown);
		onCleanup(() => window.removeEventListener("keydown", onKeyDown));
	});

	return (
		<Input
			type={InputType.Search}
			id={props.id}
			name={props.id}
			placeholder={props.placeholder}
			class={`group mb-md ${props.class ?? ""}`}
			value={get(props.value)}
			// The API rejects a longer search.
			maxLength={255}
			startIcon={() => <FiSearch size={16} class="text-grey ml-md shrink-0" />}
			// The shortcut hint hides while the box has focus.
			endIcon={() => (
				<kbd class="font-log text-xs text-gray-400 border border-border-color rounded-xs px-2 py-0.5 group-focus-within:hidden">
					/
				</kbd>
			)}
			onInput={(e) => props.onInput(e.currentTarget.value)}
		/>
	);
};

interface NoSearchMatchesProps {
	/** What the list holds, for the title, e.g. "Runners". */
	resource: string;
	/** The search that matched nothing. */
	query: MaybeAccessor<string | undefined>;
	/** Clears the search. */
	onClear: () => void;
}

/** A list's empty state when its search matched nothing, with a way back out. */
export const NoSearchMatches = (props: NoSearchMatchesProps) => (
	<EmptyState
		title={`No Matching ${props.resource}`}
		description={`Nothing matches "${get(props.query) ?? ""}".`}
		action={
			<Button variant={ButtonVariant.Outlined} onClick={() => props.onClear()}>
				Clear Search
			</Button>
		}
	/>
);

export default SearchInput;
