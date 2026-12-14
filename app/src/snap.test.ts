import { describe, expect, it } from 'vitest';
import {
  DEFAULT_SNAP_SETTINGS,
  SNAP_GRID_OPTIONS_MM,
  parseSnapSettings,
  sanitizeSnapSettings,
  serializeSnapSettings,
  snapClamp,
  snapMm,
  snapRectToBounds,
} from './snap';

describe('snapMm', () => {
  it('rounds to the nearest grid multiple', () => {
    expect(snapMm(1.24, 1)).toBe(1);
    expect(snapMm(1.5, 1)).toBe(2);
    expect(snapMm(1.26, 0.5)).toBe(1.5);
    expect(snapMm(2.2, 0.5)).toBe(2);
    expect(snapMm(7.4, 5)).toBe(5);
    expect(snapMm(7.6, 5)).toBe(10);
  });

  it('trims binary floating point noise', () => {
    expect(snapMm(0.3, 0.1)).toBe(0.3);
    expect(snapMm(1.1, 0.1)).toBe(1.1);
  });

  it('does not snap with a zero or invalid grid', () => {
    expect(snapMm(3.7, 0)).toBe(3.7);
    expect(snapMm(3.7, -1)).toBe(3.7);
    expect(snapMm(3.7, Number.NaN)).toBe(3.7);
    expect(snapMm(Number.NaN, 1)).toBeNaN();
  });
});

describe('snapClamp', () => {
  it('snaps and keeps the value inside the range', () => {
    expect(snapClamp(4.4, 1, 0, 3)).toBe(3);
    expect(snapClamp(-0.4, 1, 0)).toBe(0);
    expect(snapClamp(2.6, 1, 0)).toBe(3);
  });
});

describe('snapRectToBounds', () => {
  const bounds = { width: 30, height: 20 };

  it('snaps the origin and the size', () => {
    expect(snapRectToBounds({ x: 1.2, y: 2.4, w: 9.6, h: 4.4 }, 1, bounds)).toEqual({
      x: 1,
      y: 2,
      w: 10,
      h: 4,
    });
  });

  it('clamps the rectangle inside the label', () => {
    expect(snapRectToBounds({ x: 28, y: 19, w: 5, h: 3 }, 1, bounds)).toEqual({
      x: 25,
      y: 17,
      w: 5,
      h: 3,
    });
    expect(snapRectToBounds({ x: 0, y: 0, w: 99, h: 99 }, 1, bounds)).toEqual({
      x: 0,
      y: 0,
      w: 30,
      h: 20,
    });
  });

  it('keeps a minimum size', () => {
    expect(snapRectToBounds({ x: 0, y: 0, w: 0.2, h: 0.2 }, 0.5, bounds)).toEqual({
      x: 0,
      y: 0,
      w: 1,
      h: 1,
    });
  });
});

describe('snap settings persistence', () => {
  it('offers the documented grid sizes', () => {
    expect(SNAP_GRID_OPTIONS_MM).toEqual([0.5, 1, 5]);
    expect(DEFAULT_SNAP_SETTINGS.gridMm).toBe(1);
  });

  it('parses stored settings with safe fallbacks', () => {
    expect(parseSnapSettings(null)).toEqual(DEFAULT_SNAP_SETTINGS);
    expect(parseSnapSettings('not json')).toEqual(DEFAULT_SNAP_SETTINGS);
    expect(parseSnapSettings('{"enabled":false,"gridMm":5}')).toEqual({
      enabled: false,
      gridMm: 5,
    });
    // Unknown grid sizes fall back to 1 mm.
    expect(parseSnapSettings('{"enabled":false,"gridMm":2}')).toEqual({
      enabled: false,
      gridMm: 1,
    });
    expect(sanitizeSnapSettings({ gridMm: 0.5 })).toEqual({ enabled: true, gridMm: 0.5 });
    expect(sanitizeSnapSettings(null)).toEqual(DEFAULT_SNAP_SETTINGS);
  });

  it('round-trips through serialize', () => {
    const settings = { enabled: false, gridMm: 5 };
    expect(parseSnapSettings(serializeSnapSettings(settings))).toEqual(settings);
  });
});
