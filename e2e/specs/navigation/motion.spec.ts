import {
	test,
	expect,
	newContext,
	addMemberToWorkspace,
	createRoleAPI,
	createUserAccount,
	createUserWithWorkspace,
	createUserWithWorkspaces,
	expectUrl,
	getOwnUserId,
	getPermissionId,
	loginAs,
	setUserRolesAPI,
} from '@/prelude';
import type { ApiClient, UserHandle } from '@/prelude';
import { seedMachineType } from '@/helpers/db';
import { createDeploymentAPI } from '@/helpers/deployment-api';
import { addDomainAPI, listDomainsAPI } from '@/helpers/domain-api';
import { createContainerRepo } from '@/helpers/registry';
import { createRunnerAPI } from '@/helpers/runner-api';
import {
	deploymentRow,
	detailStatus,
	envKeys,
	environmentTab,
	openDeploymentList,
	openDeploymentDetail,
	startButton,
	unsavedChangesNote,
	updateButton,
} from '@/helpers/ui/deployment';
import { domainRow, openDomainDetail, openDomainList, verifyButton } from '@/helpers/ui/domain';
import { fillLoginForm, openLoginPage } from '@/helpers/ui/login';
import { logoutButton, userMenuButton } from '@/helpers/ui/profile';
import { holdRequests } from '@/helpers/ui/requests';
import { clickDeleteRole, openRolesList } from '@/helpers/ui/role';
import {
	closeNewRunnerTokenDialog,
	deploymentsTab,
	openRunnerDetail,
	readNewRunnerToken,
	regenerateToken,
} from '@/helpers/ui/runner';
import { clickSwitcherWorkspace, openWorkspaceSwitcher } from '@/helpers/ui/workspace';

// The dashboard's motion must never get in the way: what is closing can't be
// used, what is loading leaves what was there in place, and a page shows what is
// already known about an item without acting on it. These check what ends up on
// the page. Where the motion itself matters, its animations are read in the page
// rather than timed.

type Page = import('@playwright/test').Page;
type Browser = import('@playwright/test').Browser;

async function withPage(
	browser: Browser,
	user: UserHandle,
	workspaceId: string,
	fn: (page: Page) => Promise<void>,
): Promise<void> {
	const context = await newContext(browser, user.clientIp);
	await loginAs(context, user, { workspaceId });
	const page = await context.newPage();
	try {
		await fn(page);
	} finally {
		await context.close();
	}
}

async function createDeployment(
	api: ApiClient,
	user: UserHandle & { workspaceId: string },
	environmentVariables?: Record<string, string>,
) {
	await seedMachineType();
	const runner = await createRunnerAPI(api, user, user.workspaceId);
	const repo = await createContainerRepo(api, user, user.workspaceId);
	return createDeploymentAPI(api, user, user.workspaceId, {
		repositoryId: repo.id,
		runnerId: runner.id,
		environmentVariables,
	});
}

/** The page's heading for an item: the last breadcrumb. */
const heading = (page: Page, name: string) => page.getByRole('heading', { name, exact: true });

const sidebarLink = (page: Page, name: string) =>
	page.getByRole('navigation').getByRole('link', { name, exact: true });

const deleteButton = (page: Page) => page.getByRole('button', { name: 'Delete', exact: true });

