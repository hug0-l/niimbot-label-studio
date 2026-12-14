import { writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('imports a CSV, steps rows, exports every row and restores values on close', async ({
  page,
}, testInfo) => {
  await gotoApp(page);

  const csvPath = testInfo.outputPath('merge.csv');
  writeFileSync(csvPath, 'title,value\nAlpha,A-1\nBeta,B-2\n');

  await page.getByRole('tab', { name: 'Data' }).click();
  const chooserPromise = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Import table…' }).click();
  const chooser = await chooserPromise;
  await chooser.setFiles(csvPath);

  // The table is imported and columns map onto the document keys by name.
  await expect(page.getByText('merge.csv · 2 rows')).toBeVisible();
  await expect(page.getByLabel('Column for title')).toHaveValue('0');
  await expect(page.getByLabel('Column for value')).toHaveValue('1');
  await expect(page.getByText('Row 1 of 2')).toBeVisible();

  // Row 1 is previewed on the document.
  await page.getByRole('tab', { name: 'Values' }).click();
  await expect(page.getByLabel('Value for title')).toHaveValue('Alpha');
  await page.getByRole('tab', { name: 'Data' }).click();

  // Step to row 2 and check the mapped values again.
  await page.getByRole('button', { name: 'Next row' }).click();
  await expect(page.getByText('Row 2 of 2')).toBeVisible();
  await page.getByRole('tab', { name: 'Values' }).click();
  await expect(page.getByLabel('Value for title')).toHaveValue('Beta');
  await page.getByRole('tab', { name: 'Data' }).click();

  // Export all rows: one PNG download per row.
  const downloads: string[] = [];
  page.on('download', (download) => downloads.push(download.suggestedFilename()));
  await page.getByRole('button', { name: 'Export all PNGs' }).click();
  await expect.poll(() => downloads.length, { timeout: 20_000 }).toBe(2);
  expect(downloads).toEqual(['1_Alpha.png', '2_Beta.png']);

  // Close restores the values captured before the import.
  await page.getByRole('button', { name: 'Close and restore' }).click();
  await expect(page.getByText('No table imported yet.')).toBeVisible();
  await page.getByRole('tab', { name: 'Values' }).click();
  await expect(page.getByLabel('Value for title')).toHaveValue('NIIMBOT');
  await expect(page.getByLabel('Value for value')).toHaveValue('NIIM-001');
});
