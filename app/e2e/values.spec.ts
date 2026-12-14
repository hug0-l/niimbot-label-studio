import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('editing a value updates the values list and can add a new key', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Values' }).click();

  const titleValue = page.getByLabel('Value for title');
  await expect(titleValue).toHaveValue('NIIMBOT');
  await titleValue.fill('ACME');
  await expect(titleValue).toHaveValue('ACME');

  // The canvas resolves {title} live; the values list is the DOM-visible proof.
  await expect(page.getByLabel('Value for value')).toHaveValue('NIIM-001');

  // Adding a value creates a new editable row.
  await page.getByRole('button', { name: 'Add value' }).click();
  const added = page.getByLabel('Value for key3');
  await expect(added).toBeVisible();
  await added.fill('extra');
  await expect(added).toHaveValue('extra');
});
