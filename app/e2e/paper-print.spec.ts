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

test('print settings are desktop-gated in the browser preview', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Print' }).click();

  // One clear card replaces the disabled printer form in the browser preview.
  await expect(page.getByText('Connect a printer in the desktop app')).toBeVisible();
  await expect(
    page.getByText(
      /Printing, RFID roll detection and printer settings are available in the desktop app/,
    ),
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Test page' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Print label' })).toHaveCount(0);
  // The design preview stays available.
  await expect(page.getByText('Print preview')).toBeVisible();
});

test('the Print tab previews the label at printer resolution', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Print' }).click();

  const preview = page.locator('section').filter({ hasText: 'Print preview' });
  // Default 40 × 12 mm label, rotated 90°: 142 dots across the head, 472 rows.
  await expect(preview.getByText('40 × 12 mm').first()).toBeVisible();
  await expect(preview.getByText('90° (automatic)')).toBeVisible();
  await expect(preview.getByText(/Raster 142 × 472 dots/)).toBeVisible();
  await expect(preview.getByText(/472 dot rows/)).toBeVisible();
  await expect(preview.getByText(/300 dpi/)).toBeVisible();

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
