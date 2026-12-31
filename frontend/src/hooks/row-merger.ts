import { hashKey, QueryKey } from "@tanstack/solid-query";
import { reconcile } from "solid-js/store";

/**
 * For a list query's `reconcile` option: merges refetched rows into the ones on
 * screen, matched by `key`. Without it every refetch replaces every row, which
 * remounts them, so an open row snaps shut and a status can't fade to its new
 * colour. Create one per query, then call it with the current query key.
 *
 * Merging writes into the rows on screen. So it only happens within one query,
 * and always on a copy, because what's on screen can otherwise be the cached data
 * of another page or workspace.
 */
export const createRowMerger = (key: string) => {
	let shownQuery: string | undefined;

	return (queryKey: QueryKey) => {
		const query = hashKey(queryKey);
		shownQuery ??= query;

		return <TData>(shown: TData | undefined, incoming: TData): TData => {
			const isRefetch = query === shownQuery;
			shownQuery = query;
			const copy = structuredClone(incoming);
			return isRefetch ? reconcile(copy, { key })(shown as TData) : copy;
		};
	};
};
