import type { Page } from '@playwright/test';
import { expect } from '@playwright/test';
import { HYDRATION_TIMEOUT } from '@/helpers/config';

// Frontend reference:
//   frontend/src/routes/_logged-in/_workspaced/deployments/index.tsx (list)
//   frontend/src/routes/_logged-in/_workspaced/deployments/new.tsx (create)
//   frontend/src/routes/_logged-in/_workspaced/deployments/$id.tsx
//       (detail: metrics / info / environment / logs)
//   .../deployments/-components/{info,metrics,logs,port,probe-input,config-mount}.tsx
//   .../deployments/-components/{environment,env-list,env-input,env-convert-modal}.tsx
//   .../deployments/-components/env-file-editor-modal.tsx
//
// Registry + runner pickers are InputDropdowns: an <input> (by placeholder) that
// opens a Portal of option <div>s (by label text). Selecting = click input,
// click option.

async function waitForVisible(page: Page, selector: string): Promise<void> {
	await page.locator(selector).first().waitFor({ state: 'visible', timeout: HYDRATION_TIMEOUT });
}

// ---------- List (/deployments) ----------

export async function openDeploymentList(page: Page): Promise<void> {
	await page.goto('/deployments', { waitUntil: 'domcontentloaded' });
}

export function emptyStateHeading(page: Page) {
	return page.getByText('No Deployments Added', { exact: true });
}

// "Create Deployment" link → /deployments/new (header button at >=1, empty-state
// CTA at 0).
export function createDeploymentLink(page: Page) {
	return page.getByRole('link', { name: /Create Deployment/i });
}

export function deploymentRow(page: Page, name: string) {
	// List renders a mobile card grid and a desktop table (both in the DOM);
	// scope to the table so the name matches a single element at 1280 viewport.
	return page.getByRole('table').getByText(name, { exact: true });
}

// The status chip in a deployment's table row, by its label ("Running", "Image
// pull failed", "Runner offline", ...). Also works on the runner's Deployments tab.
export function deploymentRowStatus(page: Page, name: string, label: string) {
	return page
		.getByRole('table')
		.getByRole('row')
		.filter({ hasText: name })
		.getByText(label, { exact: true });
}

// ---------- Create (/deployments/new) ----------

export async function openDeploymentCreate(page: Page): Promise<void> {
	await page.goto('/deployments/new', { waitUntil: 'domcontentloaded' });
	await waitForVisible(page, 'input[name="deployment-name"]');
}

export async function fillDeploymentName(page: Page, name: string): Promise<void> {
	await page.locator('input[name="deployment-name"]').fill(name);
}

// Pick an option from an InputDropdown identified by its placeholder. Clicks the
// input to open the Portal dropdown, then clicks the option by its visible label.
async function selectDropdownOption(page: Page, placeholder: string, label: string): Promise<void> {
	await page.locator(`input[placeholder="${placeholder}"]`).click();
	await page.getByText(label, { exact: true }).last().click();
}

// Registry options: "Patr Registry" | "Docker Hub".
export async function selectRegistry(
	page: Page,
	label: 'Patr Registry' | 'Docker Hub',
): Promise<void> {
	await selectDropdownOption(page, 'Select Registry', label);
}

// External (Docker Hub) image fields are plain text inputs.
export async function fillImageName(page: Page, image: string): Promise<void> {
	await page.locator('input[placeholder="Image Name"]').fill(image);
}

export async function fillImageTag(page: Page, tag: string): Promise<void> {
	await page.locator('input[placeholder="Image Tag"]').fill(tag);
}

export async function selectRunner(page: Page, runnerName: string): Promise<void> {
	await selectDropdownOption(page, 'Select Runner', runnerName);
}

export async function submitCreateDeployment(page: Page): Promise<void> {
	await page.getByRole('button', { name: /^(Create|Creating Deployment\.\.\.)$/ }).click();
}

// Port-row validation errors (port.tsx).
export function portError(
	page: Page,
	text: 'Must be a number' | 'Port out of range' | 'Duplicate port',
) {
	return page.getByText(text, { exact: true });
}

// Types into the "Add a port" field and presses Enter to add it as a row.
export async function fillFirstPort(page: Page, value: string): Promise<void> {
	const input = page.locator('input[placeholder="Add a port"]');
	await input.fill(value);
	await input.press('Enter');
}

