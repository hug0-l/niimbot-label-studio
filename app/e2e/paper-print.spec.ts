import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('paper presets resize the label and changing the form hints at calibration', async ({
  page,
}) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Label' }).click();

  // Presets use the selected model width (D11 Pro: widthSet end 12 mm).
  await page.getByRole('button', { name: '30 × 12 mm' }).click();
  await expect(footer(page)).toContainText('30 × 12 mm');
  await page.getByRole('button', { name: '22 × 12 mm' }).click();
  await expect(footer(page)).toContainText('22 × 12 mm');

  // D11 Pro supports calibration, so changing the form shows the hint.
  await page.getByLabel('Paper form').selectOption('black');
  await expect(page.getByText(/Run calibration on the printer/)).toBeVisible();
  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect(page.getByText(/Run calibration on the printer/)).toBeHidden();
});

test('print settings are desktop-gated and disabled without a printer', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Print' }).click();

  const settings = page
    .locator('section')
    .filter({ has: page.getByRole('button', { name: 'Test page' }) });
  await expect(settings.getByText(/Desktop app only/)).toBeVisible();
  await expect(settings.getByRole('button', { name: 'Test page' })).toBeDisabled();
  await expect(settings.getByRole('slider').first()).toBeDisabled();
});

test('the Print tab previews the label at printer resolution', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Print' }).click();

  const preview = page.locator('section').filter({ hasText: 'Print preview' });
  // Default document 30 × 20 mm at the D11 Pro's 300 dpi -> 354 × 236 dots.
  await expect(preview.getByText('354 × 236 dots')).toBeVisible();
  await expect(preview.getByText('236 dot rows')).toBeVisible();
  // 12 mm print head at 300 dpi = 142 dots; the label is wider.
  await expect(preview.getByText('142 dots · 12 mm')).toBeVisible();
  await expect(preview.getByText(/print head only has 142 dots/)).toBeVisible();

  // Batch entry point opens the mail-merge tab.
  await page.getByRole('button', { name: 'Open batch / mail merge' }).click();
  await expect(page.getByRole('tab', { name: 'Data' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
});

test('flags built-in templates wider than the selected printer', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('button', { name: 'Templates' }).click();

  const dialog = page.getByRole('dialog', { name: 'Templates' });
  // The default model is the 12 mm D11 Pro; the 30 mm templates are flagged.
  await expect(dialog.getByText('Too wide for D11 Pro').first()).toBeVisible();
  const cards = dialog.locator('.template-card-builtin');
  const before = await cards.count();

  await dialog.getByRole('button', { name: 'Fits my printer' }).click();
  await expect(cards).not.toHaveCount(before);
  await expect(dialog.getByText('Too wide for D11 Pro')).toHaveCount(0);
});
