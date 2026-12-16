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

test('elements rotate by quarter turns from the properties panel', async ({ page }) => {
  await gotoApp(page);
  const geom = await stageGeometry(page);
  // The starter title text box spans x 1.2..25.2, y 0.9..4.9 mm; click its centre.
  await page.mouse.click(
    geom.ox + 13.2 * geom.pxPerMm,
    geom.oy + 2.9 * geom.pxPerMm,
  );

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
  ).toHaveValue('1.2');
  await page.waitForTimeout(800);
  page.once('dialog', (dialog) => void dialog.accept());
  await page.reload();
  const again = await stageGeometry(page);
  await page.mouse.click(
    again.ox + 13.2 * again.pxPerMm,
    again.oy + 2.9 * again.pxPerMm,
  );
  const rotationAgain = page
    .locator('#panel-element')
    .getByRole('group', { name: 'Rotation' });
  await expect(rotationAgain.getByRole('button', { name: '90°', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