test.describe('motion > dialogs [UI]', () => {
	for (const reducedMotion of ['no-preference', 'reduce'] as const) {
		const title = reducedMotion === 'reduce' ? 'with reduced motion' : 'with motion';

		test(`a closed dialog leaves the page, and its token with it, ${title}`, async ({
			browser,
			api,
		}) => {
			await using user = await createUserWithWorkspace(api);
			const runner = await createRunnerAPI(api, user, user.workspaceId);
			await withPage(browser, user, user.workspaceId, async (page) => {
				await page.emulateMedia({ reducedMotion });
				await openRunnerDetail(page, runner.id);
				await regenerateToken(page, runner.name);
				const token = await readNewRunnerToken(page);

				await closeNewRunnerTokenDialog(page);
				await expect(page.getByRole('dialog')).toHaveCount(0);
				expect(await page.content()).not.toContain(token);

				// The page behind can be used again.
				await deleteButton(page).click();
				await expect(page.getByRole('dialog')).toBeVisible();
			});
		});
	}

	test('pressing Enter again on a confirm deletes once and leaves the dialog closed', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const viewId = await getPermissionId(
			api,
			user.accessToken,
			user.workspaceId,
			user.clientIp,
			'viewRoles',
		);
		const name = `twice-${crypto.randomUUID().slice(0, 8)}`;
		await createRoleAPI(api, user, user.workspaceId, { name, permissions: [viewId] });
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openRolesList(page);
			const deletes = await holdRequests(page, 'DELETE', /\/rbac\/role\//);
			await clickDeleteRole(page, name);
			const dialog = page.getByRole('dialog', { name: `Delete Role "${name}"` });
			await dialog.getByRole('textbox').fill(name);

			// While the role is being deleted.
			await page.keyboard.press('Enter');
			await page.keyboard.press('Enter');
			await expect.poll(deletes.count).toBe(1);

			// While the dialog closes, which is slowed down to be sure to hit it. The
			// list is held back, since the dialog goes along with the role's row.
			const list = await holdRequests(page, 'GET', /\/rbac\/role\?/);
			await page.addStyleTag({ content: '* { animation-duration: 1s !important; }' });
			deletes.release();
			await expect(page.locator('[inert]').getByRole('dialog')).toHaveCount(1);
			await page.keyboard.press('Enter');

			// And once it has closed, before the role is gone from the list.
			await expect(page.getByRole('dialog')).toHaveCount(0);
			await page.keyboard.press('Enter');
			list.release();
			await expect(page.getByRole('row').filter({ hasText: name })).toHaveCount(0);
			await expect(page.getByRole('dialog')).toHaveCount(0);
			expect(deletes.count()).toBe(1);
		});
	});

	test('Escape closes a dialog and puts the focus back on the button that opened it', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const domain = await addDomainAPI(api, user, user.workspaceId);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDomainDetail(page, domain.id);
			await deleteButton(page).click();
			const dialog = page.getByRole('dialog', { name: 'Delete Domain' });
			await expect(dialog.getByRole('textbox')).toBeFocused();

			await page.keyboard.press('Escape');
			await expect(dialog).toHaveCount(0);
			await expect(deleteButton(page)).toBeFocused();
		});
	});
});

test.describe('motion > opening an item from its list [UI]', () => {
	test('shows its name at once, and its buttons once the details are in', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const domain = await addDomainAPI(api, user, user.workspaceId);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDomainList(page);
			const details = await holdRequests(page, 'GET', new RegExp(`/domain/${domain.id}$`));
			await domainRow(page, domain.domain).click();

			await expect(heading(page, domain.domain)).toBeVisible();
			await expect(page.getByText('Loading domain...')).toBeVisible();
			// Without the details, a delete couldn't check the name typed to confirm it.
			await expect(deleteButton(page)).toHaveCount(0);
			await expect(verifyButton(page)).toHaveCount(0);

			details.release();
			await expect(deleteButton(page)).toBeVisible();
			await expect(verifyButton(page)).toBeVisible();
		});
	});

	test('takes the name and status away again when the details fail', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const deployment = await createDeployment(api, user);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDeploymentList(page);
			const details = await holdRequests(
				page,
				'GET',
				new RegExp(`/deployment/${deployment.id}$`),
			);
			await deploymentRow(page, deployment.name).click();

			await expect(heading(page, deployment.name)).toBeVisible();
			await expect(detailStatus(page, 'Runner offline')).toBeVisible();
			await expect(deleteButton(page)).toHaveCount(0);
			await expect(startButton(page)).toHaveCount(0);

			// It's retried a few times first.
			details.fail();
			await expect(page.getByText(/^Error loading deployment/)).toBeVisible({
				timeout: 15_000,
			});
			await expect(heading(page, deployment.name)).toHaveCount(0);
			await expect(detailStatus(page, 'Runner offline')).toHaveCount(0);

			details.release();
			await page.getByRole('button', { name: 'Retry', exact: true }).click();
			await expect(heading(page, deployment.name)).toBeVisible();
			await expect(deleteButton(page)).toBeVisible();
		});
	});

	test('takes the name away from a member who has just lost access to it', async ({
		browser,
		api,
	}) => {
		await using owner = await createUserWithWorkspace(api);
		await using member = await createUserAccount(api);
		const deployment = await createDeployment(api, owner);
		const roleWith = async (permission: string) => {
			const id = await getPermissionId(
				api,
				owner.accessToken,
				owner.workspaceId,
				owner.clientIp,
				permission,
			);
			return createRoleAPI(api, owner, owner.workspaceId, {
				name: `role-${crypto.randomUUID().slice(0, 8)}`,
				permissions: [id],
			});
		};
		const viewer = await roleWith('deployment::view');
		const other = await roleWith('viewRoles');
		await addMemberToWorkspace(api, owner, owner.workspaceId, member, [viewer.id]);

		await withPage(browser, member, owner.workspaceId, async (page) => {
			await openDeploymentList(page);
			await expect(deploymentRow(page, deployment.name)).toBeVisible();
			await setUserRolesAPI(api, owner, owner.workspaceId, await getOwnUserId(api, member), [
				other.id,
			]);

			await deploymentRow(page, deployment.name).click();
			await expect(heading(page, deployment.name)).toBeVisible();
			await expect(page.getByText(/^Error loading deployment/)).toBeVisible({
				timeout: 15_000,
			});
			await expect(page.getByText(deployment.name)).toHaveCount(0);
		});
	});
});

