import { test, expect, newContext } from '@/prelude';

// TanStack parses search values as JSON, so a link can turn any of them into an
// object, whose `t` Solid's server renderer prints as HTML. Each page has to
// treat such a value as missing.

const crafted = encodeURIComponent('{"t":"<b>crafted</b>"}');

const cases: { page: string; path: string; shows: string }[] = [
	{
		page: 'sign-up code page',
		path: `/sign-up/confirm?email=${crafted}`,
		shows: 'Enter the 6-digit code we emailed you.',
	},
	{
		page: 'GitHub sign-up page',
		path: `/sign-up/github?setupToken=token&email=${crafted}`,
		shows: 'your GitHub email',
	},
	{
		page: 'invite page',
		path: `/accept-invite?inviteId=${crypto.randomUUID().replaceAll('-', '')}&email=${crafted}`,
		shows: 'the email address the invite was sent to',
	},
];

test.describe('navigation > search params [UI]', () => {
	for (const { page: name, path, shows } of cases) {
		test(`the ${name} ignores an object`, async ({ browser }) => {
			const context = await newContext(browser);
			const page = await context.newPage();
			try {
				await page.goto(path, { waitUntil: 'domcontentloaded' });
				await expect(page.getByText(shows)).toBeVisible({ timeout: 10_000 });
				await expect(page.getByText('crafted')).toHaveCount(0);
			} finally {
				await context.close();
			}
		});
	}
});
