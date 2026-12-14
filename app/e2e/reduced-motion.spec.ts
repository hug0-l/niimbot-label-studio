import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

// Every animation must fall back to instant with the OS reduced-motion setting.
test.use({ reducedMotion: 'reduce' });

test('the editor stays fully usable with reduced motion', async ({ page }) => {
  await gotoApp(page);

  // Panel switching still renders the right panel.
  await page.getByRole('tab', { name: 'Values' }).click();
  await expect(page.getByLabel('Value for title')).toBeVisible();
  await page.getByRole('tab', { name: 'Element' }).click();
  await expect(page.getByText('No element selected')).toBeVisible();

  // Adding an element and opening the context menu works.
  await page
    .getByRole('navigation', { name: 'Element palette' })
    .getByRole('button', { name: 'Text' })
    .click();
  await expect(footer(page)).toContainText('4 elements');
  await page.keyboard.press('Shift+F10');
  const menu = page.getByRole('menu', { name: 'Element actions' });
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);

  // The templates modal opens and closes (the exit is instant, not animated).
  await page.getByRole('button', { name: 'Templates' }).click();
  const dialog = page.getByRole('dialog', { name: 'Templates' });
  await expect(dialog).toBeVisible();
  await page.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);

  // Reduced motion is really active in this context.
  const reduced = await page.evaluate(
    () => window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  );
  expect(reduced).toBe(true);
});
