import { describe, expect, it } from 'vitest';
import { DEVICE_BY_ID } from './deviceCatalog';
import { acrossHeadMm, fitPrintRotation } from './rotation';

describe('print rotation fitting', () => {
  it('measures the width across the print head after a quarter turn', () => {
    expect(acrossHeadMm(40, 12, 0)).toBe(40);
    expect(acrossHeadMm(40, 12, 90)).toBe(12);
    expect(acrossHeadMm(40, 12, 180)).toBe(40);
    expect(acrossHeadMm(40, 12, 270)).toBe(12);
    expect(acrossHeadMm(12, 40, 0)).toBe(12);
  });

  it('turns a landscape label so its short side faces a 12 mm head', () => {
    // 40 x 12 has to be turned; 0/180 become 90/270.
    expect(fitPrintRotation(40, 12, undefined, 12)).toBe(90);
    expect(fitPrintRotation(40, 12, 0, 12)).toBe(90);
    expect(fitPrintRotation(40, 12, 180, 12)).toBe(270);
    // Already fitting quarter turns are kept.
    expect(fitPrintRotation(40, 12, 90, 12)).toBe(90);
    expect(fitPrintRotation(40, 12, 270, 12)).toBe(270);
    // Portrait labels need no turn (or stay at 180).
    expect(fitPrintRotation(12, 40, undefined, 12)).toBe(0);
    expect(fitPrintRotation(12, 40, 180, 12)).toBe(180);
    // Turning a portrait label to landscape makes it rotate in place.
    expect(fitPrintRotation(12, 40, 90, 12)).toBe(180);
  });

  it('leaves wide-head models alone when no turn is needed', () => {
    const b21 = DEVICE_BY_ID['27']; // 50 mm printable width, printDirection 0
    expect(b21.printDirection).toBe(0);
    expect(fitPrintRotation(40, 30, 0, 48)).toBe(0);
    // A label longer than the head still gets the fitting quarter turn.
    expect(fitPrintRotation(60, 30, 0, 48)).toBe(90);
  });
});
