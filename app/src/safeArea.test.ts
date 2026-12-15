import { describe, expect, it } from 'vitest';
import {
  BLEED_HATCH_SPACING_MM,
  DEFAULT_CUT_RADIUS_MM,
  SAFE_MARGIN_MM,
  bleedHatchSegments,
  overflowGuides,
  overflowRects,
  parseCutPreviewEnabled,
  parseCutRadiusMm,
  parseSafeAreaEnabled,
  parseSafeMarginMm,
  safeMarginRect,
  serializeCutPreviewEnabled,
  serializeSafeAreaEnabled,
} from './safeArea';

describe('safe area guides', () => {
  it('defaults the toggle to on and round-trips it', () => {
    expect(parseSafeAreaEnabled(null)).toBe(true);
    expect(parseSafeAreaEnabled('1')).toBe(true);
    expect(parseSafeAreaEnabled('0')).toBe(false);
    expect(parseSafeAreaEnabled('false')).toBe(false);
    expect(serializeSafeAreaEnabled(true)).toBe('1');
    expect(serializeSafeAreaEnabled(false)).toBe('0');
  });

  it('defaults the margin to 0.9 mm and rejects malformed values', () => {
    expect(SAFE_MARGIN_MM).toBe(0.9);
    expect(parseSafeMarginMm(null)).toBe(0.9);
    expect(parseSafeMarginMm('1.5')).toBe(1.5);
    expect(parseSafeMarginMm('0')).toBe(0.9);
    expect(parseSafeMarginMm('-2')).toBe(0.9);
    expect(parseSafeMarginMm('abc')).toBe(0.9);
  });

  it('insets the safe margin rectangle inside the label', () => {
    expect(safeMarginRect(30, 20)).toEqual({ x: 0.9, y: 0.9, w: 28.2, h: 18.2 });
    expect(safeMarginRect(30, 20, 2)).toEqual({ x: 2, y: 2, w: 26, h: 16 });
  });

  it('returns null when the margins would cross', () => {
    expect(safeMarginRect(1, 20)).toBeNull();
    expect(safeMarginRect(20, 1)).toBeNull();
    expect(safeMarginRect(1, 1, 0.5)).toBeNull();
  });

  it('parses the cut-preview toggle (default off) and radius (default 1.5 mm)', () => {
    expect(parseCutPreviewEnabled(null)).toBe(false);
    expect(parseCutPreviewEnabled('1')).toBe(true);
    expect(parseCutPreviewEnabled('true')).toBe(true);
    expect(parseCutPreviewEnabled('0')).toBe(false);
    expect(serializeCutPreviewEnabled(true)).toBe('1');
    expect(serializeCutPreviewEnabled(false)).toBe('0');
    expect(DEFAULT_CUT_RADIUS_MM).toBe(1.5);
    expect(parseCutRadiusMm(null)).toBe(1.5);
    expect(parseCutRadiusMm('0')).toBe(0);
    expect(parseCutRadiusMm('2.5')).toBe(2.5);
    expect(parseCutRadiusMm('-1')).toBe(1.5);
    expect(parseCutRadiusMm('99')).toBe(1.5);
    expect(parseCutRadiusMm('abc')).toBe(1.5);
  });

  it('hatches the bleed band (paper minus safe area) with 45-degree lines', () => {
    const safe = { x: 0.9, y: 0.9, w: 28.2, h: 18.2 };
    const segments = bleedHatchSegments(30, 20, safe, BLEED_HATCH_SPACING_MM);
    expect(segments.length).toBeGreaterThan(10);
    for (const s of segments) {
      // Endpoints stay on the paper rectangle.
      for (const [x, y] of [
        [s.x1, s.y1],
        [s.x2, s.y2],
      ]) {
        expect(x).toBeGreaterThanOrEqual(-1e-9);
        expect(x).toBeLessThanOrEqual(30 + 1e-9);
        expect(y).toBeGreaterThanOrEqual(-1e-9);
        expect(y).toBeLessThanOrEqual(20 + 1e-9);
      }
      // 45-degree slope.
      expect(s.x2 - s.x1).toBeCloseTo(s.y2 - s.y1, 6);
      expect(s.x2).toBeGreaterThan(s.x1);
      // The midpoint of every segment lies outside the safe rectangle.
      const mx = (s.x1 + s.x2) / 2;
      const my = (s.y1 + s.y2) / 2;
      const insideSafe =
        mx > safe.x + 1e-6 &&
        mx < safe.x + safe.w - 1e-6 &&
        my > safe.y + 1e-6 &&
        my < safe.y + safe.h - 1e-6;
      expect(insideSafe).toBe(false);
    }
  });

  it('hatches the whole label when there is no safe rectangle', () => {
    const segments = bleedHatchSegments(10, 10, null, 2);
    expect(segments.length).toBeGreaterThan(0);
    for (const s of segments) {
      expect(s.x1).toBeGreaterThanOrEqual(0);
      expect(s.x2).toBeLessThanOrEqual(10);
    }
  });

  it('splits element overflow into the parts outside the paper', () => {
    // Fully inside: no guides.
    expect(overflowRects(40, 12, { x: 1, y: 1, w: 10, h: 5 })).toEqual([]);
    // Crossing the left edge only.
    expect(overflowRects(40, 12, { x: -2, y: 1, w: 5, h: 4 })).toEqual([
      { x: -2, y: 1, w: 2, h: 4 },
    ]);
    // Beyond the right edge and below the bottom edge: two disjoint pieces.
    const rects = overflowRects(40, 12, { x: 38, y: 9, w: 5, h: 5 });
    expect(rects).toEqual([
      { x: 40, y: 9, w: 3, h: 5 },
      { x: 38, y: 12, w: 2, h: 2 },
    ]);
    // Above the top edge, horizontally inside the paper.
    expect(overflowRects(40, 12, { x: 5, y: -1, w: 6, h: 3 })).toEqual([
      { x: 5, y: -1, w: 6, h: 1 },
    ]);
    // Completely outside on the right: one full-size piece.
    expect(overflowRects(40, 12, { x: 45, y: 2, w: 4, h: 3 })).toEqual([
      { x: 45, y: 2, w: 4, h: 3 },
    ]);
  });

  it('collects overflow guides per element and ignores hidden-safe boxes', () => {
    const guides = overflowGuides(40, 12, [
      { id: 'a', x_mm: 2, y_mm: 2, w_mm: 10, h_mm: 4 },
      { id: 'b', x_mm: 38, y_mm: 0, w_mm: 6, h_mm: 4 },
    ]);
    expect(guides).toEqual([{ id: 'b', x: 40, y: 0, w: 4, h: 4 }]);
  });
});
