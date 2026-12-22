import { test, expect, newContext, createUserWithWorkspace, loginAs } from '@/prelude';
import { seedMachineType } from '@/helpers/db';
import { expectToast } from '@/helpers/ui/workspace';
import { createContainerRepo } from '@/helpers/registry';
import { createRunnerAPI } from '@/helpers/runner-api';
import { createDeploymentAPI, getDeploymentInfoAPI } from '@/helpers/deployment-api';
import { createSecretAPI, findSecretByName, randomSecretName } from '@/helpers/secret-api';
import {
	openDeploymentDetail,
	environmentTab,
	infoTab,
	updateButton,
	unsavedChangesNote,
	fillFirstEnv,
	convertEnv,
	convertModalHeading,
	convertNameInput,
	convertValueInput,
	convertNameRequiredError,
	convertSubmitButton,
	envSecretHint,
	envSecretPicker,
	valueTypeToggle,
	envFileEditorHeading,
	envFileEditorLines,
	openEnvFileEditor,
	replaceEnvFileText,
	envFileSaveButton,
	envFileDiscardButton,
	uploadEnvFile,
	openFileInEnvEditor,
	envFileSuggestions,
} from '@/helpers/ui/deployment';

// Environment variables live on the deployment's "Configuration" tab. The API
// contract for env vars (replace-vs-keep, cross-workspace secret refs) is
// covered in the Rust suite (api/tests/api/workspace/deployment/mod.rs); here
// we cover the UI: the tab saves, values that look like credentials are
// flagged, converting one turns its row into a secret reference, and Update
// only enables once there is something to save.

test.beforeAll(async () => {
	await seedMachineType();
});

async function setup(api: import('@/prelude').ApiClient, opts: Record<string, unknown> = {}) {
	const user = await createUserWithWorkspace(api);
	const runner = await createRunnerAPI(api, user, user.workspaceId);
	const repo = await createContainerRepo(api, user, user.workspaceId);
	const dep = await createDeploymentAPI(api, user, user.workspaceId, {
		repositoryId: repo.id,
		runnerId: runner.id,
		...opts,
	});
	return { user, dep };
}