test.describe('motion > between pages [UI]', () => {
	/**
	 * Does something that changes the page, and returns how its content came in: the
	 * offsets it moved from, `none` for a fade, or what a view transition moved.
	 */
	async function motionOf(page: Page, navigate: () => Promise<void>): Promise<string[]> {
		type Recorder = { motions: string[]; isRecording?: boolean };
		await page.evaluate(() => {
			const recorder = window as unknown as Recorder;
			recorder.motions = [];
			if (recorder.isRecording) return;
			recorder.isRecording = true;

			const animate = Element.prototype.animate;
			Element.prototype.animate = function (keyframes, options) {
				const [first] = keyframes as Keyframe[];
				if (this.closest('[data-scroll-area]')) recorder.motions.push(`${first.translate}`);
				return animate.call(this, keyframes, options);
			};
			const start = document.startViewTransition;
			document.startViewTransition = function (...args) {
				const transition = start.apply(this, args);
				void transition.ready.then(() => {
					for (const animation of document.getAnimations()) {
						const target = (animation.effect as KeyframeEffect).pseudoElement;
						if (target?.startsWith('::view-transition-group')) {
							recorder.motions.push(target);
						}
					}
				});
				return transition;
			};
		});
		await navigate();
		const motions = () =>
			page.evaluate(() => [...new Set((window as unknown as Recorder).motions)].sort());
		await expect.poll(async () => (await motions()).length).toBeGreaterThan(0);
		// Long enough for a second motion to show up, if one were to play on top.
		await page.waitForTimeout(300);
		// What a page still has to load fades in by itself afterwards.
		const all = await motions();
		const moves = all.filter((motion) => motion !== 'none');
		return moves.length > 0 ? moves : all;
	}

	test('pages slide the way their items go in the sidebar, and back again', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDomainList(page);

			const secrets = () => sidebarLink(page, 'Secrets').click();
			expect(await motionOf(page, secrets)).toEqual(['0 14px']);
			const runners = () => sidebarLink(page, 'Runners').click();
			expect(await motionOf(page, runners)).toEqual(['0 -14px']);

			await expectUrl(page, /\/runners$/);
			const goBack = async () => void (await page.goBack());
			expect(await motionOf(page, goBack)).toEqual(['0 14px']);
			await expectUrl(page, /\/secrets$/);
		});
	});

	test('a page inside another slides in from the side, and the profile fades', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDomainList(page);

			const add = () => page.getByRole('link', { name: 'Add Domain', exact: true }).click();
			expect(await motionOf(page, add)).toEqual(['20px 0']);
			const domains = () => sidebarLink(page, 'Domains').click();
			expect(await motionOf(page, domains)).toEqual(['-20px 0']);

			await userMenuButton(page).click();
			const profile = () => page.locator('a[href="/profile"]').click();
			expect(await motionOf(page, profile)).toEqual(['none']);
		});
	});

	test('workspace settings tabs bring in their content like other tabs', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.goto('/workspace', { waitUntil: 'domcontentloaded' });
			const members = page.getByRole('link', { name: 'Members', exact: true });
			const motions = await motionOf(page, () => members.click());

			await expectUrl(page, /\/workspace\/members$/);
			expect(motions).toContain('0 10px');
			expect(motions).not.toContain('20px 0');
		});
	});

	test("only an item's name moves between its list and its page, not its status", async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const deployment = await createDeployment(api, user);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDeploymentList(page);
			const nameAndPage = [
				'::view-transition-group(morph-name)',
				'::view-transition-group(page)',
			];
			const open = () => deploymentRow(page, deployment.name).click();
			expect(await motionOf(page, open)).toEqual(nameAndPage);
			await expect(detailStatus(page, 'Runner offline')).toBeVisible();

			const goBack = async () => void (await page.goBack());
			expect(await motionOf(page, goBack)).toEqual(nameAndPage);
			await expect(deploymentRow(page, deployment.name)).toBeVisible();
		});
	});
});

