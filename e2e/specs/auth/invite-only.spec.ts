import {
	test,
	expect,
	newContext,
	createUserWithWorkspace,
	inviteToWorkspace,
	listRolesAPI,
	seedGithubSetupToken,
	seedWorkspaceInvite,
	sql,
	expectUrl,
	DEBUG_OTP,
} from '@/prelude';
import { fillOtp, submitConfirm } from '@/helpers/ui/confirm';
import { openLoginPage } from '@/helpers/ui/login';
import { openSignupPage, fillSignupForm, submitSignup } from '@/helpers/ui/signup';
import { joinWorkspaceButton } from '@/helpers/ui/workspace';

// `just test` restarts the API with PATR__SIGN_UP_MODE=inviteOnly for these.

const newCreds = () => ({
	firstName: 'E2E',
	lastName: 'Invitee',
	email: `e2einvitee${crypto.randomUUID().replace(/-/g, '').slice(0, 12)}@example.com`,
	password: 'E2eTest!1Password',
});

const INVITE_ONLY_LINE = /Sign-up is by invite only/i;

// Someone with a workspace to invite people to.
async function createOwner(api: import('@/prelude').ApiClient) {
	const { email } = newCreds();
	await seedWorkspaceInvite(email);
	return createUserWithWorkspace(api, { email });
}

async function invite(
	api: import('@/prelude').ApiClient,
	owner: Awaited<ReturnType<typeof createOwner>>,
	email: string,
) {
	const roles = await listRolesAPI(api, owner, owner.workspaceId);
	const viewerRole = roles.find((r) => /Workspace: Viewer/i.test(r.name))!;
	return inviteToWorkspace(api, owner, owner.workspaceId, email, [viewerRole.id]);
}

const accounts = async (email: string) =>
	(await sql('SELECT id FROM "user" WHERE email = $1::citext', [email])).length;

async function withPage(
	browser: import('@playwright/test').Browser,
	fn: (page: import('@playwright/test').Page) => Promise<void>,
) {
	const context = await newContext(browser);
	const page = await context.newPage();
	try {
		await fn(page);
	} finally {
		await context.close();
	}
}

test.describe('invite-only > login page [UI] @invite-only', () => {
	test('says how to get an account in place of the sign-up link', async ({ browser }) => {
		await withPage(browser, async (page) => {
			await openLoginPage(page);
			await expect(page.getByText(INVITE_ONLY_LINE)).toBeVisible({ timeout: 15_000 });
			await expect(page.getByRole('link', { name: 'Sign Up' })).toHaveCount(0);
		});
	});

	test('keeps the sign-up link for someone who came from an invite', async ({ browser, api }) => {
		await using owner = await createOwner(api);
		const { email } = newCreds();
		const { acceptPath } = await invite(api, owner, email);
		await withPage(browser, async (page) => {
			await page.goto(acceptPath, { waitUntil: 'domcontentloaded' });
			await page.getByRole('button', { name: 'Log in', exact: true }).click();
			await expect(page.locator('#email')).toHaveValue(email);
			await expect(page.getByRole('link', { name: 'Sign Up' })).toBeVisible();
			await expect(page.getByText(INVITE_ONLY_LINE)).toHaveCount(0);
		});
	});

	// Offering sign-up when it's closed only leads to an explanation. Hiding it
	// when it's open would lock people out.
	test('offers sign-up when the mode cannot be loaded', async ({ browser }) => {
		await withPage(browser, async (page) => {
			await page.route('**/api/info', (route) => route.abort());
			// From another page, so that the browser is what asks for the mode.
			await page.goto('/forgot-password', { waitUntil: 'domcontentloaded' });
			await page.getByRole('link', { name: 'Login' }).click();
			await expect(page.locator('#password')).toBeVisible();
			await expect(page.getByRole('link', { name: 'Sign Up' })).toBeVisible();
			// It stays that way once the retries have given up.
			await page.waitForTimeout(9_000);
			await expect(page.getByRole('link', { name: 'Sign Up' })).toBeVisible();
			await expect(page.locator('#password')).toBeVisible();
		});
	});
});

