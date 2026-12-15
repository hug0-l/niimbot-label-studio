import { describe, expect, it } from 'vitest';
import { DEVICE_BY_ID } from '../deviceCatalog';
import { printMetrics } from './printMetrics';

const d11Pro = DEVICE_BY_ID['10039'];
const d11 = DEVICE_BY_ID['20'];

describe('print metrics', () => {
  it('computes dots and dot rows at the printer resolution', () => {
    // D11 Pro: 300 dpi, 12 mm usable width = 142 dots.
    const metrics = printMetrics({ width_mm: 12, height_mm: 22 }, d11Pro);
    expect(metrics).toEqual({
      widthDots: 142,
      heightDots: 260,
      rows: 260,
      headDots: 142,
      fitsHead: true,
    });
  });

  it('flags labels wider than the print head', () => {
    const metrics = printMetrics({ width_mm: 30, height_mm: 20 }, d11Pro);
    expect(metrics.widthDots).toBe(354);
    expect(metrics.heightDots).toBe(236);
    expect(metrics.rows).toBe(236);
    expect(metrics.headDots).toBe(142);
    expect(metrics.fitsHead).toBe(false);
  });

  it('follows the model resolution', () => {
    // D11: 203 dpi, 12 mm usable width = 96 dots; 30 mm of length = 240 rows.
    const metrics = printMetrics({ width_mm: 12, height_mm: 30 }, d11);
    expect(metrics).toMatchObject({
      widthDots: 96,
      heightDots: 240,
      rows: 240,
      headDots: 96,
      fitsHead: true,
    });
  });

  it('never reports a zero-sized raster', () => {
    const metrics = printMetrics({ width_mm: 0, height_mm: 0 }, d11Pro);
    expect(metrics.widthDots).toBe(1);
    expect(metrics.heightDots).toBe(1);
    expect(metrics.rows).toBe(1);
  });

  it('measures the raster after the print rotation', () => {
    // A 40 x 12 mm landscape label turned 90 degrees: 12 mm across the head,
    // 40 mm of dot rows along the label.
    const metrics = printMetrics(
      { width_mm: 40, height_mm: 12, print_rotation: 90 },
      d11Pro,
    );
    expect(metrics).toEqual({
      widthDots: 142,
      heightDots: 472,
      rows: 472,
      headDots: 142,
      fitsHead: true,
    });
    // 180 keeps the axes (the raster is just upside down).
    expect(printMetrics({ width_mm: 12, height_mm: 22, print_rotation: 180 }, d11Pro)).toMatchObject(
      { widthDots: 142, heightDots: 260, rows: 260 },
    );
    // 270 is the other quarter turn.
    expect(printMetrics({ width_mm: 40, height_mm: 12, print_rotation: 270 }, d11Pro)).toMatchObject(
      { widthDots: 142, heightDots: 472, fitsHead: true },
    );
  });
});
