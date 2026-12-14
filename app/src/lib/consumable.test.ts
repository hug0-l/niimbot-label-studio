import { describe, expect, it } from 'vitest';
import { consumableKey, remainingLabels } from './consumable';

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
