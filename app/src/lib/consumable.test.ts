import { describe, expect, it } from 'vitest';
import { consumableKey, remainingLabels, rollLimitState } from './consumable';

describe('consumableKey', () => {
  it('prefers the barcode and falls back to the UUID', () => {
    expect(consumableKey({ barcode: 'AB123', uuid: '0102' })).toBe('AB123');
    expect(consumableKey({ barcode: '', uuid: '0102' })).toBe('0102');
    expect(consumableKey({ barcode: '  ', uuid: ' 0102 ' })).toBe('0102');
  });

  it('is empty when the tag carries neither', () => {
    expect(consumableKey({ barcode: null, uuid: null })).toBe('');
  });
});

describe('remainingLabels', () => {
  it('subtracts used from capacity', () => {
    expect(remainingLabels({ capacity: 230, used: 12 })).toBe(218);
  });

  it('never goes negative', () => {
    expect(remainingLabels({ capacity: 10, used: 12 })).toBe(0);
  });

  it('is unknown without both counters', () => {
    expect(remainingLabels({ capacity: 230, used: null })).toBeNull();
    expect(remainingLabels({ capacity: null, used: null })).toBeNull();
  });
});

describe('rollLimitState', () => {
  const tag = (capacity: number | null, used: number | null, present = true) => ({
    tag_present: present,
    capacity,
    used,
  });

  it('reports ok below the limit', () => {
    expect(rollLimitState(tag(186, 64))).toBe('ok');
  });

  it('reports at-limit on the last label (next print is blocked)', () => {
    expect(rollLimitState(tag(186, 186))).toBe('at-limit');
    expect(rollLimitState(tag(186, 185))).toBe('ok');
  });

  it('reports over-limit when used exceeds the limit', () => {
    expect(rollLimitState(tag(186, 187))).toBe('over-limit');
  });

  it('is unknown without a tag or with incomplete counters', () => {
    expect(rollLimitState(tag(186, 64, false))).toBe('unknown');
    expect(rollLimitState(tag(null, 64))).toBe('unknown');
    expect(rollLimitState(tag(186, null))).toBe('unknown');
  });
});
