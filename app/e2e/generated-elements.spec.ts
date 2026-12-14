import { expect, test } from '@playwright/test';
import { footer, gotoApp, trackPageErrors } from './helpers';

test('adds every generated element type from the palette', async ({ page }) => {
  const errors = trackPageErrors(page);
  await gotoApp(page);

  const palette = page.getByRole('navigation', { name: 'Element palette' });
  for (const name of ['Date', 'Serial', 'Table', 'Graph', 'Material', 'Bind']) {
    await palette.getByRole('button', { name }).click();
  }
  await expect(footer(page)).toContainText('9 elements');

  // The last added element is selected and its editor is shown.
  await expect(page.locator('#panel-element .type-chip')).toHaveText('Bound value');
  await page.getByLabel('Bound value key').fill('title');

  // Layers list knows the new type names.
  await page.getByRole('tab', { name: 'Layers' }).click();
  await expect(page.getByRole('option', { name: /Bound value/ })).toBeVisible();

  expect(errors).toEqual([]);
});