// Fill the first environment-variable row (env-input.tsx: "Enter Env Name" /
// "Enter Env Value" placeholders).
export async function fillFirstEnv(page: Page, key: string, value: string): Promise<void> {
	await page.locator('input[placeholder="Enter Env Name"]').first().fill(key);
	await page.locator('input[placeholder="Enter Env Value"]').first().fill(value);
}

// Key inputs of every environment-variable row, including the blank draft row.
export function envKeyInputs(page: Page) {
	return page.locator('input[placeholder="Enter Env Name"]');
}

// The config-mount add row's path input (config-mount.tsx).
export function configMountPathInput(page: Page) {
	return page.locator('#deployment-config-filename');
}

// The volume add row's path input (volume-mount.tsx).
export function volumePathInput(page: Page) {
	return page.locator('#deployment-volume-path');
}

// The line a section on the Configuration tab shows a user who can't edit it (environment.tsx).
export function noEditAccessNote(page: Page, section: string) {
	return page.getByText(`You don't have access to edit ${section}.`);
}

// ---------- .env upload modal (env-upload-modal.tsx) ----------

// Uploads `contents` as a .env file, then waits for the file editor it opens
// in, merged into the variables. The file input is hidden behind a dropzone,
// so set it directly; `name="env-file"` keeps this off the config-mount
// FileInputs ("deployment-config") on the same page.
export async function uploadEnvFile(page: Page, contents: string): Promise<void> {
	await page.getByRole('button', { name: /Upload your \.env file/i }).click();
	await page.locator('input[name="env-file"]').setInputFiles({
		name: '.env',
		mimeType: 'text/plain',
		buffer: Buffer.from(contents),
	});
	await expect(envFileEditorLines(page)).toBeVisible({ timeout: HYDRATION_TIMEOUT });
}

// ---------- Edit as a file (env-file-editor-modal.tsx) ----------

export function envFileEditorHeading(page: Page) {
	return page.getByRole('heading', { name: 'Edit as a file', exact: true });
}

// The editor's rendered lines. Monaco loads lazily, so wait on this.
export function envFileEditorLines(page: Page) {
	return page.locator('.monaco-editor .view-lines');
}

export async function openEnvFileEditor(page: Page): Promise<void> {
	await page.getByRole('button', { name: /Edit as a file/i }).click();
	await expect(envFileEditorLines(page)).toBeVisible({ timeout: HYDRATION_TIMEOUT });
}

// Replaces everything in the editor with `contents`. insertText skips
// Monaco's typing aids (auto-indent, auto-close), so it lands as given.
export async function replaceEnvFileText(page: Page, contents: string): Promise<void> {
	await envFileEditorLines(page).click();
	await page.keyboard.press('ControlOrMeta+A');
	await page.keyboard.press('Delete');
	await page.keyboard.insertText(contents);
}

// Opens a file in the editor, which replaces its text. Like the upload's, the
// input is hidden ("open one" clicks it), so set it directly.
export async function openFileInEnvEditor(page: Page, contents: string | Buffer): Promise<void> {
	await page.locator('input[name="env-file-open"]').setInputFiles({
		name: '.env',
		mimeType: 'text/plain',
		buffer: typeof contents === 'string' ? Buffer.from(contents) : contents,
	});
}

// The rows of the editor's suggestions popup, while it's open.
export function envFileSuggestions(page: Page) {
	return page.locator('.monaco-editor .suggest-widget.visible .monaco-list-row');
}

export function envFileSaveButton(page: Page) {
	return page.getByRole('button', { name: 'Save', exact: true });
}

export function envFileDiscardButton(page: Page) {
	return page.getByRole('button', { name: 'Discard', exact: true });
}

// ---------- Convert to a secret (env-list.tsx + env-convert-modal.tsx) ----------

// The per-row hint shown when a value looks like a credential: "OpenAI API
// token - visible to viewers. Store as secret?" when a secretlint rule matches,
// and "Possible secret - visible to viewers. Convert to secret?" when only the
// local heuristics do.
export function envSecretHint(page: Page, text: RegExp) {
	return page.getByText(text);
}

// The "Convert" button beside a row's hint, which opens the modal for that one
// variable. `row` counts hinted rows, not all rows.
export async function convertEnv(page: Page, row = 0): Promise<void> {
	await page
		.getByRole('button', { name: /^Convert$/ })
		.nth(row)
		.click();
}

