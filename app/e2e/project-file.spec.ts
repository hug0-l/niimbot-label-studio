import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('saves a project file and reopens it', async ({ page }, testInfo) => {
  await gotoApp(page);

  // Distinctive edits: a renamed layer and a changed value.
  await page.getByRole('tab', { name: 'Layers' }).click();
  const textRow = page.getByRole('option').filter({ hasText: 'Text 1' });
  // See layers.spec.ts: the row's pointer capture retargets a real dblclick.
  await textRow.getByText('Text 1').dispatchEvent('dblclick');
  const nameInput = page.getByRole('textbox', { name: 'Layer name' });
  await nameInput.fill('Saved Text');
  await nameInput.press('Enter');

  await page.getByRole('tab', { name: 'Values' }).click();
  await page.getByLabel('Value for title').fill('PROJECT-VALUE');

  // Save project -> browser download.
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save project' }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe('label.niimbotproj');
  const savedPath = testInfo.outputPath('label.niimbotproj');
  await download.saveAs(savedPath);

  // Change the document after saving so restoring is observable.
  await page.getByRole('tab', { name: 'Element' }).click();
  await page
    .getByRole('navigation', { name: 'Element palette' })
    .getByRole('button', { name: 'QR' })
    .click();
  await expect(footer(page)).toContainText('4 elements');

  // Open project -> confirm discarding the dirty document, then pick the file.
  page.on('dialog', (dialog) => void dialog.accept());
  const chooserPromise = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open project' }).click();
  const chooser = await chooserPromise;
  await chooser.setFiles(savedPath);

  await expect(footer(page)).toContainText('3 elements');
  await expect(page.getByRole('status')).toContainText('Opened project label.niimbotproj');

  await page.getByRole('tab', { name: 'Values' }).click();
  await expect(page.getByLabel('Value for title')).toHaveValue('PROJECT-VALUE');
  await page.getByRole('tab', { name: 'Layers' }).click();
  await expect(page.getByRole('option').filter({ hasText: 'Saved Text' })).toBeVisible();
});
