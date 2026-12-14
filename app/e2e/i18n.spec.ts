import { expect, test } from '@playwright/test';
import { gotoApp } from './helpers';

test('switches between EN and 繁中 and persists the choice', async ({ page }) => {
  await gotoApp(page);

  await page.getByRole('button', { name: '繁中' }).click();
  await expect(page.getByRole('tab', { name: '元素' })).toBeVisible();
  await expect(page.getByRole('button', { name: '範本' })).toBeVisible();
  await expect(page.getByRole('button', { name: '繁中' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // The language is stored in localStorage and survives a reload.
  await page.reload();
  await expect(page.getByRole('tab', { name: '元素' })).toBeVisible();
  await expect(page.getByRole('button', { name: '繁中' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // And back to English (`exact` keeps "EN" from matching "Open").
  await page.getByRole('button', { name: 'EN', exact: true }).click();
  await expect(page.getByRole('tab', { name: 'Element' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'EN', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