test.describe('motion > lists [UI]', () => {
	test("a list that can't load says so, instead of looking empty", async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const domain = await addDomainAPI(api, user, user.workspaceId);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.goto('/runners', { waitUntil: 'domcontentloaded' });
			const list = await holdRequests(page, 'GET', /\/domain$/);
			list.fail();
			await sidebarLink(page, 'Domains').click();

			// It's retried a few times first.
			await expect(page.getByText(/^Error loading domains/)).toBeVisible({ timeout: 15_000 });
			await expect(page.getByText('No Domains Added')).toHaveCount(0);

			list.release();
			await page.getByRole('button', { name: 'Retry', exact: true }).click();
			await expect(domainRow(page, domain.domain)).toBeVisible();
		});
	});

	test('on a phone, tapping the ID on a card leaves the list open', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const deployment = await createDeployment(api, user);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.setViewportSize({ width: 390, height: 844 });
			await page.goto('/deployments', { waitUntil: 'domcontentloaded' });
			const card = page.getByRole('button', { name: `Open deployment ${deployment.name}` });

			await card.getByText(deployment.id).click();
			await page.waitForTimeout(500);
			await expectUrl(page, /\/deployments$/);

			await card.getByText(deployment.name, { exact: true }).click();
			await expectUrl(page, new RegExp(`/deployments/${deployment.id}`));
		});
	});

	test('changing page keeps the old rows until the new ones arrive', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		for (let i = 0; i < 3; i++) await addDomainAPI(api, user, user.workspaceId);
		const namesOn = async (page: number) => {
			const query = `?page=${page}&count=2`;
			const { domains } = await listDomainsAPI(api, user, user.workspaceId, query);
			return domains.map((domain) => domain.name);
		};
		const [first, second] = await namesOn(0);
		const [third] = await namesOn(1);

		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.goto('/domains?count=2', { waitUntil: 'domcontentloaded' });
			await expect(domainRow(page, first)).toBeVisible();

			const nextPage = await holdRequests(page, 'GET', /\/domain\?page=1&count=2$/);
			await page.getByRole('button', { name: 'Page 2', exact: true }).click();
			await expect.poll(nextPage.count).toBe(1);
			await expect(domainRow(page, first)).toBeVisible();
			await expect(domainRow(page, second)).toBeVisible();

			nextPage.release();
			await expect(domainRow(page, third)).toBeVisible();
			await expect(domainRow(page, first)).toHaveCount(0);
			await expect(domainRow(page, second)).toHaveCount(0);
		});
	});

	test("switching workspace never shows the previous one's rows", async ({ browser, api }) => {
		const suffix = crypto.randomUUID().slice(0, 8);
		await using user = await createUserWithWorkspaces(api, [`old-${suffix}`, `new-${suffix}`]);
		const [before, after] = user.workspaces;
		const oldDomain = await addDomainAPI(api, user, before.id);
		const newDomain = await addDomainAPI(api, user, after.id);
		await withPage(browser, user, before.id, async (page) => {
			await openDomainList(page);
			await expect(domainRow(page, oldDomain.domain)).toBeVisible();

			const list = await holdRequests(page, 'GET', new RegExp(`/${after.id}/domain$`));
			await openWorkspaceSwitcher(page);
			await clickSwitcherWorkspace(page, after.name);
			await expect(page.getByText('Loading domains...')).toBeVisible();
			await expect(page.getByText(oldDomain.domain)).toHaveCount(0);

			list.release();
			await expect(domainRow(page, newDomain.domain)).toBeVisible();
			await expect(page.getByText(oldDomain.domain)).toHaveCount(0);
		});
	});

	test('Enter on a copy button copies, and only Enter on the row opens it', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const deployment = await createDeployment(api, user);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
			await openDeploymentList(page);
			const row = page.getByRole('row').filter({ hasText: deployment.name });

			await row.getByRole('button', { name: 'Copy', exact: true }).press('Enter');
			await expect(row.getByRole('button', { name: 'Copied!', exact: true })).toBeVisible();
			expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(deployment.id);
			await expectUrl(page, /\/deployments$/);

			await row.press('Enter');
			await expectUrl(page, new RegExp(`/deployments/${deployment.id}`));
		});
	});
});

