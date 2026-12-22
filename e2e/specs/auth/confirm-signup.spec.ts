import {
	test,
	expect,
	newContext,
	createPendingSignup,
	createUserAccount,
	createUserWithWorkspace,
	inviteToWorkspace,
	listRolesAPI,
	backdateSignupOtp,
	DEBUG_OTP,
	TURNSTILE_TOKEN,
} from '@/prelude';
import {
	openConfirmSignup,
	fillEmail,
	fillPassword,
	fillOtp,
	submitConfirm,
} from '@/helpers/ui/confirm';
import { waitForLoggedIn } from '@/helpers/ui/login';
import { openSignupPage, fillSignupForm, submitSignup } from '@/helpers/ui/signup';
import { expectFirstWorkspaceScreen } from '@/helpers/ui/workspace';

const PASSWORD = 'E2eTest!1Password';

async function withContext(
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

test.describe('confirm-signup — happy path', () => {
	test('correct OTP → logged in, on the no-workspace screen', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await fillPassword(page, pending.password);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);
			await waitForLoggedIn(page);
			await expectFirstWorkspaceScreen(page);
		});
	});

	test('from an invite link → logged in, back on the invite', async ({ browser, api }) => {
		await using owner = await createUserWithWorkspace(api);
		const pending = await createPendingSignup(api);
		const viewer = (await listRolesAPI(api, owner, owner.workspaceId)).find((r) =>
			/Workspace: Viewer/i.test(r.name),
		)!;
		const invite = await inviteToWorkspace(api, owner, owner.workspaceId, pending.email, [
			viewer.id,
		]);
		await withContext(browser, async (page) => {
			await page.goto(invite.acceptPath, { waitUntil: 'domcontentloaded' });
			await expect(
				page.getByRole('heading', { name: /You've been invited to a workspace/i }),
			).toBeVisible({ timeout: 15_000 });

			await openConfirmSignup(page, pending.email);
			await fillPassword(page, pending.password);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);

			await expect(
				page.getByRole('heading', {
					name: `You've been invited to join ${owner.workspaceName}`,
				}),
			).toBeVisible({ timeout: 15_000 });
			// Used up, or a later login in this tab would come back here again.
			expect(
				await page.evaluate(() => sessionStorage.getItem('pendingWorkspaceInvite')),
			).toBeNull();
		});
	});
});

test.describe('confirm-signup — password', () => {
	// Can this email log in with this password? Resolves to the status code.
	async function loginStatus(
		page: import('@playwright/test').Page,
		email: string,
		password: string,
	) {
		return page.evaluate(
			async (body) => {
				const response = await fetch('/api/auth/sign-in', {
					method: 'POST',
					headers: { 'Content-Type': 'application/json' },
					body: JSON.stringify(body),
				});
				return response.status;
			},
			{ email, password, cfTurnstileToken: TURNSTILE_TOKEN },
		);
	}

	test('in another tab it asks for a password, and that one is the one that works', async ({
		browser,
	}) => {
		const suffix = crypto.randomUUID().replace(/-/g, '').slice(0, 12);
		const email = `e2euser${suffix}@example.com`;
		const other = 'An0ther!Password';
		const context = await newContext(browser);
		try {
			const signUpTab = await context.newPage();
			await openSignupPage(signUpTab);
			await fillSignupForm(signUpTab, {
				firstName: 'E2E',
				lastName: 'User',
				email,
				password: PASSWORD,
			});
			await submitSignup(signUpTab);
			await expect(signUpTab).toHaveURL(/\/sign-up\/confirm/, { timeout: 10_000 });
			await expect(signUpTab.locator('#password')).toHaveCount(0);

			const page = await context.newPage();
			await openConfirmSignup(page, email);
			await expect(page.getByRole('heading', { name: 'Enter your password' })).toBeVisible();
			await fillPassword(page, other);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);
			await waitForLoggedIn(page);

			expect(await loginStatus(page, email, other)).toBeLessThan(300);
			expect(await loginStatus(page, email, PASSWORD)).toBeGreaterThanOrEqual(400);
		} finally {
			await context.close();
		}
	});

	// What a password manager needs to fill in a saved password, and to offer to
	// update it when another one is submitted. Whether it does is checked by hand.
	test('the email and password sit in one form, labelled for password managers', async ({
		browser,
		api,
	}) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			const form = page.locator('form[method=post]');
			const email = form.locator('input[autocomplete=username]');
			await expect(email).toBeVisible();
			await expect(email).toHaveValue(pending.email);
			await expect(form.locator('input[autocomplete=current-password]')).toBeVisible();
			await expect(form.locator('button[type=submit]')).toHaveCount(1);
		});
	});

	test('a password that breaks the rules is explained and not sent', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			let fired = false;
			page.on('request', (req) => {
				if (req.url().includes('/auth/join')) fired = true;
			});
			await openConfirmSignup(page, pending.email);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);
			await expect(page.getByText(/Password is required/i)).toBeVisible();
			await fillPassword(page, 'Ab1!xyz');
			await submitConfirm(page);
			await expect(page.getByText('Password must be at least 8 characters')).toBeVisible();
			expect(fired).toBe(false);
		});
	});
});

