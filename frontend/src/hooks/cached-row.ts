import { QueryKey, useQueryClient } from "@tanstack/solid-query";
import { Accessor, createMemo } from "solid-js";
import { useLastWorkspaceId } from "~/hooks/state-hooks";

/**
 * A resource's row in the list pages already loaded, so that its page can show
 * the name and status before its details arrive. Those are all it's for: what a
 * user can do to the resource has to wait for the details.
 *
 * @param listKey  what the keys of the list's pages start with, in the given
 *                 workspace. Rows of any other workspace are never looked at
 * @param field    the field of the list's data that holds its rows
 * @param id       the resource's ID
 */
export const useCachedRow = <TRow extends { id: string }>(
	listKey: (workspaceId: string) => QueryKey,
	field: string,
	id: Accessor<string>
): Accessor<TRow | undefined> => {
	const queryClient = useQueryClient();
	const [workspaceId] = useLastWorkspaceId();

	return createMemo(() => {
		const pages = queryClient.getQueriesData<Record<string, unknown>>({ queryKey: listKey(workspaceId() ?? "") });
		return pages.flatMap(([, data]) => (data?.[field] as TRow[] | undefined) ?? []).find((row) => row.id === id());
	});
};
