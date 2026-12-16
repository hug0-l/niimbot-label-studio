import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { footer, gotoApp } from './helpers';

/** Click Export PNG and return the downloaded bytes. */
async function exportPng(page: Page): Promise<Buffer> {
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export PNG' }).click();
  const download = await downloadPromise;
  const path = await download.path();
  if (!path) throw new Error('download has no path');
  return readFileSync(path);
}

/** Stage geometry of the default 40 × 12 mm document for the current view turn. */
async function stageGeometry(page: Page, rotation: number) {
  const area = await page.locator('.canvas-area').boundingBox();
  if (!area) throw new Error('canvas area not visible');
  const swap = rotation === 90 || rotation === 270;
  const fit = Math.max(
    0.5,
    Math.min(
      40,
      (area.width - 128) / (swap ? 12 : 40),
      (area.height - 128) / (swap ? 40 : 12),
    ),
  );
  return {
    fit,
    ox: area.x + (area.width - 40 * fit) / 2,
    oy: area.y + (area.height - 12 * fit) / 2,
  };
}

test('view rotation never changes the exported PNG', async ({ page }) => {
  await gotoApp(page);
  const rotate = page.getByRole('button', { name: /Rotate view/ });
  await expect(rotate).toHaveAttribute('aria-label', 'Rotate view, currently 0 degrees');
  const before = await exportPng(page);

  // Every quarter turn re-exports byte-identical PNGs.
  for (const degrees of [90, 180, 270, 0]) {
    await rotate.click();
    await expect(rotate).toHaveAttribute(
      'aria-label',
      `Rotate view, currently ${degrees} degrees`,
    );
    // The document itself is untouched.
    await expect(footer(page)).toContainText('40 × 12 mm');
    const after = await exportPng(page);
    expect(after.equals(before)).toBe(true);
  }
});

test('elements stay selectable in every view rotation', async ({ page }) => {
  await gotoApp(page);
  const rotate = page.getByRole('button', { name: /Rotate view/ });

  // The starter QR code is 9 × 9 mm centred at (33.5, 6) mm: 13.5 mm right of
  // the label centre (20, 6). A clockwise view turn moves that point.
  for (const rotation of [90, 180, 270, 0]) {
    await rotate.click();
    await expect(rotate).toHaveAttribute(
      'aria-label',
      `Rotate view, currently ${rotation} degrees`,
    );
    const { fit, ox, oy } = await stageGeometry(page, rotation);
    const center = { x: ox + 20 * fit, y: oy + 6 * fit };
    const offsets: Record<number, { x: number; y: number }> = {
      0: { x: 13.5 * fit, y: 0 },
      90: { x: 0, y: 13.5 * fit },
      180: { x: -13.5 * fit, y: 0 },
      270: { x: 0, y: -13.5 * fit },
    };
    await page.mouse.click(center.x + offsets[rotation].x, center.y + offsets[rotation].y);
    await expect(footer(page)).toContainText('QR code selected');
  }
});

test('dragging still snaps to the grid in a rotated view', async ({ page }) => {
  await gotoApp(page);
  const rotate = page.getByRole('button', { name: /Rotate view/ });
  await rotate.click(); // 90 degrees

  const { fit, ox, oy } = await stageGeometry(page, 90);
  // Rotated QR center: 13.5 mm below the label centre.
  const start = { x: ox + 20 * fit, y: oy + 19.5 * fit };
  const xInput = page.locator('#panel-element').getByRole('spinbutton', { name: /^X/ });
  const yInput = page.locator('#panel-element').getByRole('spinbutton', { name: /^Y/ });

  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + 2 * fit, start.y + 3 * fit, { steps: 8 });
  await page.mouse.up();

  await expect(footer(page)).toContainText('QR code selected');
  // Snap is on by default (1 mm), so the stored position stays on the grid.
  const x = Number(await xInput.inputValue());
  const y = Number(await yInput.inputValue());
  expect(x % 1).toBe(0);
  expect(y % 1).toBe(0);
  expect(x).toBeGreaterThanOrEqual(0);
  expect(y).toBeGreaterThanOrEqual(0);
});
