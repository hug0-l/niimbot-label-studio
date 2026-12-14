import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

test('adds, edits and deletes a text element', async ({ page }) => {
  await gotoApp(page);

  // Add a text element: it is selected immediately, so the element tab opens.
  const palette = page.getByRole('navigation', { name: 'Element palette' });
  await palette.getByRole('button', { name: 'Text' }).click();
  await expect(footer(page)).toContainText('4 elements');
  await expect(footer(page)).toContainText('Text selected');
  await expect(page.getByRole('tab', { name: 'Element' })).toHaveAttribute(
    'aria-selected',
    'true',
  );

  // Edit the content through the properties panel.
  const textArea = page.locator('#panel-element textarea');
  await expect(textArea).toHaveValue('Text');
  await textArea.fill('Hello E2E');
  await expect(textArea).toHaveValue('Hello E2E');

  // Delete it again; the layer count and the selection go away.
  await page
    .locator('#panel-element')
    .getByRole('button', { name: 'Delete', exact: true })
    .click();
  await expect(footer(page)).toContainText('3 elements');
  await expect(footer(page)).toContainText('Nothing selected');
  await expect(page.getByText('No element selected')).toBeVisible();
});
