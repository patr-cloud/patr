import {
	createInfiniteQuery as createSolidInfiniteQuery,
	createQuery as createSolidQuery,
} from "@tanstack/solid-query";
import { isServer } from "solid-js/web";

/**
 * Reads `data` straight from the query's store once there is some.
 *
 * Solid Query reads it through a resource. When a component mounts with cached
 * data, that resource suspends for a moment, and again on every refetch after
 * that. Each time, `Suspense` takes the page out of the DOM and puts it back,
 * which drops the focus, resets scrolling and replays animations.
 *
 * Without data it still goes through the resource, so a first load suspends.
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
