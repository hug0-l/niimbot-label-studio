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

test('properties and the HUD update live while dragging', async ({ page }) => {
  await gotoApp(page);
  const geom = await stageGeometry(page);

  // The starter QR code sits at 12.5, 14.5 mm and is 5 × 5 mm.
  const start = { x: geom.ox + 15 * geom.pxPerMm, y: geom.oy + 17 * geom.pxPerMm };
  const panel = page.locator('#panel-element');
  const xInput = panel.getByRole('spinbutton', { name: /^X/ });
  const yInput = panel.getByRole('spinbutton', { name: /^Y/ });

  // Press on the element: it gets selected and its values are shown.
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await expect(xInput).toHaveValue(/12\.5/);
  const before = { x: Number(await xInput.inputValue()), y: Number(await yInput.inputValue()) };

  // Move in steps without releasing the button.
  await page.mouse.move(start.x + 60, start.y + 40, { steps: 8 });

  // The HUD follows the element while the gesture is active …
  const hud = page.locator('.canvas-hud');
  await expect(hud).toBeVisible();
  await expect(hud).toContainText('5.0 × 5.0 mm');
  // … and the properties inputs already have the moved values.
  await expect
    .poll(async () => Number(await xInput.inputValue()))
    .not.toBe(before.x);
  const during = { x: Number(await xInput.inputValue()), y: Number(await yInput.inputValue()) };
  expect(during.x).toBeGreaterThan(before.x);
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

  // Select the starter QR (12.5, 14.5 mm, 5 × 5 mm).
  await page.mouse.click(
    geom.ox + 15 * geom.pxPerMm,
    geom.oy + 17 * geom.pxPerMm,
  );
  await expect(widthInput).toHaveValue(/5/);
  const before = Number(await widthInput.inputValue());

  // Grab the bottom-right transformer anchor (2 px padding around the box).
  const anchor = {
    x: geom.ox + 17.5 * geom.pxPerMm + 2,
    y: geom.oy + 19.5 * geom.pxPerMm + 2,
  };
  await page.mouse.move(anchor.x, anchor.y);
  await page.mouse.down();
  await page.mouse.move(anchor.x + 50, anchor.y + 30, { steps: 8 });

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
  await expect(effective).not.toHaveText(initial ?? '');

  // Disabling the option removes the readout again.
  await toggle.uncheck();
  await expect(effective).toHaveCount(0);
});
