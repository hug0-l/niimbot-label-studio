import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('value expressions resolve and report errors in the values editor', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Values' }).click();

  const value = page.getByLabel('Value for value');
  await value.fill('= 1 +');
  await expect(page.getByText(/Expression error:/)).toBeVisible();

  await value.fill('= 1 + 2');
  await expect(page.getByText(/Expression error:/)).toHaveCount(0);

  // A value can reference another one; the editor keeps the source text.
  const title = page.getByLabel('Value for title');
  await title.fill('upper({value})');
  await expect(page.getByText(/Expression error:/)).toHaveCount(0);

  // Unknown functions are rejected with a readable message.
  await title.fill('= pow(2, 3)');
  await expect(page.getByText(/Expression error: unknown function pow/)).toBeVisible();
});
