import { describe, expect, it } from 'vitest';
import {
  formatDateText,
  parseDateParts,
  parseGraphPoints,
  resizeCells,
  serialText,
  tableDimensions,
} from './elementText';

describe('generated element text', () => {
  it('parses and formats dates with the token set', () => {
    expect(parseDateParts('2026-12-14')).toEqual({
      year: 2026,
      month: 12,
      day: 14,
      hours: 0,
      minutes: 0,
      seconds: 0,
    });
    expect(parseDateParts('2026-01-02 03:04:05')?.seconds).toBe(5);
    expect(parseDateParts('14/12/2026')).toBeNull();
    expect(parseDateParts('2026-13-01')).toBeNull();

    const parts = '2026-03-07 09:05:02';
    expect(formatDateText('yyyy-MM-dd', parts)).toBe('2026-03-07');
    expect(formatDateText('dd.MM.yy', parts)).toBe('07.03.26');
    expect(formatDateText('HH:mm:ss', parts)).toBe('09:05:02');
    expect(formatDateText('yyyy/MM/dd 週', parts)).toBe('2026/03/07 週');
  });

  it('falls back to the current date for a missing source', () => {
    const now = new Date(2020, 4, 6, 7, 8, 9);
    expect(formatDateText('yyyy-MM-dd HH:mm', undefined, now)).toBe('2020-05-06 07:08');
  });

  it('builds padded serial numbers with prefix and suffix', () => {
    const serial = { start: 10, step: 2, pad: 4, prefix: 'SN-', suffix: 'A' };
    expect(serialText(serial)).toBe('SN-0010A');
    expect(serialText(serial, 3)).toBe('SN-0016A');
    expect(serialText({ ...serial, pad: 0, start: 7 })).toBe('SN-7A');
    expect(serialText({ ...serial, start: -7, step: 0, pad: 3 })).toBe('SN--007A');
  });

  it('parses graph points and reports the first bad token', () => {
    expect(parseGraphPoints('1, 2,, 3')).toEqual({ values: [1, 2, 3], error: null });
    expect(parseGraphPoints('1, x')).toEqual({
      values: [1],
      error: '"x" is not a number',
    });
    expect(parseGraphPoints('')).toEqual({ values: [], error: null });
  });

  it('measures and resizes ragged tables', () => {
    const cells = [
      ['a', 'b'],
      ['c'],
    ];
    expect(tableDimensions(cells)).toEqual({ rows: 2, cols: 2 });
    expect(resizeCells(cells, 3, 3)).toEqual([
      ['a', 'b', ''],
      ['c', '', ''],
      ['', '', ''],
    ]);
    expect(resizeCells(cells, 1, 1)).toEqual([['a']]);
    expect(resizeCells(cells, 0, 0)).toEqual([]);
  });
});