test.describe('invite-only > sign-up [UI] @invite-only', () => {
	test('an email without an invite is turned down on the page', async ({ browser }) => {
		const creds = newCreds();
		await withPage(browser, async (page) => {
			await openSignupPage(page);
			await expect(page.getByText(/You need an invite to sign up/i)).toBeVisible({
				timeout: 15_000,
			});
			await fillSignupForm(page, creds);
			await submitSignup(page);
			await expect(page.getByText(/There's no active invite for this email/i)).toBeVisible({
				timeout: 10_000,
			});
			await expect(page.getByRole('link', { name: 'Log in', exact: true })).toBeVisible();
			// Nothing they typed is lost.
			await expect(page.locator('#password')).toHaveValue(creds.password);
			await expect(page).toHaveURL(/\/sign-up$/);
		});
		expect(
			await sql('SELECT email FROM user_to_sign_up WHERE email = $1::citext', [creds.email]),
		).toHaveLength(0);
	});

	test('an invited email signs up from the link, and joins when they choose to', async ({
		browser,
		api,
	}) => {
		await using owner = await createOwner(api);
		const creds = newCreds();
		const { acceptPath } = await invite(api, owner, creds.email);
		await withPage(browser, async (page) => {
			await page.goto(acceptPath, { waitUntil: 'domcontentloaded' });
			await page.getByRole('button', { name: /Create an account/i }).click();
			await expect(page.locator('#email')).toHaveValue(creds.email);
			await fillSignupForm(page, creds);
			await submitSignup(page);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);

			// Not joined yet, so putting it off leads to the same invite.
			await page.getByRole('button', { name: /Maybe later/i }).click();
			await expect(joinWorkspaceButton(page, owner.workspaceName)).toBeVisible({
				timeout: 15_000,
			});
			await joinWorkspaceButton(page, owner.workspaceName).click();
			await expect(page.getByText('Quick Actions')).toBeVisible({ timeout: 15_000 });
		});
	});

	test('an invite withdrawn before the code is entered stops the sign-up', async ({
		browser,
		api,
	}) => {
		await using owner = await createOwner(api);
		const creds = newCreds();
		const { id } = await invite(api, owner, creds.email);
		await withPage(browser, async (page) => {
			await openSignupPage(page);
			await fillSignupForm(page, creds);
			await submitSignup(page);
			await expect(page).toHaveURL(/\/sign-up\/confirm/, { timeout: 10_000 });

			await api.request('DELETE', `/workspace/${owner.workspaceId}/rbac/user/invite/${id}`, {
				token: owner.accessToken,
				clientIp: owner.clientIp,
			});
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);
			await expect(page.getByText(/Your invite has expired or been withdrawn/i)).toBeVisible({
				timeout: 10_000,
			});
		});
		expect(await accounts(creds.email)).toBe(0);
	});
});

test.describe('invite-only > GitHub [UI] @invite-only', () => {
	test('an account nobody invited is explained, and can be tried again once invited', async ({
		browser,
	}) => {
		const { email } = newCreds();
		const setupToken = await seedGithubSetupToken(email);
		await withPage(browser, async (page) => {
			await page.goto(`/sign-up/github?setupToken=${setupToken}`, {
				waitUntil: 'domcontentloaded',
			});
			await page.locator('#first-name').fill('Ada');
			await page.locator('#last-name').fill('Lovelace');
			await page.getByRole('button', { name: /Create Account/i }).click();
			await expect(page.getByText(/This account's email hasn't been invited/i)).toBeVisible({
				timeout: 10_000,
			});
			expect(await accounts(email)).toBe(0);

			await seedWorkspaceInvite(email);
			await page.getByRole('button', { name: /try again/i }).click();
			await expect(page.locator('#first-name')).toHaveValue('Ada');
			await page.getByRole('button', { name: /Create Account/i }).click();
			await expect(page.getByRole('heading', { name: "You've been invited" })).toBeVisible({
				timeout: 15_000,
			});
			expect(await accounts(email)).toBe(1);
		});
	});

	// The API talks to github.com before it checks for an invite, so the refusal
	// is faked here.
	test('the callback page explains a refusal, with ways on', async ({ browser }) => {
		await withPage(browser, async (page) => {
			await page.route('**/api/auth/social-login/github/callback', (route) =>
				route.fulfill({
					status: 403,
					contentType: 'application/json',
					body: JSON.stringify({ success: false, error: 'inviteRequired', message: '' }),
				}),
			);
			await page.goto('/login/github?code=fake-code&state=fake-state', {
				waitUntil: 'domcontentloaded',
			});
			await expect(page.getByText(/This account's email hasn't been invited/i)).toBeVisible({
				timeout: 10_000,
			});
			await expect(page.getByRole('button', { name: 'Log in', exact: true })).toBeVisible();
			await page.getByRole('button', { name: 'Sign up with a different email' }).click();
			await expectUrl(page, /\/sign-up$/);
		});
	});
});
