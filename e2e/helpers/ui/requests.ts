import type { Page, Route } from '@playwright/test';
import { DASHBOARD_URL } from '@/helpers/urls';

export type HeldRequests = {
	/** How many the dashboard has sent, including any after `release` or `fail`. */
	count: () => number;
	/** Lets them reach the server, and any later ones too. */
	release: () => void;
	/** Answers them with a server error, and any later ones too. */
	fail: () => void;
};

/**
 * Holds back the dashboard's API requests, so that a test can look at a page
 * while it waits, without racing the server.
 *
 * @param path  matched against the request's path and query, as in
 *              "/api/workspace/{id}/domain?page=1"
 */
export async function holdRequests(
	page: Page,
	method: string,
	path: RegExp,
): Promise<HeldRequests> {
	type Answer = (route: Route) => Promise<void>;

	let count = 0;
	let answer: Answer | undefined;
	const waiting: ((answer: Answer) => void)[] = [];
	const answerWith = (next: Answer) => {
		answer = next;
		waiting.splice(0).forEach((resolve) => resolve(next));
	};

	await page.route(`${DASHBOARD_URL}/api/**`, async (route) => {
		const request = route.request();
		const { pathname, search } = new URL(request.url());
		if (request.method() !== method || !path.test(pathname + search)) return route.fallback();

		count += 1;
		const respond = answer ?? (await new Promise<Answer>((resolve) => waiting.push(resolve)));
		// The page may be gone by now, when a test ends while still holding.
		await respond(route).catch(() => {});
	});

	return {
		count: () => count,
		release: () => answerWith((route) => route.fallback()),
		fail: () =>
			answerWith((route) =>
				route.fulfill({ status: 500, json: { error: 'internalServerError' } }),
			),
	};
}
