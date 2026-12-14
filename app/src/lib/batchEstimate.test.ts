import { describe, expect, it } from 'vitest';
import { estimateBatch } from './batchEstimate';
import { remainingOnRoll, sanitizeRoll } from './roll';

describe('batch estimate', () => {
  it('counts one label per row times copies', () => {
    expect(estimateBatch(10, 1, null)).toEqual({ labels: 10, remaining: null, exceeds: false });
    expect(estimateBatch(10, 3, 40)).toEqual({ labels: 30, remaining: 40, exceeds: false });
  });

  it('warns when the batch exceeds the remaining roll', () => {
    expect(estimateBatch(10, 1, 5).exceeds).toBe(true);
    expect(estimateBatch(10, 2, 20).exceeds).toBe(false);
    expect(estimateBatch(10, 2, 19).exceeds).toBe(true);
    expect(estimateBatch(1, 1, 0).exceeds).toBe(true);
  });

  it('never warns without a remaining count or with an empty batch', () => {
    expect(estimateBatch(100, 1, null).exceeds).toBe(false);
    expect(estimateBatch(0, 5, 0).exceeds).toBe(false);
    expect(estimateBatch(-3, 1, 0)).toEqual({ labels: 0, remaining: 0, exceeds: false });
  });

  it('clamps copies and rounds counters', () => {
    expect(estimateBatch(2, 0, null).labels).toBe(2);
    expect(estimateBatch(2, -5, null).labels).toBe(2);
    expect(estimateBatch(2, 500, null).labels).toBe(2 * 99);
    expect(estimateBatch(3.7, 1.5, 2.9)).toEqual({ labels: 3, remaining: 2, exceeds: true });
  });
});

describe('roll snapshot', () => {
  it('computes the remaining labels', () => {
    expect(remainingOnRoll({ capacity: 230, used: 30 })).toBe(200);
    expect(remainingOnRoll({ capacity: 10, used: 12 })).toBe(0);
    expect(remainingOnRoll({ capacity: null, used: 5 })).toBeNull();
    expect(remainingOnRoll({ capacity: 5, used: null })).toBeNull();
  });

  it('drops malformed snapshots and normalizes fields', () => {
    expect(sanitizeRoll(null)).toBeNull();
    expect(sanitizeRoll({ key: '  ' })).toBeNull();
    expect(sanitizeRoll({ key: 'ABC', capacity: '230', used: -4 })).toEqual({
      key: 'ABC',
      barcode: null,
      capacity: 230,
      used: 0,
      catalog: false,
      updated: '',
    });
    expect(sanitizeRoll({ key: 'ABC', catalog: true, updated: 'now' })?.catalog).toBe(true);
  });
});
