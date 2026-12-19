import { debounce } from "@solid-primitives/scheduled";
import { createEffect, createSignal, untrack, type Accessor } from "solid-js";

export interface PaginationState {
	/** The current 0-indexed page number */
	page: () => number;
	/** The number of items per page */
	count: () => number;
	/** The total number of items across all pages */
	totalCount: () => number;
	/** The total number of pages, derived from totalCount / count */
	totalPages: () => number;
	/** Whether a previous page is available */
	canPrev: () => boolean;
	/** Whether a next page is available */
	canNext: () => boolean;
	/** Set the current page (0-indexed) */
	setPage: (page: number) => void;
	/** Call this with the value of the `x-total-count` response header after each fetch */
	setTotalCount: (total: number) => void;
}

/**
 * Merges `update` into the current search params via `navigate`.
 *
 * TanStack Router's `useNavigate()` is typed against the union of all routes'
 * search params, so a generic `(prev) => ({...prev, ...update})` updater
 * doesn't satisfy any single route's type. We widen the function signature here
 * so callers can pass `navigate` without per-call-site casts.
 */
type NavigateFn = (opts: Record<string, unknown>) => void;

/** The search params a paginated list keeps in its URL. */
export type PaginationSearch = {
	page?: number;
	count?: number;
	/** The list's search text, matched against item names on the server. */
	name?: string;
};

/**
 * The `validateSearch` for paginated list routes. Coerces `page` and `count` to
 * numbers, so they're written as `?page=2` rather than JSON-quoted strings.
 * Older links carried the quoted form (`?page=%222%22`), which parses to the
 * string `"2"`, so strings are coerced too.
 * `name` is the reverse: TanStack parses `?name=123` as a number, so numbers
 * are turned back into the string that was typed.
 */
export const paginationSearch = (search: Record<string, unknown>): PaginationSearch => {
	const toNumber = (value: unknown, min: number) => {
		const n = typeof value === "string" ? Number(value) : value;
		return typeof n === "number" && Number.isInteger(n) && n >= min ? n : undefined;
	};
	const name = typeof search.name === "number" ? String(search.name) : search.name;
	return {
		page: toNumber(search.page, 0),
		count: toNumber(search.count, 1),
		name: typeof name === "string" && name !== "" ? name : undefined,
	};
};

/**
 * Creates a pagination state object backed by URL search params (`?page=0&count=20`).
 * Page and count survive navigation and can be bookmarked / shared.
 *
 * `page` is 0-indexed internally but stored as-is in the URL.
 *
 * @example
 * ```ts
 * const search = Route.useSearch();
 * const navigate = useNavigate();
 * const pagination = createPaginationState({
 *   defaultCount: 20,
 *   search: () => search(),
 *   navigate,
 * });
 *
 * const [items] = createResource(
 *   () => [workspaceId(), pagination.page(), pagination.count()] as const,
 *   async ([wsId, page, count]) => {
 *     const res = await httpRequest(`...?page=${page}&count=${count}`, { method: "GET" });
 *     if (res.ok) pagination.setTotalCount(Number(res.headers.get("x-total-count") ?? 0));
 *     return res;
 *   }
 * );
 * ```
 */
const createPaginationState = (opts: {
	defaultCount?: number;
	search: Accessor<PaginationSearch>;
	navigate: NavigateFn;
}): PaginationState => {
	// Must match the API's ListResourceQuery::DEFAULT_PAGE_SIZE (20). The list
	// endpoints use that default when no `count` is sent, so if this diverges
	// the page math invents a phantom trailing page whose fetch 400s with
	// pageOutOfBounds.
	const defaultCount = opts.defaultCount ?? 20;
	const [totalCount, setTotalCount] = createSignal(0);

	const page = () => opts.search()?.page ?? 0;

	const count = () => opts.search()?.count ?? defaultCount;

	const totalPages = () => Math.max(1, Math.ceil(totalCount() / count()));
	const canPrev = () => page() > 0;
	const canNext = () => page() < totalPages() - 1;

	const updateSearch = (update: PaginationSearch) => {
		opts.navigate({
			search: (prev: Record<string, unknown>) => ({ ...prev, ...update }),
			replace: true,
		});
	};

	const setPage = (p: number) => {
		const clamped = Math.max(0, Math.min(p, totalPages() - 1));
		updateSearch({ page: clamped });
	};

	return { page, count, totalCount, totalPages, canPrev, canNext, setPage, setTotalCount };
};

