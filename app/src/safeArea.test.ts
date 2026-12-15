import { describe, expect, it } from 'vitest';
import {
  SAFE_MARGIN_MM,
  parseSafeAreaEnabled,
  parseSafeMarginMm,
  safeMarginRect,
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

  it('defaults the margin and rejects malformed values', () => {
    expect(parseSafeMarginMm(null)).toBe(SAFE_MARGIN_MM);
    expect(parseSafeMarginMm('1.5')).toBe(1.5);
    expect(parseSafeMarginMm('0')).toBe(SAFE_MARGIN_MM);
    expect(parseSafeMarginMm('-2')).toBe(SAFE_MARGIN_MM);
    expect(parseSafeMarginMm('abc')).toBe(SAFE_MARGIN_MM);
  });

  it('insets the safe margin rectangle inside the label', () => {
    expect(safeMarginRect(30, 20)).toEqual({ x: 0.5, y: 0.5, w: 29, h: 19 });
    expect(safeMarginRect(30, 20, 2)).toEqual({ x: 2, y: 2, w: 26, h: 16 });
  });

  it('returns null when the margins would cross', () => {
    expect(safeMarginRect(1, 20)).toBeNull();
    expect(safeMarginRect(20, 1)).toBeNull();
    expect(safeMarginRect(1, 1, 0.5)).toBeNull();
  });
});
