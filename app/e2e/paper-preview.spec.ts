import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { gotoApp } from './helpers';

/** Distinct fully opaque colours drawn on the paper preview layer. */
async function paperColors(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const canvas = document.querySelector('.canvas-area canvas') as HTMLCanvasElement | null;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return [];
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    const colors = new Set<string>();
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] !== 255) continue;
      colors.add(`${data[i]},${data[i + 1]},${data[i + 2]}`);
    }
    return [...colors];
  });
}

/** Click Export PNG and return the downloaded file bytes. */
async function exportPng(page: Page): Promise<Buffer> {
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export PNG' }).click();
  const download = await downloadPromise;
  const path = await download.path();
  if (!path) throw new Error('export produced no file');
  return readFileSync(path);
}

/** Decode an exported PNG in the browser and summarize its pixels. */
async function decodePng(page: Page, png: Buffer) {
  return page.evaluate(async (base64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${base64}`;
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = img.width;
    canvas.height = img.height;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('no 2d context');
    ctx.drawImage(img, 0, 0);
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let hash = 2166136261;
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i] < 250 || data[i + 1] < 250 || data[i + 2] < 250) ink += 1;
      hash ^= data[i];
      hash = Math.imul(hash, 16777619);
    }
    return {
      width: canvas.width,
      height: canvas.height,
      corner: Array.from(ctx.getImageData(2, 2, 1, 1).data),
      ink,
      hash: hash >>> 0,
    };
  }, png.toString('base64'));
}

async function choosePaper(page: Page, form: 'gap' | 'black' | 'continuous' | 'transparent') {
  await page.getByRole('tab', { name: 'Label' }).click();
  await page.getByLabel('Paper form').selectOption(form);
}

test('canvas background follows the paper form and the export stays clean', async ({ page }) => {
  await gotoApp(page);

  // Gap paper (the default) is a plain white label area.
  await expect.poll(async () => await paperColors(page)).toEqual(['255,255,255']);

  // Transparent paper shows a checkerboard inside the label area.
  await choosePaper(page, 'transparent');
  await expect
    .poll(async () => (await paperColors(page)).length)
    .toBeGreaterThan(1);
  expect(await paperColors(page)).toContain('255,255,255');

  // Black mark paper adds the black strip below the label edge.
  await choosePaper(page, 'black');
  await expect.poll(async () => (await paperColors(page)).includes('17,24,39')).toBe(true);

  // Continuous paper is plain white again.
  await choosePaper(page, 'continuous');
  await expect.poll(async () => await paperColors(page)).toEqual(['255,255,255']);

  // Export regression: the preview decoration never reaches the PNG. The
  // transparent (checkerboard) export must equal the plain gap export.
  await choosePaper(page, 'gap');
  const gapPng = await decodePng(page, await exportPng(page));
  await choosePaper(page, 'transparent');
  const transparentPng = await decodePng(page, await exportPng(page));

  expect(transparentPng.corner).toEqual([255, 255, 255, 255]);
  expect(transparentPng.ink).toBeGreaterThan(0);
  expect(transparentPng).toMatchObject({
    width: gapPng.width,
    height: gapPng.height,
    ink: gapPng.ink,
    hash: gapPng.hash,
  });
  // Default 40 × 12 mm at 300 dpi.
  expect(gapPng.width).toBe(472);
  expect(gapPng.height).toBe(142);
});
