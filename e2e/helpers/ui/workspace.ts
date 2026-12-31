import type { BrowserContext, Page } from '@playwright/test';
import { expect } from '@playwright/test';
import { DASHBOARD_URL } from '@/helpers/urls';
import { HYDRATION_TIMEOUT } from '@/helpers/config';

// Frontend reference:
//   frontend/src/components/no-workspace/index.tsx  (zero-workspace screen)
//   frontend/src/components/no-workspace/create-first-workspace.tsx  (its create form)
//   frontend/src/routes/_logged-in/_workspaced/workspace_/new.tsx
//   frontend/src/routes/_logged-in/_workspaced/workspace/index.tsx
//   frontend/src/components/sidebar/workspace-switcher.tsx
//
// All of these forms share `#workspace-name`. Submit buttons differ by text.

async function waitForVisible(page: Page, selector: string): Promise<void> {
	await page.locator(selector).first().waitFor({
		state: 'visible',
		timeout: HYDRATION_TIMEOUT,
	});
}

// ---------- First-workspace screen (zero-workspace state) ----------

// A logged-in user with no workspace lands here at any _workspaced route: the
// layout renders the inline "create your first workspace" screen in place of
// the page (no redirect, no /onboard route anymore). `/` is the natural entry.
export async function openFirstWorkspaceScreen(page: Page): Promise<void> {
	await page.goto('/', { waitUntil: 'domcontentloaded' });
	await waitForVisible(page, '#workspace-name');
}

// Fills the shared `#workspace-name` input (every create/rename form uses it).
export async function fillWorkspaceName(page: Page, name: string): Promise<void> {
	await page.locator('#workspace-name').fill(name);
}

export function firstWorkspaceButton(page: Page) {
	return page.getByRole('button', { name: /^(Create Workspace|Creating\.\.\.)$/ });
}

export async function submitFirstWorkspace(page: Page): Promise<void> {
	await firstWorkspaceButton(page).click();
}

// Asserts the zero-workspace create screen is showing, for someone without any
// invites. Keys off the distinct heading, since this screen and /workspace/new
// both use `#workspace-name`.
export async function expectFirstWorkspaceScreen(page: Page, timeout = 10_000): Promise<void> {
	await expect(page.getByRole('heading', { name: /Create your workspace/i })).toBeVisible({
		timeout,
	});
}

// The Join button of one invite on the zero-workspace screen.
export function joinWorkspaceButton(page: Page, workspaceName: string) {
	return page.getByRole('button', { name: `Join ${workspaceName}`, exact: true });
}

// ---------- /workspace/new ----------

export async function openCreateWorkspacePage(page: Page): Promise<void> {
	await page.goto('/workspace/new', { waitUntil: 'domcontentloaded' });
	await waitForVisible(page, '#workspace-name');
}

export async function submitCreateWorkspace(page: Page): Promise<void> {
	await page
		.getByRole('button', {
			name: /^(Create Workspace|Creating Workspace\.\.\.)$/,
		})
		.click();
}

// ---------- /workspace (settings) ----------

export async function openWorkspaceSettings(page: Page): Promise<void> {
	await page.goto('/workspace', { waitUntil: 'domcontentloaded' });
	await waitForVisible(page, '#workspace-name');
}

export async function setWorkspaceName(page: Page, name: string): Promise<void> {
	await page.locator('#workspace-name').fill(name);
}

export async function clickUpdate(page: Page): Promise<void> {
	await page.getByRole('button', { name: /^Update$/ }).click();
}

export async function expectUpdateDisabled(page: Page): Promise<void> {
	await expect(page.getByRole('button', { name: /^Update$/ })).toBeDisabled();
}

export async function expectUpdateEnabled(page: Page): Promise<void> {
	await expect(page.getByRole('button', { name: /^Update$/ })).toBeEnabled();
}

// ---------- Sidebar switcher ----------

// The button showing the current workspace's name (or "Select A Workspace"). It
// has a sibling gear icon, which links to the workspace's settings.
export function workspaceSwitcher(page: Page) {
	return page.getByRole('button', { name: 'Switch workspace', exact: true });
}

export async function openWorkspaceSwitcher(page: Page): Promise<void> {
	await workspaceSwitcher(page).click();
	await expect(page.getByText('Workspaces', { exact: true })).toBeVisible({
		timeout: 5_000,
	});
}

export async function closeWorkspaceSwitcher(page: Page): Promise<void> {
	// Click an arbitrary safe spot outside the panel (top of viewport).
	await page.mouse.click(10, 10);
	await expect(page.getByText('Workspaces', { exact: true })).toBeHidden({
		timeout: 5_000,
	});
}

export async function clickSwitcherWorkspace(page: Page, name: string): Promise<void> {
	// Inside the open panel, each workspace is a Button containing the name.
	await page.getByRole('button', { name }).click();
	await expect(page.getByText('Workspaces', { exact: true })).toHaveCount(0);
}