test.describe('motion > forms [UI]', () => {
	test('a failed save shows an error without marking the name as wrong', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await page.goto('/domains/new', { waitUntil: 'domcontentloaded' });
			const domain = page.locator('#domain-name');
			const save = page.locator('form').getByRole('button', { name: /^Add/ });

			await save.click();
			await expect(page.getByText('Domain is required.')).toBeVisible();
			await expect(domain).toHaveAttribute('aria-invalid', 'true');

			const request = await holdRequests(page, 'POST', /\/domain$/);
			request.fail();
			await domain.fill('example.com');
			await save.click();
			await expect(page.getByText('Failed to add domain. Please try again.')).toBeVisible();
			await expect(domain).not.toHaveAttribute('aria-invalid');
		});
	});
});

test.describe('motion > tabs [UI]', () => {
	test('menus and dialogs open while a tab is still loading', async ({ browser, api }) => {
		await using user = await createUserWithWorkspace(api);
		const runner = await createRunnerAPI(api, user, user.workspaceId);
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openRunnerDetail(page, runner.id, 'info');
			await expect(deleteButton(page)).toBeVisible();
			const deployments = await holdRequests(page, 'GET', /\/deployment\?search/);
			await deploymentsTab(page).click();
			const loading = page.getByText('Loading deployments...');
			await expect(loading).toBeVisible();

			await userMenuButton(page).click();
			await expect(logoutButton(page)).toBeVisible();
			await page.keyboard.press('Escape');
			await expect(logoutButton(page)).toHaveCount(0);

			await deleteButton(page).click();
			await expect(page.getByRole('dialog')).toBeVisible();
			await expect(loading).toBeVisible();

			deployments.release();
			await expect(loading).toHaveCount(0);
			await expect(page.getByRole('dialog')).toBeVisible();
		});
	});
});

test.describe('motion > browser history [UI]', () => {
	test("jumping back to another deployment's Configuration tab shows no unsaved changes", async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		const first = await createDeployment(api, user, { FIRST: '1' });
		const second = await createDeployment(api, user, { SECOND: '2' });
		await withPage(browser, user, user.workspaceId, async (page) => {
			await openDeploymentDetail(page, first.id, 'environment');
			await expect.poll(() => envKeys(page)).toEqual(['FIRST', '']);

			await page.getByRole('link', { name: 'Deployments', exact: true }).first().click();
			await deploymentRow(page, second.name).click();
			await environmentTab(page).click();
			await expect.poll(() => envKeys(page)).toEqual(['SECOND', '']);

			// Past the list and the second one's Metrics tab, in a single step.
			await page.evaluate(() => history.go(-3));
			await expectUrl(page, new RegExp(`/deployments/${first.id}`));
			await expect.poll(() => envKeys(page)).toEqual(['FIRST', '']);
			await expect(unsavedChangesNote(page)).toHaveCount(0);
			await expect(updateButton(page)).toBeDisabled();
		});
	});

	test('a new page starts at the top, and going back returns to where the list was', async ({
		browser,
		api,
	}) => {
		await using user = await createUserWithWorkspace(api);
		await withPage(browser, user, user.workspaceId, async (page) => {
			// Low enough for the role's own page to scroll as well.
			await page.setViewportSize({ width: 1280, height: 400 });
			// The built-in roles alone don't fit on the screen.
			await openRolesList(page);
			const area = page.locator('[data-scroll-restoration-id="page"]');
			const scrolledTo = () => area.evaluate((element) => element.scrollTop);
			const lastRow = page.getByRole('row').last();
			await lastRow.scrollIntoViewIfNeeded();
			await expect.poll(scrolledTo).toBeGreaterThan(400);
			const position = await scrolledTo();

			await lastRow.getByRole('link', { name: 'Manage Role', exact: true }).click();
			await expect(page.getByPlaceholder('Enter Name')).toBeVisible();
			await expect.poll(scrolledTo).toBe(0);

			await page.goBack();
			await expect(lastRow).toBeInViewport();
			await expect.poll(scrolledTo).toBe(position);
		});
	});
});