/**
 * The query string for one page of a list: `page`, `count` and any search
 * fields that are set, as `search[field]=value`. The brackets stay literal, as
 * the API's query parser expects; only the values are encoded.
 */
export const listQueryString = (
	page?: string,
	count?: string,
	search: Record<string, string | undefined> = {}
): string => {
	const params = new URLSearchParams();
	if (page) params.set("page", page);
	if (count) params.set("count", count);
	const searchParts = Object.entries(search).flatMap(([field, value]) =>
		value ? [`search[${field}]=${encodeURIComponent(value)}`] : []
	);
	const parts = [params.toString(), ...searchParts].filter(Boolean);
	return parts.length > 0 ? `?${parts.join("&")}` : "";
};

/**
 * `placeholderData` for a workspace's paged list. A new search or page re-keys
 * the query; this keeps the previous rows up until the new ones land, rather
 * than blanking the list, but never across workspaces (the key's second part).
 */
export const keepPreviousRowsIn =
	(workspaceId: string | null | undefined) =>
	<T>(prev: T | undefined, prevQuery?: { queryKey: readonly unknown[] }) =>
		prevQuery?.queryKey[1] === workspaceId ? prev : undefined;

/** How long typing in a list's search box has to pause before it searches. */
const SEARCH_DEBOUNCE_MS = 300;

/**
 * The search box state for a paginated list. The box shows what's typed; the
 * URL's `name` (and so the list query) follows once typing pauses. A new
 * search starts again from the first page.
 */
export const createListSearch = (opts: { search: Accessor<PaginationSearch>; navigate: NavigateFn }) => {
	const [text, setText] = createSignal(untrack(() => opts.search().name) ?? "");
	const apply = (value: string) =>
		opts.navigate({
			search: (prev: Record<string, unknown>) => ({ ...prev, name: value.trim() || undefined, page: 0 }),
			replace: true,
		});
	const applyDebounced = debounce(apply, SEARCH_DEBOUNCE_MS);

	return {
		/** What's in the box right now. */
		text,
		/** The search the list is showing, from the URL. */
		query: () => opts.search().name,
		/** Whether the list is narrowed by a search. */
		isSearching: () => !!opts.search().name,
		/** Takes what's typed; the search follows once typing pauses. */
		setText: (value: string) => {
			setText(value);
			applyDebounced(value);
		},
		/** Empties the box and shows the whole list again, straight away. */
		clear: () => {
			applyDebounced.clear();
			setText("");
			apply("");
		},
	};
};

/**
 * When a list query lands on an out-of-bounds page (the API returns
 * `pageOutOfBounds` — e.g. items were deleted while we were on a later page),
 * step back one page instead of surfacing an error. Stepping back re-queries;
 * if that page is also out of bounds it steps back again, converging on the
 * last page that has rows (or page 0, which never reports out-of-bounds).
 *
 * @param isError       the list query's `isError` accessor
 * @param errorMessage  the list query's `error?.message` accessor (the API
 *                      error code thrown by the fetch hook)
 * @param pagination    the pagination state to step back
 */
export const recoverFromOutOfBounds = (
	isError: () => boolean,
	errorMessage: () => string | undefined,
	pagination: PaginationState
): void => {
	createEffect(() => {
		if (isError() && errorMessage() === "pageOutOfBounds" && pagination.page() > 0) {
			// Navigating reads and writes router state, so keep it out of this
			// effect's dependencies or the effect re-runs itself forever.
			untrack(() => pagination.setPage(pagination.page() - 1));
		}
	});
};

export default createPaginationState;
