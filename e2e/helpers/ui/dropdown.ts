import type { Locator, Page } from '@playwright/test';
import { expect } from '@playwright/test';

// Frontend reference: frontend/src/components/input.tsx, which InputDropdown wraps.

/**
 * Opens an `InputDropdown` by its input and picks the option with this label.
 *
 * The list is portalled to the body, outside the app's own root, so the option
 * is looked up there rather than under the input. Resolves once the list is
 * gone, since its options stay on the page while it closes.
 */
export async function pickFromDropdown(page: Page, input: Locator, label: string): Promise<void> {
	await input.click();
	// A list that loads a page at a time may not hold the option yet. Typing
	// searches the server for it.
	await input.fill(label);
	const option = page.locator('body > :not(#app)').getByText(label, { exact: true });
	await option.scrollIntoViewIfNeeded({ timeout: 10_000 });
	await option.click();
	await expect(option).toHaveCount(0);
}
