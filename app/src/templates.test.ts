import { describe, expect, it } from 'vitest';
import { niimbotTemplateMeta, parseNiimbotTemplate } from './templates';
import { ROTATIONS, normalizeRotation, rotateDocument } from './rotation';
import type { Rotation } from './rotation';

/**
 * Canvas rotation of converted templates.
 *
 * The synthetic template is a 30 × 20 mm label with a text box near the
 * top-left corner and a QR code at the bottom-right. Rotation is clockwise,
 * so the expected text box walks to the top-right (90), bottom-right (180)
 * and bottom-left (270).
 */

const W = 30;
const H = 20;

const TEMPLATE = {
  width: W,
  height: H,
  paccuracyName: 300,
  elements: [
    { type: 'text', x: 1, y: 2, width: 10, height: 4, value: 'Top left', fontSize: 2, zIndex: 0 },
    { type: 'qrcode', x: 18, y: 12, width: 6, height: 6, value: 'A', zIndex: 1 },
  ],
};

const EXPECTED_TEXT: Record<Rotation, { x: number; y: number; w: number; h: number }> = {
  0: { x: 1, y: 2, w: 10, h: 4 },
  90: { x: 14, y: 1, w: 4, h: 10 },
  180: { x: 19, y: 14, w: 10, h: 4 },
  270: { x: 2, y: 19, w: 4, h: 10 },
};

describe('template canvas rotation', () => {
  it('normalizes arbitrary angles to quarter turns', () => {
    expect(normalizeRotation(0)).toBe(0);
    expect(normalizeRotation(90)).toBe(90);
    expect(normalizeRotation(180)).toBe(180);
    expect(normalizeRotation(270)).toBe(270);
    expect(normalizeRotation(360)).toBe(0);
    expect(normalizeRotation(450)).toBe(90);
    expect(normalizeRotation(-90)).toBe(270);
    expect(normalizeRotation(undefined)).toBe(0);
    expect(normalizeRotation('180')).toBe(180);
  });

  for (const rotation of ROTATIONS) {
    it(`applies canvasRotate ${rotation} to the label and every element`, () => {
      const doc = parseNiimbotTemplate({ ...TEMPLATE, canvasRotate: rotation });
      // 90/270 swap the label dimensions, 0/180 keep them.
      const swap = rotation === 90 || rotation === 270;
      expect(doc.width_mm).toBe(swap ? H : W);
      expect(doc.height_mm).toBe(swap ? W : H);
      // Without an explicit print `rotate`, the view turn becomes the print
      // rotation so the loaded label still fits the print head.
      expect(doc.print_rotation ?? 0).toBe(rotation);

      // Every converted element stays inside the label.
      for (const element of doc.elements) {
        expect(element.x_mm).toBeGreaterThanOrEqual(0);
        expect(element.y_mm).toBeGreaterThanOrEqual(0);
        expect(element.x_mm + element.w_mm).toBeLessThanOrEqual(doc.width_mm + 0.001);
        expect(element.y_mm + element.h_mm).toBeLessThanOrEqual(doc.height_mm + 0.001);
      }

      // The top-left text box ends up where the clockwise turn puts it.
      const text = doc.elements[0];
      expect({ x: text.x_mm, y: text.y_mm, w: text.w_mm, h: text.h_mm }).toEqual(
        EXPECTED_TEXT[rotation],
      );

      // Stacking order is preserved.
      expect(doc.elements.map((element) => element.type)).toEqual(['text', 'qr']);
    });
  }

  it('reports the rotated size in the gallery metadata', () => {
    expect(niimbotTemplateMeta({ ...TEMPLATE, canvasRotate: 0 })).toMatchObject({
      width_mm: W,
      height_mm: H,
      elementCount: 2,
    });
    expect(niimbotTemplateMeta({ ...TEMPLATE, canvasRotate: 90 })).toMatchObject({
      width_mm: H,
      height_mm: W,
      elementCount: 2,
    });
    expect(niimbotTemplateMeta({ ...TEMPLATE, canvasRotate: 180 })).toMatchObject({
      width_mm: W,
      height_mm: H,
    });
    expect(niimbotTemplateMeta({ ...TEMPLATE, canvasRotate: 270 })).toMatchObject({
      width_mm: H,
      height_mm: W,
    });
  });

  it('prefers the template print orientation over the canvas view turn', () => {
    // The cloud templates for the D11 Pro are 40 x 12 mm with rotate 90.
    const doc = parseNiimbotTemplate({
      ...TEMPLATE,
      canvasRotate: 0,
      rotate: 90,
    });
    expect(doc.print_rotation).toBe(90);
    // rotate 0 is explicit: no print turn even when the view was turned.
    expect(
      parseNiimbotTemplate({ ...TEMPLATE, canvasRotate: 90, rotate: 0 }).print_rotation,
    ).toBeUndefined();
  });

  it('rotating four times returns the original geometry', () => {
    let doc = parseNiimbotTemplate({ ...TEMPLATE, canvasRotate: 0 });
    const boxes = doc.elements.map((element) => ({
      x: element.x_mm,
      y: element.y_mm,
      w: element.w_mm,
      h: element.h_mm,
    }));
    for (let turn = 0; turn < 4; turn += 1) doc = rotateDocument(doc, 90);
    expect(doc.width_mm).toBe(W);
    expect(doc.height_mm).toBe(H);
    expect(
      doc.elements.map((element) => ({
        x: element.x_mm,
        y: element.y_mm,
        w: element.w_mm,
        h: element.h_mm,
      })),
    ).toEqual(boxes);
  });
});