export function convertModalHeading(page: Page) {
	return page.getByText('Convert to a secret', { exact: true });
}

// The name opens blank; the value is seeded from the deployment's row.
export function convertNameInput(page: Page) {
	return page.locator('#convert-secret-name');
}

export function convertValueInput(page: Page) {
	return page.locator('#convert-secret-value');
}

export function convertNameRequiredError(page: Page) {
	return page.getByText('Give this secret a name', { exact: true });
}

// The modal's submit. Scoped to its form, since each hinted row on the page
// behind has a "Convert" button too.
export function convertSubmitButton(page: Page) {
	return page.locator('form:has(#convert-secret-name) button[type="submit"]');
}

// The String / Secret toggle on each row (value-type-toggle.tsx).
export function valueTypeToggle(page: Page, type: 'String' | 'Secret', row = 0) {
	return page.getByRole('radio', { name: type, exact: true }).nth(row);
}

// The secret picker a row shows once its toggle is on Secret.
export function envSecretPicker(page: Page) {
	return page.locator('input[placeholder="Select a secret"]');
}

// ---------- Detail (/deployments/{id}) ----------

export async function openDeploymentDetail(page: Page, id: string, tab?: string): Promise<void> {
	const suffix = tab === undefined ? '' : `?tab=${tab}`;
	await page.goto(`/deployments/${id}${suffix}`, { waitUntil: 'domcontentloaded' });
}

export function metricsTab(page: Page) {
	return page.getByRole('button', { name: 'Metrics', exact: true });
}

export function infoTab(page: Page) {
	return page.getByRole('button', { name: 'Info', exact: true });
}

export function logsTab(page: Page) {
	return page.getByRole('button', { name: 'Logs', exact: true });
}

// Environment variables moved off the info tab onto their own (environment.tsx).
export function environmentTab(page: Page) {
	return page.getByRole('button', { name: 'Configuration', exact: true });
}

// The Start (FiPlay) / Stop (FiPause) buttons are icon-only, so they're found by
// their aria-label. Start shows while the deployment is meant to be stopped
// (`shouldRun` false), Stop while it's meant to run, whatever its status.
export function startButton(page: Page) {
	return page.getByRole('button', { name: 'Start deployment', exact: true });
}

export function stopButton(page: Page) {
	return page.getByRole('button', { name: 'Stop deployment', exact: true });
}

// The header's status chip, by its label.
export function detailStatus(page: Page, label: string) {
	return page.getByText(label, { exact: true });
}

export function noPermissionsHeading(page: Page) {
	return page.getByText("Can't View Resource", { exact: true });
}

export function noSuchTab(page: Page) {
	return page.getByText('No such tab', { exact: true });
}

// ---------- Info tab (update form) ----------

export function infoNameInput(page: Page) {
	return page.locator('input[name="deployment-name"]');
}

export function infoImageNameInput(page: Page) {
	return page.locator('input[placeholder="Image Name"]');
}

export function infoImageTagInput(page: Page) {
	return page.locator('input[placeholder="Image Tag"]');
}

export function updateButton(page: Page) {
	return page.getByRole('button', { name: /^(Update|Updating\.\.\.)$/ });
}

// Shown beside Update while the tab's draft differs from the saved deployment.
export function unsavedChangesNote(page: Page) {
	return page.getByText('Unsaved changes', { exact: true });
}

// ---------- Delete modal ----------

function deleteConfirm(page: Page) {
	return page.locator('button[type="submit"]', { hasText: /^Delete(ing\.\.\.)?$/ });
}

// Opens the delete modal from the detail header, types the deployment name to
// satisfy the name-match confirmation, and clicks confirm.
export async function deleteDeploymentViaModal(page: Page, name: string): Promise<void> {
	await page
		.getByRole('button', { name: /^Delete$/ })
		.first()
		.click();
	await page.getByText('Do You Really Want to Delete This Deployment?').waitFor({
		state: 'visible',
		timeout: HYDRATION_TIMEOUT,
	});
	await page.locator('input[type="text"]').last().fill(name);
	await expect(deleteConfirm(page)).toBeEnabled();
	await deleteConfirm(page).click();
}
