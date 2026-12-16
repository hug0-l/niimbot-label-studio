import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

/**
 * Label orientation controls.
 *
 * The document is in the physical label orientation (length × printable
 * width). Swapping the axes also turns the print raster a quarter clockwise,
 * so a landscape design still fits the print head across its short side.
 */
test('orientation controls swap the canvas and turn the print raster', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Label' }).click();

  const group = page.getByRole('group', { name: 'Orientation' });
  const showPrint = async () => {
    await page.getByRole('tab', { name: 'Print' }).click();
    return page.locator('.print-preview');
  };
  const showLabel = async () => {
    await page.getByRole('tab', { name: 'Label' }).click();
  };

  // The starter document is 40 × 12 mm with the 90° print turn.
  await expect(group.getByRole('button', { name: 'Landscape' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(await showPrint()).toContainText('90° (automatic)');
  await showLabel();

  // Swap: the axes trade places and the print raster gains another turn.
  await group.getByRole('button', { name: /Swap/ }).click();
  await expect(footer(page)).toContainText('12 × 40 mm');
  await expect(await showPrint()).toContainText('180° (automatic)');
  await showLabel();
  await expect(group.getByRole('button', { name: 'Portrait' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // Swap again: back to the original size, next print turn.
  await group.getByRole('button', { name: /Swap/ }).click();
  await expect(footer(page)).toContainText('40 × 12 mm');
  await expect(await showPrint()).toContainText('270° (automatic)');
  await showLabel();

  // The orientation buttons swap too when they are not the active one.
  await group.getByRole('button', { name: 'Portrait' }).click();
  await expect(footer(page)).toContainText('12 × 40 mm');
  await expect(await showPrint()).toContainText('0° (automatic)');

  // Clicking the active orientation does nothing.
  await showLabel();
  await group.getByRole('button', { name: 'Portrait' }).click();
  await expect(footer(page)).toContainText('12 × 40 mm');
  await expect(await showPrint()).toContainText('0° (automatic)');
});

test('the print preview shows the rotated raster size', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByRole('button', { name: 'Apply model defaults' }).click();
  // 40 mm length kept, 12 mm printable width, turned to face the head.
  await expect(footer(page)).toContainText('40 × 12 mm');

  await page.getByRole('tab', { name: 'Print' }).click();
  const preview = page.locator('.print-preview');
  // 12 mm across the 300 dpi head = 142 dots; 40 mm along the label = 472 rows.
  await expect(preview).toContainText('142 × 472 dots');
  await expect(preview).toContainText('472 dot rows');
  await expect(preview).toContainText('90° (automatic)');

  // The manual rotation override stays available under the advanced section.
  await preview.locator('summary').click();
  await preview
    .getByRole('group', { name: 'Print orientation' })
    .getByRole('button', { name: '270°', exact: true })
    .click();
  await expect(preview).toContainText('270° (automatic)');
});
