import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { gotoApp } from './helpers';

/** Stage geometry for the default 30 x 20 mm document at fit zoom. */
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

test('elements rotate by quarter turns from the properties panel', async ({ page }) => {
  await gotoApp(page);
  const geom = await stageGeometry(page);
  // The starter title text box spans x 1..29, y 1..5 mm; click its centre.
  await page.mouse.click(geom.ox + 15 * geom.pxPerMm, geom.oy + 3 * geom.pxPerMm);

  const rotation = page.locator('#panel-element').getByRole('group', { name: 'Rotation' });
  await expect(rotation.getByRole('button', { name: '0°', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await rotation.getByRole('button', { name: '90°', exact: true }).click();
  await expect(rotation.getByRole('button', { name: '90°', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(rotation.getByRole('button', { name: '0°', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false',
  );

  // The rotated element keeps its position; the rotation survives a reload
  // through the autosaved draft (accepting the restore prompt).
  await expect(
    page.locator('#panel-element').getByRole('spinbutton', { name: /^X/ }),
  ).toHaveValue('1');
  await page.waitForTimeout(800);
  page.once('dialog', (dialog) => void dialog.accept());
  await page.reload();
  const again = await stageGeometry(page);
  await page.mouse.click(again.ox + 15 * again.pxPerMm, again.oy + 3 * again.pxPerMm);
  const rotationAgain = page
    .locator('#panel-element')
    .getByRole('group', { name: 'Rotation' });
  await expect(rotationAgain.getByRole('button', { name: '90°', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