test.describe('confirm-signup — OTP input behaviour', () => {
	test('submit disabled until all 6 digits filled', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			const submit = page.locator('button[type=submit]', { hasText: /^Confirm$/ });
			// Wait for Turnstile to enable the only-Turnstile-blocked state; submit
			// should still be disabled because OTP digits are empty.
			await page.waitForTimeout(2000);
			await expect(submit).toBeDisabled();
			await fillOtp(page, '12345'); // only 5 digits
			await expect(submit).toBeDisabled();
		});
	});

	test('typing a digit auto-focuses the next input', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await page.locator('#otp-0').fill('1');
			await expect(page.locator('#otp-1')).toBeFocused();
		});
	});

	test('backspace on filled digit clears and focuses previous', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await page.locator('#otp-0').fill('1');
			await page.locator('#otp-1').fill('2');
			await page.locator('#otp-1').press('Backspace');
			await expect(page.locator('#otp-1')).toHaveValue('');
			await expect(page.locator('#otp-0')).toBeFocused();
		});
	});

	test('pasting 6-digit string fills all inputs', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			// Use the page's clipboard via a manual paste event.
			await page.locator('#otp-0').focus();
			await page.evaluate(() => {
				const input = document.getElementById('otp-0') as HTMLInputElement;
				const data = new DataTransfer();
				data.setData('text', '123456');
				input.dispatchEvent(
					new ClipboardEvent('paste', { clipboardData: data, bubbles: true }),
				);
			});
			for (let i = 0; i < 6; i++) {
				await expect(page.locator(`#otp-${i}`)).toHaveValue(String(i + 1));
			}
		});
	});
});

test.describe('confirm-signup — server-side rejection', () => {
	test('wrong OTP → says so on the page', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await fillPassword(page, pending.password);
			await fillOtp(page, '123456');
			const respPromise = page.waitForResponse(
				(r) => r.url().includes('/auth/join') && r.request().method() === 'POST',
			);
			await submitConfirm(page);
			const resp = await respPromise;
			expect(resp.ok()).toBe(false);
			await expect(page.getByText(/That code didn't work/i)).toBeVisible();
			// Still on confirm page.
			await expect(page).toHaveURL(/\/sign-up\/confirm/);
		});
	});

	test('OTP for nonexistent email → generic error (no enumeration)', async ({ browser }) => {
		await withContext(browser, async (page) => {
			await openConfirmSignup(page); // no prefill — email field shown
			await fillEmail(page, `doesnotexist${Date.now()}@example.com`);
			await fillPassword(page, PASSWORD);
			await fillOtp(page, DEBUG_OTP);
			const respPromise = page.waitForResponse(
				(r) => r.url().includes('/auth/join') && r.request().method() === 'POST',
			);
			await submitConfirm(page);
			const resp = await respPromise;
			expect(resp.ok()).toBe(false);
			await expect(page).toHaveURL(/\/sign-up\/confirm/);
		});
	});

	test('OTP for already-joined email → fails', async ({ browser, api }) => {
		await using user = await createUserAccount(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page); // no prefill
			await fillEmail(page, user.email);
			await fillPassword(page, PASSWORD);
			await fillOtp(page, DEBUG_OTP);
			const respPromise = page.waitForResponse(
				(r) => r.url().includes('/auth/join') && r.request().method() === 'POST',
			);
			await submitConfirm(page);
			const resp = await respPromise;
			expect(resp.ok()).toBe(false);
		});
	});

	test('OTP for signup with backdated expiry → fails', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await backdateSignupOtp(pending.email, '1 hour');
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await fillPassword(page, pending.password);
			await fillOtp(page, DEBUG_OTP);
			const respPromise = page.waitForResponse(
				(r) => r.url().includes('/auth/join') && r.request().method() === 'POST',
			);
			await submitConfirm(page);
			const resp = await respPromise;
			expect(resp.ok()).toBe(false);
		});
	});
});