// Waits for the lastWorkspaceId cookie to point at the given workspace.
// clickSwitcherWorkspace resolves when the click is DISPATCHED, not when the
// page's handler (signal set + cookie write) has run — under CI load a
// goto/reload issued immediately after can race the cookie write and load the
// OLD workspace. Await this before any navigation that depends on the switch.
// Substring match is safe: the value is the 32-hex id, JSON-stringified and
// possibly URI-encoded, and the raw hex survives both encodings.
export async function waitForActiveWorkspaceCookie(page: Page, workspaceId: string): Promise<void> {
	await page.waitForFunction((id) => document.cookie.includes(id), workspaceId, {
		timeout: 10_000,
	});
}

export async function clickSwitcherCreateNew(page: Page): Promise<void> {
	await page.getByRole('link', { name: /^CREATE WORKSPACE$/ }).click();
}

// Reads the current workspace's name from the switcher's button, beside its
// initials. "Select A Workspace" when there is none.
export async function getActiveSwitcherWorkspaceName(page: Page): Promise<string> {
	const text = await workspaceSwitcher(page).locator('p').innerText();
	return text.trim();
}

// Returns the visible workspace names inside the open switcher panel.
// Assumes the panel is already open.
export async function listSwitcherWorkspaceNames(page: Page): Promise<string[]> {
	const panel = page
		.locator('div')
		.filter({ has: page.getByText('Workspaces', { exact: true }) })
		.last();
	const names = await panel.getByRole('button').locator('p').allInnerTexts();
	return names.map((n) => n.trim()).filter(Boolean);
}

// ---------- URL polling (workaround for Playwright + Vinxi quirk) ----------

// expect(page).toHaveURL() hangs indefinitely against the Vinxi dev server
// after client-side redirects under HMR (e.g. the _logged-in guard bouncing an
// unauthenticated visitor to /login). page.url() reads fine; the bug is in
// Playwright's internal waitForURL signal handling. Roll our own poll on Node's
// setTimeout instead.
export async function expectUrl(
	page: Page,
	pattern: RegExp,
	opts: { timeout?: number; interval?: number } = {},
): Promise<void> {
	const timeout = opts.timeout ?? 10_000;
	const interval = opts.interval ?? 100;
	const deadline = Date.now() + timeout;
	while (Date.now() < deadline) {
		if (pattern.test(page.url())) return;
		await new Promise((r) => setTimeout(r, interval));
	}
	throw new Error(`expectUrl(${pattern}) timed out after ${timeout}ms; last url=${page.url()}`);
}

export async function expectUrlNot(
	page: Page,
	pattern: RegExp,
	opts: { timeout?: number; interval?: number } = {},
): Promise<void> {
	const timeout = opts.timeout ?? 10_000;
	const interval = opts.interval ?? 100;
	const deadline = Date.now() + timeout;
	while (Date.now() < deadline) {
		if (!pattern.test(page.url())) return;
		await new Promise((r) => setTimeout(r, interval));
	}
	throw new Error(`expectUrlNot(${pattern}) still matched after ${timeout}ms; url=${page.url()}`);
}

// ---------- Refetch on focus ----------

// Queries refetch when the tab becomes visible again. Fires that without leaving
// the page, and resolves once the response matching `url` has been applied.
export async function refocusTab(page: Page, url: RegExp): Promise<void> {
	const refetched = page.waitForResponse(
		(r) => r.request().method() === 'GET' && url.test(r.url()),
	);
	await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
	await (await refetched).finished();
	await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 200)));
}

// ---------- Leaving with unsaved changes ----------

/**
 * Answers the UnsavedChangesGuard modal, whose heading differs by page. "Stay"
 * keeps the changes, "Leave" discards them and goes. Resolves once it's gone.
 */
export async function answerLeaveModal(page: Page, answer: 'Stay' | 'Leave'): Promise<void> {
	await page.getByRole('dialog').getByRole('button', { name: answer, exact: true }).click();
	await expect(page.getByRole('dialog')).toHaveCount(0);
}

// ---------- Generic toast / inline alert ----------

export async function expectToast(page: Page, matcher: RegExp, timeout = 10_000): Promise<void> {
	await expect(page.getByText(matcher).first()).toBeVisible({ timeout });
}

// ---------- Cookies ----------

export async function getLastWorkspaceIdCookie(context: BrowserContext): Promise<string | null> {
	const cookies = await context.cookies(DASHBOARD_URL);
	const c = cookies.find((c) => c.name === 'lastWorkspaceId');
	if (!c) return null;
	// Cookie value is JSON-stringified (and may be URI-encoded if the frontend's
	// cookieStorage wrote it through document.cookie). Try a few forms.
	try {
		return JSON.parse(c.value) as string;
	} catch {
		try {
			return JSON.parse(decodeURIComponent(c.value)) as string;
		} catch {
			return c.value;
		}
	}
}

export async function setLastWorkspaceIdCookie(context: BrowserContext, id: string): Promise<void> {
	await context.addCookies([
		{
			name: 'lastWorkspaceId',
			value: JSON.stringify(id),
			url: DASHBOARD_URL,
			sameSite: 'Strict',
		},
	]);
}
