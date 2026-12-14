import { expect, test } from '@playwright/test';
import { footer, gotoApp } from './helpers';

const menu = (page: import('@playwright/test').Page, name: string) =>
  page.getByRole('menu', { name });

test('element context menu: keyboard open, arrow navigation, duplicate, lock, hide', async ({
  page,
}) => {
  await gotoApp(page);
  await page
    .getByRole('navigation', { name: 'Element palette' })
    .getByRole('button', { name: 'Text' })
    .click();
  await expect(footer(page)).toContainText('4 elements');

  // Shift+F10 opens the element menu at the selected element, first item focused.
  await page.keyboard.press('Shift+F10');
  const elementMenu = menu(page, 'Element actions');
  await expect(elementMenu).toBeVisible();
  await expect(elementMenu.getByRole('menuitem', { name: 'Duplicate' })).toBeFocused();

  // Arrow keys move between enabled items, Home/End jump.
  await page.keyboard.press('ArrowDown');
  await expect(elementMenu.getByRole('menuitem', { name: 'Delete' })).toBeFocused();
  await page.keyboard.press('End');
  await expect(elementMenu.getByRole('menuitem', { name: 'Hide' })).toBeFocused();
  await page.keyboard.press('Home');
  await expect(elementMenu.getByRole('menuitem', { name: 'Duplicate' })).toBeFocused();

  // Enter duplicates the selection.
  await page.keyboard.press('Enter');
  await expect(elementMenu).toHaveCount(0);
  await expect(footer(page)).toContainText('5 elements');

  // Lock the duplicate, then hide it through the same menu.
  await page.keyboard.press('Shift+F10');
  await elementMenu.getByRole('menuitem', { name: 'Lock' }).click();
  await expect(footer(page)).toContainText('Locked');
  await page.keyboard.press('Shift+F10');
  await elementMenu.getByRole('menuitem', { name: 'Hide' }).click();
  await expect(footer(page)).toContainText('Hidden');

  // The hidden element can still be selected, so the menu stays available.
  await page.keyboard.press('Shift+F10');
  await elementMenu.getByRole('menuitem', { name: 'Show' }).click();
  await expect(footer(page)).not.toContainText('Hidden');
  await page.keyboard.press('Shift+F10');
  await elementMenu.getByRole('menuitem', { name: 'Unlock' }).click();
  await expect(footer(page)).not.toContainText('Locked');

  // Escape closes the menu.
  await page.keyboard.press('Shift+F10');
  await expect(elementMenu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(elementMenu).toHaveCount(0);
});

test('canvas context menu: select all, copy/paste, actual size and fit', async ({ page }) => {
  await gotoApp(page);
  const canvas = page.locator('.canvas-area');

  await canvas.click({ button: 'right', position: { x: 24, y: 24 } });
  const canvasMenu = menu(page, 'Canvas actions');
  await expect(canvasMenu).toBeVisible();
  await expect(canvasMenu.getByRole('menuitem', { name: 'Paste' })).toBeDisabled();

  // Select all makes every element part of the selection.
  await canvasMenu.getByRole('menuitem', { name: 'Select all' }).click();
  await expect(page.getByText('3 selected')).toBeVisible();

  // Copy the selection, then paste it from the canvas menu.
  await page.keyboard.press('Control+c');
  await canvas.click({ button: 'right', position: { x: 24, y: 24 } });
  const paste = canvasMenu.getByRole('menuitem', { name: 'Paste' });
  await expect(paste).toBeEnabled();
  await paste.click();
  await expect(footer(page)).toContainText('6 elements');

  // Actual size switches the zoom model; Fit to view turns it back off.
  const oneToOne = page.getByRole('button', { name: '1:1', exact: true });
  await canvas.click({ button: 'right', position: { x: 24, y: 24 } });
  await canvasMenu.getByRole('menuitem', { name: 'Actual size' }).click();
  await expect(oneToOne).toHaveAttribute('aria-pressed', 'true');
  await canvas.click({ button: 'right', position: { x: 24, y: 24 } });
  await canvasMenu.getByRole('menuitem', { name: 'Fit to view' }).click();
  await expect(oneToOne).toHaveAttribute('aria-pressed', 'false');

  // An outside click closes the menu.
  await canvas.click({ button: 'right', position: { x: 24, y: 24 } });
  await expect(canvasMenu).toBeVisible();
  await page.locator('.canvas-area').click({ position: { x: 300, y: 300 } });
  await expect(canvasMenu).toHaveCount(0);
});
