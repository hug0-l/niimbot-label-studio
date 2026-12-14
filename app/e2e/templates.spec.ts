import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('gallery filters, searches, sorts and loads a built-in template', async ({ page }) => {
  await gotoApp(page);
  await page.getByRole('button', { name: 'Templates' }).click();

  const dialog = page.getByRole('dialog', { name: 'Templates' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('28 templates')).toBeVisible();

  // Category filter: the retail category has six templates.
  await dialog.getByRole('button', { name: 'Retail', exact: true }).click();
  await expect(dialog.getByText('6 templates')).toBeVisible();

  // Free-text search narrows the filtered list further.
  const search = dialog.getByRole('searchbox', { name: 'Search templates' });
  await search.fill('jewelry');
  await expect(dialog.getByText('1 template', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: /retail-jewelry/ })).toBeVisible();

  // Clearing the search and the category brings everything back.
  await search.fill('');
  await dialog.getByRole('button', { name: 'All', exact: true }).click();
  await expect(dialog.getByText('28 templates')).toBeVisible();

  // Sorting by name puts asset-equipment before retail-price-simple.
  await dialog.getByLabel('Sort').selectOption('name');
  const first = dialog.getByRole('button', { name: /asset-equipment/ });
  const later = dialog.getByRole('button', { name: /retail-price-simple/ });
  const firstBox = await first.boundingBox();
  const laterBox = await later.boundingBox();
  expect(firstBox).not.toBeNull();
  expect(laterBox).not.toBeNull();
  expect(firstBox!.y).toBeLessThan(laterBox!.y);

  // Load a template: the footer follows the template's label size and count.
  await dialog.getByRole('button', { name: /retail-price-simple/ }).click();
  await expect(dialog).toBeHidden();
  await expect(footer(page)).toContainText('12 × 10 mm');
  await expect(footer(page)).toContainText('300 dpi');
  await expect(footer(page)).toContainText('3 elements');
  await expect(page.getByRole('status')).toContainText('Loaded template price tag');
});
