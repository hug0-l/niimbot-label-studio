import { writeFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

const ROLL = {
  key: 'ROLL-1',
  barcode: 'ROLL-1',
  capacity: 3,
  used: 1,
  catalog: true,
  updated: '2026-01-01T00:00:00.000Z',
};

test('warns when the imported batch needs more labels than the roll has left', async ({
  page,
}, testInfo) => {
  await page.addInitScript((roll) => {
    localStorage.setItem('niimbot.roll', JSON.stringify(roll));
  }, ROLL);
  await gotoApp(page);

  const csvPath = testInfo.outputPath('batch.csv');
  writeFileSync(csvPath, 'title,value\nA,1\nB,2\nC,3\n');

  await page.getByRole('tab', { name: 'Data' }).click();
  const chooserPromise = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Import table…' }).click();
  await (await chooserPromise).setFiles(csvPath);

  await expect(page.getByText('batch.csv · 3 rows')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Batch estimate' })).toBeVisible();
  await expect(page.getByText('Remaining on roll')).toBeVisible();
  // 3 rows x 1 copy needs 3 labels but the roll has 3 - 1 = 2 left.
  await expect(
    page.getByText('The batch needs 3 labels but only 2 remain on this roll.'),
  ).toBeVisible();
});

test('hides the estimate when the roll has no catalog entry', async ({ page }, testInfo) => {
  await page.addInitScript((roll) => {
    localStorage.setItem('niimbot.roll', JSON.stringify(roll));
  }, { ...ROLL, catalog: false });
  await gotoApp(page);

  const csvPath = testInfo.outputPath('batch.csv');
  writeFileSync(csvPath, 'title,value\nA,1\n');

  await page.getByRole('tab', { name: 'Data' }).click();
  const chooserPromise = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Import table…' }).click();
  await (await chooserPromise).setFiles(csvPath);
  await expect(page.getByText('batch.csv · 1 row')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Batch estimate' })).toHaveCount(0);
});
