import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('gallery filters, searches, sorts and loads a built-in template', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('button', { name: 'Templates' }).click();

  const dialog = page.getByRole('dialog', { name: 'Templates' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('47 templates')).toBeVisible();

  // Category filter: retail now includes the 40 × 12 price/product labels.
  await dialog.getByRole('button', { name: 'Retail', exact: true }).click();
  await expect(dialog.getByText('8 templates')).toBeVisible();

  // Free-text search narrows the filtered list further.
  const search = dialog.getByRole('searchbox', { name: 'Search templates' });
  await search.fill('jewelry');
  await expect(dialog.getByText('1 template', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: /retail-jewelry/ })).toBeVisible();

  // Clearing the search and the category brings everything back.
  await search.fill('');
  await dialog.getByRole('button', { name: 'All', exact: true }).click();
  await expect(dialog.getByText('47 templates')).toBeVisible();

  // Sorting by name puts asset-equipment before retail-price-simple.
  await dialog.getByLabel('Sort').selectOption('name');
  const first = dialog.getByRole('button', { name: /asset-equipment/ });
  const later = dialog.getByRole('button', { name: /retail-price-simple/ });
  const firstBox = await first.boundingBox();
  const laterBox = await later.boundingBox();
  expect(firstBox).not.toBeNull();
  expect(laterBox).not.toBeNull();
  expect(firstBox!.y).toBeLessThan(laterBox!.y);

  // Load a template: on a roll canvas the gallery adapts it to the current
  // paper size (40 × 12 mm) and keeps the template's element count.
  await dialog.getByRole('button', { name: /retail-price-simple/ }).click();
  await expect(dialog).toBeHidden();
  await expect(footer(page)).toContainText('40 × 12 mm');
  await expect(footer(page)).toContainText('300 dpi');
  await expect(footer(page)).toContainText('3 elements');
  await expect(page.getByRole('status')).toContainText('Loaded template price tag');
});

test('D11 Pro 40 x 12 set adapts to the current roll paper size', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByRole('button', { name: '40 × 12 mm' }).click();
  await expect(footer(page)).toContainText('40 × 12 mm');

  await page.getByRole('button', { name: 'Templates' }).click();
  const dialog = page.getByRole('dialog', { name: 'Templates' });
  await dialog.getByRole('searchbox', { name: 'Search templates' }).fill('d11-40x12');
  await expect(dialog.getByText('19 templates')).toBeVisible();
  await dialog.getByRole('button', { name: /d11-40x12-name-badge/ }).click();
  await expect(dialog).toBeHidden();
  await expect(footer(page)).toContainText('40 × 12 mm');
  await expect(footer(page)).toContainText('4 elements');

  // Changing the roll length scales the loaded design, and the next template
  // loads adapted to that same 30 × 12 mm roll instead of its native 40 mm.
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByRole('button', { name: '30 × 12 mm' }).click();
  await expect(footer(page)).toContainText('30 × 12 mm');
  await page.getByRole('button', { name: 'Templates' }).click();
  const second = page.getByRole('dialog', { name: 'Templates' });
  await second.getByRole('searchbox', { name: 'Search templates' }).fill('d11-40x12');
  await second.getByRole('button', { name: /d11-40x12-cable-patch/ }).click();
  await expect(second).toBeHidden();
  await expect(footer(page)).toContainText('30 × 12 mm');
  await expect(footer(page)).toContainText('4 elements');
});
