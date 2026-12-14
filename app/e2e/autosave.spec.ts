import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('offers to restore an autosaved draft and stops asking after dismissal', async ({ page }) => {
  await gotoApp(page);

  // Make an edit and wait for the debounced draft write (400 ms).
  await page
    .getByRole('navigation', { name: 'Element palette' })
    .getByRole('button', { name: 'Text' })
    .click();
  await expect(footer(page)).toContainText('4 elements');
  await page.waitForTimeout(800);

  const dialogs: string[] = [];
  page.on('dialog', (dialog) => {
    dialogs.push(dialog.message());
    void dialog.dismiss();
  });

  // Reload: the restore confirm appears; dismissing keeps the starter document.
  await page.reload();
  await expect.poll(() => dialogs.length).toBe(1);
  expect(dialogs[0]).toContain('autosaved draft');
  await expect(footer(page)).toContainText('3 elements');

  // The dismissed draft was cleared, so the next reload asks nothing.
  await page.reload();
  await page.waitForTimeout(400);
  expect(dialogs.length).toBe(1);
});
