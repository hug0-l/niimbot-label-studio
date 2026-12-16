import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { gotoApp } from './helpers';

/** Stage geometry for the default 40 × 12 mm document at fit zoom. */
async function stageGeometry(page: Page) {
  const area = await page.locator('.canvas-area').boundingBox();
  if (!area) throw new Error('canvas area not visible');
  const fit = Math.max(
    0.5,
    Math.min(40, (area.width - 128) / 40, (area.height - 128) / 12),
  );
  return {
    pxPerMm: fit,
    ox: area.x + (area.width - 40 * fit) / 2,
    oy: area.y + (area.height - 12 * fit) / 2,
  };
}

test('properties and the HUD update live while dragging', async ({ page }) => {
  await gotoApp(page);
  const geom = await stageGeometry(page);

  // The starter QR code sits at 29, 1.5 mm and is 9 × 9 mm; centre (33.5, 6).
  const start = { x: geom.ox + 33.5 * geom.pxPerMm, y: geom.oy + 6 * geom.pxPerMm };
  const panel = page.locator('#panel-element');
  const xInput = panel.getByRole('spinbutton', { name: /^X/ });
  const yInput = panel.getByRole('spinbutton', { name: /^Y/ });

  // Press on the element: it gets selected and its values are shown.
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await expect(xInput).toHaveValue(/29/);
  const before = { x: Number(await xInput.inputValue()), y: Number(await yInput.inputValue()) };

  // Move in steps without releasing the button.
  await page.mouse.move(start.x - 60, start.y + 20, { steps: 8 });

  // The HUD follows the element while the gesture is active …
  const hud = page.locator('.canvas-hud');
  await expect(hud).toBeVisible();
  await expect(hud).toContainText('9.0 × 9.0 mm');
  // … and the properties inputs already have the moved values.
  await expect
    .poll(async () => Number(await xInput.inputValue()))
    .not.toBe(before.x);
  const during = { x: Number(await xInput.inputValue()), y: Number(await yInput.inputValue()) };
  expect(during.x).toBeLessThan(before.x);
  expect(during.y).toBeGreaterThan(before.y);

  // Releasing commits the same value and hides the HUD.
  await page.mouse.up();
  await expect(hud).toHaveCount(0);
  expect(Number(await xInput.inputValue())).toBe(during.x);
  expect(Number(await yInput.inputValue())).toBe(during.y);
  // Snapping (1 mm grid by default) survived the live path.
  expect(during.x % 1).toBe(0);
  expect(during.y % 1).toBe(0);
});

test('properties update live while resizing with the transformer', async ({ page }) => {
  await gotoApp(page);
  const geom = await stageGeometry(page);
  const panel = page.locator('#panel-element');
  const widthInput = panel.getByRole('spinbutton', { name: /^Width/ });

  // Select the starter QR (29, 1.5 mm, 9 × 9 mm).
  await page.mouse.click(
    geom.ox + 33.5 * geom.pxPerMm,
    geom.oy + 6 * geom.pxPerMm,
  );
  await expect(widthInput).toHaveValue(/9/);
  const before = Number(await widthInput.inputValue());

  // Grab the bottom-right transformer anchor (2 px padding around the box).
  const anchor = {
    x: geom.ox + 38 * geom.pxPerMm + 2,
    y: geom.oy + 10.5 * geom.pxPerMm + 2,
  };
  await page.mouse.move(anchor.x, anchor.y);
  await page.mouse.down();
  await page.mouse.move(anchor.x + 30, anchor.y + 20, { steps: 8 });

  await expect(page.locator('.canvas-hud')).toBeVisible();
  await expect
    .poll(async () => Number(await widthInput.inputValue()))
    .toBeGreaterThan(before);

  await page.mouse.up();
  await expect(page.locator('.canvas-hud')).toHaveCount(0);
});

test('fit text to box shows the computed effective size', async ({ page }) => {
  await gotoApp(page);
  const palette = page.getByRole('navigation', { name: 'Element palette' });
  await palette.getByRole('button', { name: 'Text' }).click();

  const panel = page.locator('#panel-element');
  const toggle = panel.getByRole('checkbox', { name: 'Fit text to box' });
  await expect(toggle).not.toBeChecked();
  const effective = page.getByTestId('effective-font-size');
  await expect(effective).toHaveCount(0);

  await toggle.check();
  await expect(effective).toBeVisible();
  const initial = await effective.textContent();
  expect(initial).toContain('2.5 mm');

  // Narrowing the box forces the text to wrap and shrink.
  const widthInput = panel.getByRole('spinbutton', { name: /^Width/ });
  await widthInput.fill('2');
  await widthInput.press('Enter');
  await expect
    .poll(async () => await effective.textContent())
    .not.toBe(initial);
});
