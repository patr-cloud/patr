import { LinkOptions, useNavigate, useRouter } from "@tanstack/solid-router";
import { ParentProps } from "solid-js";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

interface ClickableProps {
	/** The page it opens. Build it with `linkOptions`. */
	link: LinkOptions;
	/** Dims it and makes it unclickable, while it's being deleted. */
	inert?: boolean;
	/** Additional classes. */
	class?: MaybeAccessor<string | undefined>;
}

/**
 * Opens the link on a click, Enter or Space. One meant for a button or link
 * inside, such as a copy button, is left to that, and one in an element marked
 * `data-no-open` does nothing. That's for text people select, such as an ID.
 */
const useOpenOnActivate = (link: () => LinkOptions) => {
	const navigate = useNavigate();
	const router = useRouter();

	// What links do by themselves.
	const preload = () => void router.preloadRoute(link()).catch(() => {});

	const open = (e: Event & { currentTarget: Element }) => {
		// The row or card has a `tabindex` itself, so the search ends there at the latest.
		if ((e.target as Element).closest("a, button, input, [tabindex], [data-no-open]") !== e.currentTarget) return;
		e.preventDefault();
		void navigate(link());
	};

	return {
		onClick: open,
		onKeyDown: (e: KeyboardEvent & { currentTarget: Element }) => {
			if (e.key === "Enter" || e.key === " ") open(e);
		},
		onPointerEnter: preload,
		onFocus: preload,
	};
};

/** A table row that opens a page. Its children are the row's cells. */
const ClickableRow = (props: ParentProps<ClickableProps>) => {
	const handlers = useOpenOnActivate(() => props.link);

	return (
		<tr
			role="row"
			tabIndex={0}
			inert={props.inert}
			onClick={handlers.onClick}
			onKeyDown={handlers.onKeyDown}
			onPointerEnter={handlers.onPointerEnter}
			onFocus={handlers.onFocus}
			class={`table-row cursor-pointer ${props.inert ? "opacity-50" : ""} ${get(props.class) ?? ""}`}
		>
			{props.children}
		</tr>
	);
};

interface ClickableCardProps extends ClickableProps {
	/** What opening it does, such as "Open deployment web". Its name for screen readers. */
	label: string;
}

/** A card that opens a page, which is what lists show instead of a table on small screens. */
const ClickableCard = (props: ParentProps<ClickableCardProps>) => {
	const handlers = useOpenOnActivate(() => props.link);

	return (
		<article
			role="button"
			tabIndex={0}
			aria-label={props.label}
			inert={props.inert}
			onClick={handlers.onClick}
			onKeyDown={handlers.onKeyDown}
			onPointerEnter={handlers.onPointerEnter}
			onFocus={handlers.onFocus}
			class={`interactive-card bg-secondary-light rounded-xs p-md border border-border-color cursor-pointer hover:bg-secondary-medium focus-visible:-outline-offset-2 ${props.inert ? "opacity-50" : ""} ${get(props.class) ?? ""}`}
		>
			{props.children}
		</article>
	);
};

export { ClickableCard, ClickableRow };
