import { test, expect, newContext, createUserWithWorkspace, loginAs } from '@/prelude';
import { expireAccessTokenJwt } from '@/helpers/auth';
import { openLoginPage, fillLoginForm, submitLogin, waitForLoggedIn } from '@/helpers/ui/login';
import { signOut } from '@/helpers/ui/profile';

async function loggedInPage(
	browser: import('@playwright/test').Browser,
	api: import('@/prelude').ApiClient,
) {
	const user = await createUserWithWorkspace(api);
	const context = await newContext(browser);
	const page = await context.newPage();
	await openLoginPage(page);
	await fillLoginForm(page, { email: user.email, password: user.password });
	await submitLogin(page);
	await waitForLoggedIn(page);
	return { context, page, user };
}

test.describe('sign-out', () => {
	test('click sign-out → land on /login, authState cookie cleared', async ({ browser, api }) => {
		const { context, page } = await loggedInPage(browser, api);
		try {
			await signOut(page);
			await expect(page).toHaveURL(/\/login$/, { timeout: 10_000 });
			const cookies = await context.cookies();
			const authState = cookies.find((c) => c.name === 'authState');
			// Either cookie is gone, or has a LoggedOut payload — both are acceptable
			// "signed out" signals depending on how the SPA implements logout.
			const cleared =
				!authState ||
				!authState.value ||
				authState.value === '' ||
				decodeURIComponent(authState.value).includes('LoggedOut');
			expect(cleared).toBe(true);
		} finally {
			await context.close();
		}
	});

	test('ends the session on the server', async ({ browser, api }) => {
		const { context, page, user } = await loggedInPage(browser, api);
		try {
			const cookie = (await context.cookies()).find((c) => c.name === 'authState');
			const { accessToken, refreshToken } = JSON.parse(decodeURIComponent(cookie!.value));
			const call = (path: string, token: string) =>
				api.request('GET', path, { token, clientIp: user.clientIp });
			await call('/user', accessToken);

			await signOut(page);
			await expect(call('/user', accessToken)).rejects.toThrow(/401/);
			await expect(call('/auth/access-token', refreshToken)).rejects.toThrow(/→ 4\d\d/);
			// The user's other session, from creating the account, isn't touched.
			await call('/user', user.accessToken);
		} finally {
			await context.close();
		}
	});

	test('logs out locally when the server cannot be reached', async ({ browser, api }) => {
		const { context, page } = await loggedInPage(browser, api);
		try {
			await page.route('**/api/auth/sign-out', (route) => route.abort());
			await signOut(page);
			const cookie = (await context.cookies()).find((c) => c.name === 'authState');
			expect(decodeURIComponent(cookie?.value ?? '')).not.toContain('accessToken');
		} finally {
			await context.close();
		}
	});

	// After an idle hour the access token has expired, so signing out renews it first.
	test('does not get stuck when renewing an expired token hangs', async ({ browser, api }) => {
		const user = await createUserWithWorkspace(api);
		const context = await newContext(browser, user.clientIp);
		try {
			await loginAs(context, user, { workspaceId: user.workspaceId });
			const page = await context.newPage();
			await page.goto('/workspace', { waitUntil: 'domcontentloaded' });
			await expect(page.locator('#workspace-name')).toHaveValue(user.workspaceName);

			await loginAs(context, {
				...user,
				accessToken: expireAccessTokenJwt(user.accessToken),
			});
			await page.route('**/api/auth/access-token', () => {});
			await signOut(page);
			const cookie = (await context.cookies()).find((c) => c.name === 'authState');
			expect(decodeURIComponent(cookie?.value ?? '')).not.toContain('accessToken');
		} finally {
			await context.close();
		}
	});

	test('a renewal that finishes after logging out does not log back in', async ({
		browser,
		api,
	}) => {
		const user = await createUserWithWorkspace(api);
		const context = await newContext(browser, user.clientIp);
		const authState = async () => {
			const cookie = (await context.cookies()).find((c) => c.name === 'authState');
			return decodeURIComponent(cookie?.value ?? '');
		};
		try {
			await loginAs(context, user, { workspaceId: user.workspaceId });
			const [page, otherTab] = [await context.newPage(), await context.newPage()];
			for (const tab of [page, otherTab]) {
				await tab.goto('/workspace', { waitUntil: 'domcontentloaded' });
				await expect(tab.locator('#workspace-name')).toHaveValue(user.workspaceName);
			}
			await loginAs(context, {
				...user,
				accessToken: expireAccessTokenJwt(user.accessToken),
			});

			// The other tab refetches, and its renewal is held once the server has answered.
			let release = () => {};
			const released = new Promise<void>((resolve) => (release = resolve));
			const renewed = new Promise<void>((resolve) => {
				void otherTab.route('**/api/auth/access-token', async (route) => {
					const response = await route.fetch();
					resolve();
					await released;
					await route.fulfill({ response });
				});
			});
			await otherTab.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
			await renewed;

			await page.route('**/api/auth/sign-out', (route) => route.abort());
			await signOut(page);
			expect(await authState()).not.toContain('accessToken');

			const landed = otherTab.waitForResponse('**/api/auth/access-token');
			release();
			await (await landed).finished();
			await otherTab.evaluate(() => new Promise((resolve) => setTimeout(resolve, 500)));
			expect(await authState()).not.toContain('accessToken');
		} finally {
			await context.close();
		}
	});

	test('visiting a guarded route after sign-out redirects to /login', async ({
		browser,
		api,
	}) => {
		const { context, page } = await loggedInPage(browser, api);
		try {
			await signOut(page);
			await page.goto('/profile', { waitUntil: 'domcontentloaded' });
			await expect(page).toHaveURL(/\/login/, { timeout: 10_000 });
		} finally {
			await context.close();
		}
	});
});