test.describe('confirm-signup — URL parameter handling', () => {
	test('prefilled email is shown, but cannot be changed', async ({ browser, api }) => {
		const pending = await createPendingSignup(api);
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await expect(page.locator('#email')).toHaveValue(pending.email);
			await expect(page.locator('#email')).toHaveAttribute('readonly');
		});
	});

	// The router parses a code that doesn't start with 0 as a number, which is
	// what nearly every real one looks like. The debug OTP doesn't.
	for (const code of [DEBUG_OTP, '482913']) {
		test(`the code in the link (${code}) is filled in, but not submitted`, async ({
			browser,
			api,
		}) => {
			const pending = await createPendingSignup(api);
			await withContext(browser, async (page) => {
				let fired = false;
				page.on('request', (req) => {
					if (req.url().includes('/auth/join')) fired = true;
				});
				await page.goto(
					`/sign-up/confirm?email=${encodeURIComponent(pending.email)}&otp=${code}`,
				);
				for (let i = 0; i < 6; i++) {
					await expect(page.locator(`#otp-${i}`)).toHaveValue(code[i]!);
				}
				// The code doesn't stay in the address bar. The email does, for a reload.
				await page.waitForFunction(() => !window.location.search.includes('otp='), null, {
					timeout: 5_000,
				});
				expect(page.url()).not.toContain(code);
				expect(new URL(page.url()).searchParams.get('email')).toBe(pending.email);
				await page.waitForTimeout(500);
				expect(fired).toBe(false);
			});
		});
	}

	test('no params → email input is shown and required', async ({ browser }) => {
		await withContext(browser, async (page) => {
			await openConfirmSignup(page);
			await expect(page.locator('#email')).toBeVisible();
			// Submit without an email; client validation fires.
			await fillOtp(page, DEBUG_OTP);
			// Turnstile button enable + submit; expect inline email-required alert.
			const submit = page.locator('button[type=submit]', { hasText: /^Confirm$/ });
			await expect(submit).toBeEnabled({ timeout: 15_000 });
			await submit.click();
			await expect(page.getByText(/Email is required/i)).toBeVisible();
		});
	});
});

test.describe('confirm-signup — resend', () => {
	test('"Resend Code" has to wait after a sign-up in the same tab', async ({ browser }) => {
		await withContext(browser, async (page) => {
			await openSignupPage(page);
			await fillSignupForm(page, {
				firstName: 'E2E',
				lastName: 'User',
				email: `e2euser${crypto.randomUUID().slice(0, 8)}@example.com`,
				password: PASSWORD,
			});
			await submitSignup(page);
			await expect(
				page.getByRole('button', { name: /^Resend Code in [45]:\d\d$/ }),
			).toBeDisabled({ timeout: 10_000 });
		});
	});

	test('"Resend Code" issues a fresh code after the first one expires', async ({
		browser,
		api,
	}) => {
		const pending = await createPendingSignup(api);
		await backdateSignupOtp(pending.email, '1 hour');
		await withContext(browser, async (page) => {
			await openConfirmSignup(page, pending.email);
			await page.getByRole('button', { name: /Resend Code/ }).click();
			// It can't tell whether a code was really sent, so it doesn't claim that.
			await expect(
				page.getByText(/If your last code is more than 5 minutes old/i),
			).toBeVisible({ timeout: 10_000 });
			await expect(page.getByRole('button', { name: /^Resend Code in/ })).toBeDisabled();
			await fillPassword(page, pending.password);
			await fillOtp(page, DEBUG_OTP);
			await submitConfirm(page);
			await waitForLoggedIn(page);
		});
	});
});
