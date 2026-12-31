import {
	createInfiniteQuery as createSolidInfiniteQuery,
	createQuery as createSolidQuery,
} from "@tanstack/solid-query";
import { isServer } from "solid-js/web";

/**
 * Works around a bug in Solid Query, where refetching makes the page lose the
 * focus and scroll position and replay its animations:
 * https://github.com/TanStack/query/issues/9955 and
 * https://github.com/TanStack/query/issues/11024. Remove this once
 * https://github.com/TanStack/query/pull/11230 or another fix is released.
 *
 * Solid Query keeps its result in a store, but reads `data` through a resource.
 * That's so a first load suspends. But when a component mounts with cached data,
 * the resource also suspends, for a moment, on that mount and every refetch after
 * it. Each time, `Suspense` takes the page out of the DOM and puts it back.
 *
 * So this reads `data` from that same store once there is some. Until then it still
 * goes through the resource. Nothing else changes: fetching, caching and what's
 * stored are all left to Solid Query.
 */
const readFromStore = <TQuery extends object>(query: TQuery): TQuery => {
	if (isServer) return query;

	return new Proxy(query, {
		get: (target, property) => {
			// `target.data` is the resource. Its descriptor leads to the store behind it.
			const stored = property === "data" ? Object.getOwnPropertyDescriptor(target, property)?.get?.() : undefined;
			return stored !== undefined ? stored : Reflect.get(target, property);
		},
	});
};

/** `createQuery`, without suspending while it refetches. Use this one, not Solid Query's. */
export const createQuery = ((...args: Parameters<typeof createSolidQuery>) =>
	readFromStore(createSolidQuery(...args))) as typeof createSolidQuery;

/** `createInfiniteQuery`, without suspending while it refetches. Use this one, not Solid Query's. */
export const createInfiniteQuery = ((...args: Parameters<typeof createSolidInfiniteQuery>) =>
	readFromStore(createSolidInfiniteQuery(...args))) as typeof createSolidInfiniteQuery;
