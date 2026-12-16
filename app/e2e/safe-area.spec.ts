import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { gotoApp } from './helpers';

/** Click Export PNG and return the downloaded bytes. */
async function exportPng(page: Page): Promise<Buffer> {
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export PNG' }).click();
  const download = await downloadPromise;
  const path = await download.path();
  if (!path) throw new Error('export produced no file');
  return readFileSync(path);
}

/**
 * Count the guide pixels across the stage canvases: the red strip beyond the
 * print head and the amber safe-margin rectangle (both live on the overlay).
 */
async function canvasColorCounts(page: Page): Promise<{ red: number; amber: number }> {
  return page.evaluate(() => {
    let red = 0;
    let amber = 0;
    const canvases = document.querySelectorAll('.canvas-area canvas');
    for (const canvas of Array.from(canvases) as HTMLCanvasElement[]) {
      const ctx = canvas.getContext('2d');
      if (!ctx) continue;
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i];
        const g = data[i + 1];
        const b = data[i + 2];
        // Red keeps green and blue equal; amber has far more green than blue.
        if (r > g + 12 && r > b + 12 && Math.abs(g - b) <= 12) red += 1;
        if (r > 230 && g > 150 && g < 250 && b < 190 && g - b > 40) amber += 1;
      }
    }
    return { red, amber };
  });
}

test('safe-area guides toggle, persist and never change the exported PNG', async ({ page }) => {
  await gotoApp(page);
  const toggle = page.getByRole('button', { name: 'Safe area' });
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');

  // The starter label fits the 12 mm D11 Pro head, so make it 20 mm tall
  // through the custom fields: the strip beyond the head becomes visible.
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByRole('button', { name: 'Custom', exact: true }).click();
  const height = page.locator('#panel-label').getByRole('spinbutton', { name: /^Height/ });
  await height.fill('20');
  await height.press('Enter');

  await expect.poll(async () => (await canvasColorCounts(page)).red).toBeGreaterThan(0);
  await expect.poll(async () => (await canvasColorCounts(page)).amber).toBeGreaterThan(0);
  const withGuides = await exportPng(page);

  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  expect(await page.evaluate(() => localStorage.getItem('niimbot.safeArea'))).toBe('0');
  await expect.poll(async () => (await canvasColorCounts(page)).red).toBe(0);
  await expect.poll(async () => (await canvasColorCounts(page)).amber).toBe(0);

  // The guides are preview-only: the exported PNG is byte-identical.
  const withoutGuides = await exportPng(page);
  expect(withoutGuides.equals(withGuides)).toBe(true);

  // Toggling back restores the guides and still exports the same PNG.
  await toggle.click();
  await expect.poll(async () => (await canvasColorCounts(page)).red).toBeGreaterThan(0);
  expect((await exportPng(page)).equals(withGuides)).toBe(true);

  // The choice survives a reload.
  await page.reload();
  await expect(page.getByRole('button', { name: 'Safe area' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

test('the not-printable strip hides when the label fits the print head', async ({ page }) => {
  await gotoApp(page);
  // Start from a blank label so no element-overflow outlines add red pixels.
  page.once('dialog', (dialog) => void dialog.accept());
  await page.getByRole('button', { name: 'New' }).click();
  await page.getByRole('tab', { name: 'Label' }).click();
  // 12 mm high = the D11 Pro printable width (landscape label 30 × 12 mm).
  await page.getByRole('button', { name: '30 × 12 mm' }).click();

  // No strip and no elements: only a few anti-aliased guide pixels may read as
  // reddish, versus thousands for the shaded strip.
  await expect
    .poll(async () => (await canvasColorCounts(page)).red)
    .toBeLessThan(50);
  // The safe-margin guide and its bleed hatch still mark the label.
  await expect.poll(async () => (await canvasColorCounts(page)).amber).toBeGreaterThan(0);
});

test('cut preview toggles, persists, remembers its radius and never changes export', async ({
  page,
}) => {
  await gotoApp(page);
  const toggle = page.getByRole('button', { name: 'Cut preview' });
  await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  const before = await exportPng(page);

  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => localStorage.getItem('niimbot.cutPreview'))).toBe('1');

  const radius = page.getByLabel('Cut corner radius (mm)');
  await expect(radius).toHaveValue('1.5');
  await radius.fill('3');
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('niimbot.cutRadius')))
    .toBe('3');

  // Preview-only: the exported PNG is byte-identical with the cut preview on.
  expect((await exportPng(page)).equals(before)).toBe(true);

  await page.reload();
  await expect(page.getByRole('button', { name: 'Cut preview' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(page.getByLabel('Cut corner radius (mm)')).toHaveValue('3');
});

test('overflowing elements get a red outline on the part outside the paper', async ({
  page,
}) => {
  await gotoApp(page);
  // Switching to the 30 x 12 mm preset adapts the design to fit, so no
  // overflow. Manually shrinking the custom height afterwards (without the
  // preset adaptation) makes the lower elements stick out below the paper.
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByRole('button', { name: '30 × 12 mm' }).click();
  expect((await canvasColorCounts(page)).red).toBeLessThan(50);

  await page.getByRole('button', { name: 'Custom', exact: true }).click();
  const height = page
    .locator('#panel-label')
    .getByRole('spinbutton', { name: /^Height/ });
  await height.fill('8');
  await height.press('Enter');

  const guidesOn = (await canvasColorCounts(page)).red;
  expect(guidesOn).toBeGreaterThan(2000);

  // Switching the guides off removes the overflow outline too.
  await page.getByRole('button', { name: 'Safe area' }).click();
  await expect.poll(async () => (await canvasColorCounts(page)).red).toBe(0);
});
