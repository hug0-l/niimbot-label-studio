import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('renames, hides, locks and reorders layers', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Layers' }).click();

  const rows = page.getByRole('option');
  await expect(rows).toHaveCount(3);
  // The list shows the topmost element first.
  await expect(rows.first()).toContainText('QR 3');

  // Rename: double-click the name, type, Enter. The row captures the pointer,
  // so Chromium retargets a real double-click to the row; dispatch it on the
  // name span itself to exercise the rename handler.
  const textRow = page.getByRole('option').filter({ hasText: 'Text 1' });
  await textRow.getByText('Text 1').dispatchEvent('dblclick');
  const nameInput = page.getByRole('textbox', { name: 'Layer name' });
  await nameInput.fill('My Text');
  await nameInput.press('Enter');
  const renamed = page.getByRole('option').filter({ hasText: 'My Text' });
  await expect(renamed).toBeVisible();

  // Hide and lock toggles add their badges (and flip the button labels).
  await renamed.getByRole('button', { name: 'Hide' }).click();
  await expect(renamed.getByText('Hidden')).toBeVisible();
  await expect(renamed.getByRole('button', { name: 'Show' })).toBeVisible();

  await renamed.getByRole('button', { name: 'Lock' }).click();
  await expect(renamed.getByText('Locked')).toBeVisible();
  await expect(renamed.getByRole('button', { name: 'Unlock' })).toBeVisible();

  // Alt+ArrowUp moves the selected layer one step towards the front. The row
  // itself handles plain arrows for roving focus, so dispatch the shortcut on
  // window (as the global handler expects) after selecting the layer.
  await renamed.click();
  await page.evaluate(() => {
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowUp', altKey: true, bubbles: true }),
    );
  });
  await expect(rows.nth(1)).toContainText('My Text');
  await expect(rows.first()).toContainText('QR 3');
  await expect(rows.last()).toContainText('Barcode 1');
});