test.describe('motion > logged out pages [UI]', () => {
	const EMAIL = 'someone@example.com';

	/**
	 * Follows a link from one logged out page to another. Measures the card and the
	 * email field in it before, in the new page's first frame, and once at rest.
	 */
	const followLink = (page: Page, href: string, newField: string) =>
		page.evaluate(
			async ([href, newField]) => {
				const measure = () => {
					const card = document.querySelector('form')!.getBoundingClientRect();
					const email = document.querySelector('#email')!.getBoundingClientRect();
					return { height: card.height, emailTop: email.top - card.top };
				};
				const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

				const before = measure();
				document.querySelector<HTMLElement>(`a[href="${href}"]`)!.click();
				while (!document.querySelector(newField)) await nextFrame();

				const card = document.querySelector('form')!;
				// All but the submit button's spinner, which never ends.
				const animations = card
					.getAnimations({ subtree: true })
					.filter(
						(animation) => animation.effect!.getComputedTiming().endTime !== Infinity,
					);
				for (const animation of animations) {
					animation.pause();
					animation.currentTime = 0;
				}
				const first = measure();
				for (const animation of animations) animation.finish();
				await nextFrame();
				const { overflow, height } = card.style;
				return { before, first, atRest: measure(), leftover: overflow + height };
			},
			[href, newField],
		);

	test('the email you typed comes along to sign-up and forgot password, not the password', async ({
		browser,
	}) => {
		const context = await newContext(browser);
		const page = await context.newPage();
		try {
			await openLoginPage(page);
			await fillLoginForm(page, { email: EMAIL, password: 'E2eTest!1Password' });

			await page.getByRole('link', { name: 'Sign Up', exact: true }).click();
			await expect(page.locator('#first-name')).toBeVisible();
			await expect(page.locator('#email')).toHaveValue(EMAIL);
			await expect(page.locator('#password')).toHaveValue('');
			await expect(page.locator('#confirm-password')).toHaveValue('');

			await page.getByRole('link', { name: 'Login', exact: true }).click();
			await expect(page.locator('#email')).toHaveValue(EMAIL);
			await expect(page.locator('#password')).toHaveValue('');

			await page.getByRole('link', { name: 'Forgot password?', exact: true }).click();
			await expect(page.locator('#password')).toHaveCount(0);
			await expect(page.locator('#email')).toHaveValue(EMAIL);
		} finally {
			await context.close();
		}
	});

	test('going to sign-up, the card grows and the email field moves to its new place', async ({
		browser,
	}) => {
		const context = await newContext(browser);
		const page = await context.newPage();
		try {
			await openLoginPage(page);
			await expect(page.getByRole('button', { name: 'Login', exact: true })).toBeEnabled();
			const { before, first, atRest, leftover } = await followLink(
				page,
				'/sign-up',
				'#first-name',
			);

			expect(first.height).toBeCloseTo(before.height, 0);
			expect(first.emailTop).toBeCloseTo(before.emailTop, 0);
			expect(atRest.height).toBeGreaterThan(before.height);
			expect(atRest.emailTop).toBeGreaterThan(before.emailTop);
			expect(leftover).toBe('');
		} finally {
			await context.close();
		}
	});

	test('with reduced motion, nothing moves on the way to sign-up', async ({ browser }) => {
		const context = await newContext(browser);
		const page = await context.newPage();
		try {
			await page.emulateMedia({ reducedMotion: 'reduce' });
			await openLoginPage(page);
			await expect(page.getByRole('button', { name: 'Login', exact: true })).toBeEnabled();
			const { first, atRest, leftover } = await followLink(page, '/sign-up', '#first-name');

			expect(first).toEqual(atRest);
			expect(leftover).toBe('');
		} finally {
			await context.close();
		}
	});
});
