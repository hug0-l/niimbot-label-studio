import { describe, expect, it } from 'vitest';
import { DEVICE_BY_ID } from '../deviceCatalog';
import { defaultPrinterSettings, isRollCanvas, rollCanvasSize } from './rollAuto';

const d11Pro = DEVICE_BY_ID['10039'];
const b21 = DEVICE_BY_ID['27'];

describe('roll auto-apply helpers', () => {
  it('normalizes catalog and official paper sizes into the physical canvas', () => {
    // Official lookup for the T14x40 roll reports 40 × 14 (outer paper width);
    // the D11 Pro prints a 12 mm strip across its head.
    expect(rollCanvasSize(40, 14, d11Pro)).toEqual({
      width_mm: 40,
      height_mm: 12,
      paper_width_mm: 14,
    });
    // Rotated input order is accepted.
    expect(rollCanvasSize(14, 40, d11Pro)).toEqual({
      width_mm: 40,
      height_mm: 12,
      paper_width_mm: 14,
    });
    // Editor-sized entries (already printable width) stay unchanged.
    expect(rollCanvasSize(30, 12, d11Pro)).toEqual({
      width_mm: 30,
      height_mm: 12,
      paper_width_mm: 12,
    });
    // A 25 mm paper roll on a 24 mm printable width (D101) clips to 24 mm.
    const d101 = DEVICE_BY_ID['44'];
    expect(rollCanvasSize(30, 25, d101).height_mm).toBe(24);
    // Wide-head B21 (printDirection 0): the pair is (across head, length).
    // A 50 mm roll clamps to the 48 mm printable width; the length is on y.
    expect(rollCanvasSize(50, 30, b21)).toEqual({
      width_mm: 48,
      height_mm: 30,
      paper_width_mm: 50,
    });
    expect(rollCanvasSize(40, 30, b21)).toEqual({
      width_mm: 40,
      height_mm: 30,
      paper_width_mm: 40,
    });
    expect(rollCanvasSize(60, 40, b21).width_mm).toBe(48);
  });

  it('never returns a degenerate size for invalid catalog values', () => {
    expect(rollCanvasSize(0, 0, d11Pro)).toEqual({
      width_mm: 1,
      height_mm: 12,
      paper_width_mm: 0,
    });
    expect(rollCanvasSize(Number.NaN, 40, d11Pro).width_mm).toBe(40);
  });

  it('builds printer settings from model defaults and the paper form', () => {
    expect(defaultPrinterSettings(d11Pro, 'gap')).toEqual({
      density: 3,
      label_type: 1,
      print_mode: 1,
      copies: 1,
    });
    expect(defaultPrinterSettings(d11Pro, 'transparent')).toMatchObject({
      label_type: 5,
    });
    expect(defaultPrinterSettings(b21, 'black')).toMatchObject({
      density: 3,
      label_type: 2,
    });
  });

  it('recognizes a physical roll canvas', () => {
    expect(isRollCanvas({ width_mm: 40, height_mm: 12 }, d11Pro)).toBe(true);
    expect(isRollCanvas({ width_mm: 30, height_mm: 12.1 }, d11Pro)).toBe(true);
    // Default starter document and portrait layouts are not roll canvases.
    expect(isRollCanvas({ width_mm: 30, height_mm: 20 }, d11Pro)).toBe(false);
    expect(isRollCanvas({ width_mm: 12, height_mm: 40 }, d11Pro)).toBe(false);
    // Wide-head B21: x is the strip across the head (<= 48 mm printable).
    expect(isRollCanvas({ width_mm: 48, height_mm: 30 }, b21)).toBe(true);
    expect(isRollCanvas({ width_mm: 40, height_mm: 30 }, b21)).toBe(true);
    // 50 mm across the head does not fit the 48 mm printable width.
    expect(isRollCanvas({ width_mm: 50, height_mm: 30 }, b21)).toBe(false);
  });
});
