import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { gotoApp } from './helpers';

/** Stage geometry for the default 30 × 20 mm document at fit zoom. */
async function stageGeometry(page: Page) {
  const area = await page.locator('.canvas-area').boundingBox();
  if (!area) throw new Error('canvas area not visible');
  const fit = Math.max(
    0.5,
    Math.min(40, (area.width - 128) / 30, (area.height - 128) / 20),
  );
  return {
    pxPerMm: fit,
    ox: area.x + (area.width - 30 * fit) / 2,
    oy: area.y + (area.height - 20 * fit) / 2,
  };
}

/** Drag the pointer from a page position by a pixel offset. */
async function drag(page: Page, x: number, y: number, dx: number, dy: number) {
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 8 });
  await page.mouse.up();
}

test('snaps element moves to the selected grid and persists the setting', async ({ page }) => {
  await gotoApp(page);

  const snapToggle = page.getByRole('button', { name: 'Snap', exact: true });
  const gridSelect = page.getByLabel('Snap grid size');
  const xInput = page.locator('#panel-element').getByRole('spinbutton', { name: /^X/ });
  const yInput = page.locator('#panel-element').getByRole('spinbutton', { name: /^Y/ });

  // Snap is on by default with a 1 mm grid.
  await expect(snapToggle).toHaveAttribute('aria-pressed', 'true');
  await expect(gridSelect).toHaveValue('1');

  const geom = await stageGeometry(page);
  // The starter QR code sits at 12.5, 14.5 mm and is 5 × 5 mm.
  const qrCenter = {
    x: geom.ox + 15 * geom.pxPerMm,
    y: geom.oy + 17 * geom.pxPerMm,
  };

  await drag(page, qrCenter.x, qrCenter.y, 63, 41);

  // The dragged element is selected; its stored position is on the 1 mm grid.
  const x1 = Number(await xInput.inputValue());
  const y1 = Number(await yInput.inputValue());
  expect(x1 % 1).toBe(0);
  expect(y1 % 1).toBe(0);

  // Switch to a 5 mm grid and drag the element again.
  await gridSelect.selectOption('5');
  await drag(
    page,
    geom.ox + (x1 + 2.5) * geom.pxPerMm,
    geom.oy + (y1 + 2.5) * geom.pxPerMm,
    -74,
    52,
  );
  const x2 = Number(await xInput.inputValue());
  const y2 = Number(await yInput.inputValue());
  expect(x2 % 5).toBe(0);
  expect(y2 % 5).toBe(0);

  // The toggle and grid are persisted in localStorage.
  await snapToggle.click();
  await expect(snapToggle).toHaveAttribute('aria-pressed', 'false');
  const stored = await page.evaluate(() => localStorage.getItem('niimbot.snap'));
  expect(JSON.parse(stored ?? 'null')).toEqual({ enabled: false, gridMm: 5 });
});
