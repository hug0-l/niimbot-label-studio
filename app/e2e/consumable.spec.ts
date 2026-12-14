import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('consumable section is desktop-gated in browser mode', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Label' }).click();

  await expect(page.getByRole('heading', { name: 'Consumable' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Read RFID' })).toBeDisabled();
  await expect(
    page.getByText('RFID and the local catalog are available in the desktop app.'),
  ).toBeVisible();
  // The official query only exists in the desktop app.
  await expect(page.getByRole('button', { name: 'Query official' })).toHaveCount(0);
});