test.describe('deployment > environment [UI]', () => {
	test('the environment tab saves a new variable', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await expect(environmentTab(page)).toBeVisible();

			await fillFirstEnv(page, 'LOG_LEVEL', 'debug');
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ LOG_LEVEL: 'debug' });
		} finally {
			await context.close();
		}
	});

	// A vendor token secretlint knows about is named in its own words.
	test('a recognised credential is flagged with the rule that matched', async ({
		browser,
		api,
	}) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await fillFirstEnv(page, 'DB_URL', 'postgresql://user:hunter2@localhost:5432/app');

			// The lint is debounced and its rules are a lazily-imported chunk.
			const hint = envSecretHint(
				page,
				/^PostgreSQL connection string - visible to viewers\. Store as secret\?$/,
			);
			await expect(hint).toBeVisible({ timeout: 15_000 });
			// The warning colour carries it; there's no icon beside the text.
			await expect(hint.locator('xpath=..').locator('svg')).toHaveCount(0);

			// The hint and its Convert button end where the value field does.
			const field = await page
				.locator('input[placeholder="Enter Env Value"]')
				.first()
				.locator('xpath=..')
				.boundingBox();
			const convert = await page.getByRole('button', { name: /^Convert$/ }).boundingBox();
			expect(Math.abs(field!.x + field!.width - (convert!.x + convert!.width))).toBeLessThan(
				4,
			);
		} finally {
			await context.close();
		}
	});

	// Ordinary configuration must stay quiet, or the hint gets ignored.
	test('ordinary configuration is not flagged', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await fillFirstEnv(page, 'NODE_ENV', 'production');

			// Wait past the lint debounce before asserting the absence.
			await page.waitForTimeout(2_000);
			await expect(envSecretHint(page, /visible to viewers/)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});

	// A real-shaped OpenAI project key is named as one, not just "possible secret".
	// Built at runtime so no key-shaped literal sits in the repo for secret
	// scanners to trip on.
	test('an OpenAI key is named as one', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			const key = ['sk', 'proj', 'a1'.repeat(37) + 'T3Blbk' + 'FJ' + 'b2'.repeat(37)].join(
				'-',
			);
			await fillFirstEnv(page, 'OPENAI_API_KEY', key);
			await expect(
				envSecretHint(page, /^OpenAI API token - visible to viewers\. Store as secret\?$/),
			).toBeVisible({
				timeout: 15_000,
			});
		} finally {
			await context.close();
		}
	});

	// Flipping a row to Secret only swaps the editor; its plain value stays until
	// a secret is picked. Saving then must be blocked, not store the value as
	// plaintext behind a secret picker.
	test('a row switched to Secret without picking one blocks the save', async ({
		browser,
		api,
	}) => {
		const { user, dep } = await setup(api, { environmentVariables: { DB_PASS: 'hunter2' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await valueTypeToggle(page, 'Secret').click();

			await expect(envSecretPicker(page)).toBeVisible({ timeout: 15_000 });
			await expect(page.getByText('Pick a secret', { exact: true })).toBeVisible();
			await expect(updateButton(page)).toBeDisabled();

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ DB_PASS: 'hunter2' });
		} finally {
			await context.close();
		}
	});

	test('converting a value turns the row into a secret reference', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const secretName = randomSecretName();
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			// Converting is per variable, from the row's hint; there's no bulk button.
			await expect(page.getByRole('button', { name: /Convert to secrets/i })).toHaveCount(0);
			await fillFirstEnv(page, 'API_TOKEN', 's3cr3t-value-goes-here');
			await expect(
				envSecretHint(page, /^Possible secret - visible to viewers\. Convert to secret\?$/),
			).toBeVisible({
				timeout: 15_000,
			});

			await convertEnv(page);
			await expect(convertModalHeading(page)).toBeVisible();
			// Name opens blank — a secret's name is the user's to choose.
			await expect(convertNameInput(page)).toHaveValue('');
			// The value is carried over from the row.
			await expect(convertValueInput(page)).toHaveValue('s3cr3t-value-goes-here');

			await convertNameInput(page).fill(secretName);
			await convertSubmitButton(page).click();

			// The secret exists now, but the deployment isn't saved yet — both
			// the toast and the note beside Update say so.
			await expectToast(page, /^Secret created\. Update the deployment to start using it\.$/);
			await expect(unsavedChangesNote(page)).toBeVisible();

			// The row is now a reference, so its value input is replaced by a picker.
			await expect(envSecretPicker(page)).toBeVisible({ timeout: 15_000 });
			await expect(valueTypeToggle(page, 'Secret')).toHaveAttribute('aria-checked', 'true');

			// The secret exists in the workspace under the chosen name.
			const secret = await findSecretByName(api, user, user.workspaceId, secretName);
			expect(secret).toBeDefined();

			// Saving persists the reference rather than the literal value.
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ API_TOKEN: { fromSecret: secret!.id } });
		} finally {
			await context.close();
		}
	});

	test('a variable cannot be converted without a name', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await fillFirstEnv(page, 'API_TOKEN', 's3cr3t-value-goes-here');
			await convertEnv(page);

			// No nagging until the user tries to convert.
			await expect(convertNameRequiredError(page)).toHaveCount(0);

			// Submitting with a blank name is a no-op — the modal stays put.
			await convertSubmitButton(page).click();
			await expect(convertNameRequiredError(page)).toBeVisible();
			await expect(convertModalHeading(page)).toBeVisible();
		} finally {
			await context.close();
		}
	});

	// A key that already names a secret can't be converted again, so the row is
	// left alone rather than offered.
	test('a key matching an existing secret name is not offered for conversion', async ({
		browser,
		api,
	}) => {
		const { user, dep } = await setup(api);
		const name = randomSecretName();
		await createSecretAPI(api, user, user.workspaceId, name, 'already-stored');

		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await fillFirstEnv(page, name, 'postgresql://user:hunter2@localhost:5432/app');

			await page.waitForTimeout(2_000);
			await expect(envSecretHint(page, /visible to viewers/)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});

	test('the per-row Convert opens the modal for that variable', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await fillFirstEnv(page, 'DB_URL', 'postgresql://user:hunter2@localhost:5432/app');
			await expect(envSecretHint(page, /connection string/i)).toBeVisible({
				timeout: 15_000,
			});

			await convertEnv(page);
			await expect(page.getByText('DB_URL', { exact: true }).last()).toBeVisible();
			await expect(convertValueInput(page)).toHaveValue(
				'postgresql://user:hunter2@localhost:5432/app',
			);
		} finally {
			await context.close();
		}
	});

	// Nothing to save means nothing to click: Update enables on the first edit,
	// with a note beside it, and disables again once the edit is undone.
	test('Update only enables while there are unsaved changes', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			const value = page.locator('input[placeholder="Enter Env Value"]').first();
			await expect(value).toHaveValue('info', { timeout: 15_000 });
			await expect(updateButton(page)).toBeDisabled();
			await expect(unsavedChangesNote(page)).toHaveCount(0);

			await value.fill('debug');
			await expect(updateButton(page)).toBeEnabled();
			await expect(unsavedChangesNote(page)).toBeVisible();

			await value.fill('info');
			await expect(updateButton(page)).toBeDisabled();
			await expect(unsavedChangesNote(page)).toHaveCount(0);

			// Saving settles it back to disabled.
			await value.fill('debug');
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);
			await expect(updateButton(page)).toBeDisabled();
			await expect(unsavedChangesNote(page)).toHaveCount(0);
		} finally {
			await context.close();
		}
	});

	// A refresh only asks for confirmation while there's something to lose.
	test('refreshing only prompts while there are unsaved changes', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			const value = page.locator('input[placeholder="Enter Env Value"]').first();
			await expect(value).toHaveValue('info', { timeout: 15_000 });

			const dialogs: string[] = [];
			page.on('dialog', async (dialog) => {
				dialogs.push(dialog.type());
				await dialog.accept();
			});

			// Browsers only show the unload prompt after a user gesture, so
			// interact before each reload for the check to mean anything.
			await value.click();
			await page.reload();
			await expect(value).toHaveValue('info', { timeout: 15_000 });
			expect(dialogs).toEqual([]);

			await value.fill('debug');
			await page.reload();
			expect(dialogs).toEqual(['beforeunload']);
		} finally {
			await context.close();
		}
	});

	// Config files are part of what the container starts with, so they sit with
	// the env vars on Configuration rather than on Info.
	test('config files live on the Configuration tab', async ({ browser, api }) => {
		const { user, dep } = await setup(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await expect(
				page.getByRole('heading', { name: 'Config Files', exact: true }),
			).toBeVisible({
				timeout: 15_000,
			});
			await expect(page.locator('input[name="deployment-config-filename"]')).toHaveCount(1);

			await infoTab(page).click();
			await expect(page.locator('input[name="deployment-name"]')).toBeVisible({
				timeout: 15_000,
			});
			await expect(page.locator('input[name="deployment-config-filename"]')).toHaveCount(0);
		} finally {
			await context.close();
		}
	});
});

