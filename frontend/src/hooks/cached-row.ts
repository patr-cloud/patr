import { QueryKey, useQueryClient } from "@tanstack/solid-query";
import { Accessor, createMemo } from "solid-js";
import { useLastWorkspaceId } from "~/hooks/state-hooks";

/**
 * A resource's row from its list, if that's been loaded already.
 *
 * Opening a resource fetches its details, but the list the user came from already
 * had its name and status. Its page shows those in the heading right away, instead
 * of a grey bar, and the name needs to be there for it to move over from the list.
 * Every resource's page uses this (`$id.tsx`).
 *
 * Only use it for the name and status. What a user can do to the resource, such as
 * deleting it, has to wait for the details.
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
