import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('toggles actual size, calibrates and persists the factor', async ({ page }) => {
  await gotoApp(page);

  await page.getByRole('button', { name: '1:1', exact: true }).click();
  await page.getByRole('button', { name: 'Calibrate…' }).click();

  const dialog = page.getByRole('dialog', { name: 'Display calibration' });
  await expect(dialog).toBeVisible();
  const slider = dialog.getByRole('slider');
  await expect(slider).toHaveValue('1');

  // Drive the range input through the native setter so React sees the change.
  await slider.evaluate((element) => {
    const input = element as HTMLInputElement;
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
    setter?.call(input, '1.2');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await expect(dialog.getByText(/120%/)).toBeVisible();

  await dialog.getByRole('button', { name: 'Done' }).click();
  await expect(dialog).toBeHidden();

  // The calibration factor is persisted; the 1:1 toggle itself is not.
  await page.reload();
  await page.getByRole('button', { name: '1:1', exact: true }).click();
  await page.getByRole('button', { name: 'Calibrate…' }).click();
  await expect(
    page.getByRole('dialog', { name: 'Display calibration' }).getByRole('slider'),
  ).toHaveValue('1.2');
});