// "Edit as a file" opens the variables as one .env file in Monaco. Unlike the
// upload, saving replaces them, so a removed line is a removed variable. A
// secret-backed one is KEY=<secret:ID>, and typing that points a key at it.
test.describe('deployment > environment > edit as a file [UI]', () => {
	// A deployment with one plain variable and one backed by a secret.
	async function setupWithSecretVar(api: import('@/prelude').ApiClient) {
		const user = await createUserWithWorkspace(api);
		const secretName = randomSecretName();
		const secret = await createSecretAPI(
			api,
			user,
			user.workspaceId,
			secretName,
			'stored-value',
		);
		const runner = await createRunnerAPI(api, user, user.workspaceId);
		const repo = await createContainerRepo(api, user, user.workspaceId);
		const dep = await createDeploymentAPI(api, user, user.workspaceId, {
			repositoryId: repo.id,
			runnerId: runner.id,
			environmentVariables: { LOG_LEVEL: 'info', API_TOKEN: { fromSecret: secret.id } },
		});
		return { user, dep, secretId: secret.id, secretName };
	}

	test('saving replaces the variables, removed ones included', async ({ browser, api }) => {
		const { user, dep } = await setup(api, {
			environmentVariables: { LOG_LEVEL: 'info', OLD_FLAG: 'on' },
		});
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await expect(envFileEditorLines(page)).toContainText('OLD_FLAG=on');
			// Two variables, then an empty line to type the next one on.
			await expect(page.locator('.monaco-editor .line-numbers')).toHaveCount(3);

			await replaceEnvFileText(page, 'LOG_LEVEL=debug\nGREETING="hello world"\n');
			await envFileSaveButton(page).click();
			await expect(envFileEditorHeading(page)).toHaveCount(0);

			// Saving only changes the draft; Update sends it.
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'debug',
				GREETING: 'hello world',
			});
		} finally {
			await context.close();
		}
	});

	// A secret-backed variable shows as KEY=<secret:name>, marked in the editor,
	// and reads back as the same secret.
	test('a secret-backed variable shows as a reference and is kept', async ({ browser, api }) => {
		const { user, dep, secretId, secretName } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await expect(envFileEditorLines(page)).toContainText(
				`API_TOKEN=<secret:${secretName}>`,
			);
			// The tint is drawn per row, so a wrapped line has several; the key icon is once per line.
			await expect(page.locator('.monaco-editor .env-secret-line').first()).toBeVisible();
			await expect(page.locator('.monaco-editor .env-secret-glyph')).toHaveCount(1);

			await replaceEnvFileText(page, `LOG_LEVEL=debug\nAPI_TOKEN=<secret:${secretName}>`);
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'debug',
				API_TOKEN: { fromSecret: secretId },
			});
		} finally {
			await context.close();
		}
	});

	test('giving a secret-backed key a value makes it plain', async ({ browser, api }) => {
		const { user, dep } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, 'LOG_LEVEL=info\nAPI_TOKEN=plaintext');
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'info',
				API_TOKEN: 'plaintext',
			});
		} finally {
			await context.close();
		}
	});

	test('removing a secret-backed line removes the variable', async ({ browser, api }) => {
		const { user, dep } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, 'LOG_LEVEL=info');
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ LOG_LEVEL: 'info' });
		} finally {
			await context.close();
		}
	});

	// Typing a reference points any key at that secret, hyphenated id or not.
	test('a <secret:ID> value points the key at that secret', async ({ browser, api }) => {
		const { user, dep, secretId } = await setupWithSecretVar(api);
		const hyphenated = secretId.replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, `LOG_LEVEL=info\nDB_PASS=<secret:${hyphenated}>`);
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'info',
				DB_PASS: { fromSecret: secretId },
			});
		} finally {
			await context.close();
		}
	});

	// Names are unique per workspace regardless of case, so case doesn't matter.
	test('a <secret:name> value points the key at that secret', async ({ browser, api }) => {
		const { user, dep, secretId, secretName } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(
				page,
				`LOG_LEVEL=info\nDB_PASS=<secret:${secretName.toLowerCase()}>`,
			);
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'info',
				DB_PASS: { fromSecret: secretId },
			});
		} finally {
			await context.close();
		}
	});

	test('a reference to an unknown secret blocks saving', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(
				page,
				`DB_PASS=<secret:${'0'.repeat(32)}>\nAPI_KEY=<secret:no-such-secret>`,
			);

			await expect(
				page.getByText('Line 1: No secret with this id in the workspace', { exact: true }),
			).toBeVisible();
			await expect(
				page.getByText('Line 2: No secret named "no-such-secret" in the workspace', {
					exact: true,
				}),
			).toBeVisible();
			await expect(envFileSaveButton(page)).toBeDisabled();
		} finally {
			await context.close();
		}
	});

	// An upload opens in the editor merged into the variables, so saving adds
	// the file's variables to the rest rather than replacing them.
	test('an upload opens merged into the variables', async ({ browser, api }) => {
		const { user, dep } = await setup(api, {
			environmentVariables: { LOG_LEVEL: 'info', KEEP: 'me' },
		});
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await uploadEnvFile(page, 'LOG_LEVEL=debug\nNEW_ONE=yes\n');
			await expect(envFileEditorLines(page)).toContainText('LOG_LEVEL=debug');
			await expect(envFileEditorLines(page)).toContainText('KEEP=me');
			await expect(envFileEditorLines(page)).toContainText('NEW_ONE=yes');

			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'debug',
				KEEP: 'me',
				NEW_ONE: 'yes',
			});
		} finally {
			await context.close();
		}
	});

	// The upload goes through the editor's parser, so a reference in it is one.
	test('an uploaded <secret:name> is saved as a secret reference', async ({ browser, api }) => {
		const { user, dep, secretId, secretName } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await uploadEnvFile(page, `DB_PASS=<secret:${secretName}>\n`);
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'info',
				API_TOKEN: { fromSecret: secretId },
				DB_PASS: { fromSecret: secretId },
			});
		} finally {
			await context.close();
		}
	});

	test('opening a file replaces the text, and undo brings it back', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await openFileInEnvEditor(page, 'ONLY=this\n');
			await expect(envFileEditorLines(page)).toContainText('ONLY=this');
			await expect(envFileEditorLines(page)).not.toContainText('LOG_LEVEL');

			await page.keyboard.press('ControlOrMeta+Z');
			await expect(envFileEditorLines(page)).toContainText('LOG_LEVEL=info');
			await expect(envFileEditorLines(page)).not.toContainText('ONLY=this');
		} finally {
			await context.close();
		}
	});

	test('a file over 1 MB is refused', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await openFileInEnvEditor(page, Buffer.alloc(1024 * 1024 + 1, 'a'));
			await expectToast(page, /larger than 1 MB/);
			await expect(envFileEditorLines(page)).toContainText('LOG_LEVEL=info');
		} finally {
			await context.close();
		}
	});

	// The editor takes focus on its empty last line, so typing adds a variable.
	test('the editor has focus when it opens', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await page.keyboard.insertText('TYPED=yes');
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ LOG_LEVEL: 'info', TYPED: 'yes' });
		} finally {
			await context.close();
		}
	});

	// A key removed from the file is offered back while typing at a line's start.
	test('typing a key suggests the deployment keys not in the file', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, '');
			await page.keyboard.type('LOG');
			await expect(envFileSuggestions(page)).toHaveCount(1);
			await expect(envFileSuggestions(page).first()).toContainText('LOG_LEVEL');

			// Picking it inserts `LOG_LEVEL=`, ready for the value.
			await page.keyboard.press('Enter');
			await page.keyboard.type('debug');
			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({ LOG_LEVEL: 'debug' });
		} finally {
			await context.close();
		}
	});

	// Typing `<` after `=` lists the workspace's secrets, filtered as you type.
	test('typing < in a value suggests secrets', async ({ browser, api }) => {
		const { user, dep, secretId, secretName } = await setupWithSecretVar(api);
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await page.keyboard.type('DB_PASS=<');
			await expect(envFileSuggestions(page).first()).toContainText(secretName);

			await page.keyboard.type(secretName.slice(0, 6).toLowerCase());
			await page.keyboard.press('Enter');
			await expect(envFileEditorLines(page)).toContainText(`DB_PASS=<secret:${secretName}>`);

			await envFileSaveButton(page).click();
			await updateButton(page).click();
			await expectToast(page, /Deployment updated successfully/i);

			const info = await getDeploymentInfoAPI(api, user, user.workspaceId, dep.id);
			expect(info.environmentVariables).toEqual({
				LOG_LEVEL: 'info',
				API_TOKEN: { fromSecret: secretId },
				DB_PASS: { fromSecret: secretId },
			});
		} finally {
			await context.close();
		}
	});

	// A long value wraps instead of running off the side: more rows than lines.
	test('long lines wrap', async ({ browser, api }) => {
		const { user, dep } = await setup(api, {
			environmentVariables: { LONG_VALUE: 'abcdefghij'.repeat(40) },
		});
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			// The variable and the trailing empty line.
			await expect(page.locator('.monaco-editor .line-numbers')).toHaveCount(2);
			expect(await page.locator('.monaco-editor .view-line').count()).toBeGreaterThan(2);
		} finally {
			await context.close();
		}
	});

	test('a malformed line blocks saving', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, 'LOG_LEVEL=info\nJUST_A_KEY');

			await expect(
				page.getByText('Line 2: Expected KEY=value', { exact: true }),
			).toBeVisible();
			await expect(envFileSaveButton(page)).toBeDisabled();

			// The shortcut is refused the same way the button is.
			await page.keyboard.press('ControlOrMeta+Enter');
			await expect(envFileEditorHeading(page)).toBeVisible();
		} finally {
			await context.close();
		}
	});

	// Cmd+Enter on macOS, Ctrl+Enter elsewhere, while typing in the editor.
	test('the keyboard shortcut saves', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, 'LOG_LEVEL=debug');

			await page.keyboard.press('ControlOrMeta+Enter');
			await expect(envFileEditorHeading(page)).toHaveCount(0);
			await expect(page.locator('input[placeholder="Enter Env Value"]').first()).toHaveValue(
				'debug',
			);
		} finally {
			await context.close();
		}
	});

	test('a click outside keeps it open, and Discard changes nothing', async ({ browser, api }) => {
		const { user, dep } = await setup(api, { environmentVariables: { LOG_LEVEL: 'info' } });
		const context = await newContext(browser, user.clientIp);
		await loginAs(context, user, { workspaceId: user.workspaceId });
		const page = await context.newPage();
		try {
			await openDeploymentDetail(page, dep.id, 'environment');
			await openEnvFileEditor(page);
			await replaceEnvFileText(page, 'LOG_LEVEL=debug');

			// The backdrop's top-left corner is outside the modal.
			await page.mouse.click(5, 5);
			await expect(envFileEditorHeading(page)).toBeVisible();

			await envFileDiscardButton(page).click();
			await expect(envFileEditorHeading(page)).toHaveCount(0);
			await expect(updateButton(page)).toBeDisabled();
			await expect(page.locator('input[placeholder="Enter Env Value"]').first()).toHaveValue(
				'info',
			);
		} finally {
			await context.close();
		}
	});
});
