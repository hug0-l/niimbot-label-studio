import { expect } from '@playwright/test';
import type { Page } from '@playwright/test';

/** Navigate to the editor and wait for the shell to render. */
export async function gotoApp(page: Page): Promise<void> {
  await page.goto('/');
  await expect(page.getByText('Label Studio', { exact: true })).toBeVisible();
}

/** The status bar at the bottom of the editor. */
export function footer(page: Page) {
  return page.locator('footer');
}

/**
 * Collect uncaught exceptions and console errors for the lifetime of the page.
 * The favicon request is ignored: index.html ships none, so Chromium logs a
 * 404 for it that has nothing to do with the app.
 */
export function trackPageErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    if (/favicon/i.test(message.text())) return;
    errors.push(`console: ${message.text()}`);
  });
  return errors;
}
