import { describe, expect, it } from 'vitest';
import { fitText, wrapText } from './fitText';

/** Monospace-ish measurement: every character is 0.6 × size wide. */
const measure = (line: string, size: number): number => line.length * size * 0.6;

const options = { maxSize: 3, minSize: 0.8, measure };

describe('wrapText', () => {
  it('wraps at spaces', () => {
    expect(wrapText('one two three', 6, (line) => line.length)).toEqual([
      'one',
      'two',
      'three',
    ]);
  });

  it('breaks words wider than the line by character', () => {
    expect(wrapText('abcdefgh', 3, (line) => line.length)).toEqual(['abc', 'def', 'gh']);
  });

  it('keeps explicit newlines', () => {
    expect(wrapText('a\nb', 10, (line) => line.length)).toEqual(['a', 'b']);
  });

  it('drops nothing when a paragraph fits', () => {
    expect(wrapText('short', 40, (line) => line.length)).toEqual(['short']);
  });
});

describe('fitText', () => {
  it('keeps the max size for short text', () => {
    const fit = fitText('Hi', 30, 10, options);
    expect(fit.size).toBe(3);
    expect(fit.lines).toEqual(['Hi']);
  });

  it('shrinks long text and wraps it into lines that fit the box', () => {
    const text = 'The quick brown fox jumps over the lazy dog';
    const fit = fitText(text, 12, 6, options);
    expect(fit.size).toBeLessThan(3);
    expect(fit.lines.length).toBeGreaterThan(1);
    for (const line of fit.lines) {
      expect(measure(line, fit.size)).toBeLessThanOrEqual(12 + 1e-9);
    }
    expect(fit.lines.length * fit.size * 1.15).toBeLessThanOrEqual(6 + 1e-9);
    // Joined lines keep every word of the input, in order.
    expect(fit.lines.join(' ')).toBe(text);
  });

  it('never goes below the minimum size', () => {
    const fit = fitText('long text that cannot fit', 0.5, 0.5, options);
    expect(fit.size).toBe(0.8);
  });

  it('keeps the max size when the box has no area', () => {
    expect(fitText('anything', 0, 5, options).size).toBe(3);
    expect(fitText('anything', 5, 0, options).size).toBe(3);
  });

  it('is monotonic: a bigger box never picks a smaller size', () => {
    const text = 'Serial number 0001';
    const sizes = [4, 8, 12, 20, 40].map((w) => fitText(text, w, w, options).size);
    for (let i = 1; i < sizes.length; i += 1) {
      expect(sizes[i]).toBeGreaterThanOrEqual(sizes[i - 1]);
    }
  });

  it('respects explicit newlines', () => {
    const fit = fitText('a\nb', 30, 10, options);
    expect(fit.lines).toEqual(['a', 'b']);
  });
});
