import { expect, test } from '@playwright/test';
import { footer, gotoApp, trackPageErrors } from './helpers';

test('loads the editor with the starter document and no console errors', async ({ page }) => {
  const errors = trackPageErrors(page);

  await gotoApp(page);

  await expect(page).toHaveTitle(/Label Studio/);
  await expect(footer(page)).toContainText('30 × 20 mm');
  await expect(footer(page)).toContainText('300 dpi');
  await expect(footer(page)).toContainText('3 elements');
  await expect(page.getByRole('tab', { name: 'Element' })).toHaveAttribute(
    'aria-selected',
    'true',
  );

  // Let the Konva stage settle before checking that nothing logged an error.
  await page.waitForTimeout(500);
  expect(errors).toEqual([]);
});
