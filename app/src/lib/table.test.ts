import { describe, expect, it } from 'vitest';
import {
  MAX_TABLE_ROWS,
  defaultColumnMapping,
  detectDelimiter,
  mergeRow,
  normalizeTable,
  parseDelimited,
  safeFileNamePart,
  tableFromRows,
} from './table';

describe('parseDelimited', () => {
  it('parses plain CSV with CRLF and a trailing newline', () => {
    expect(parseDelimited('a,b\r\n1,2\r\n')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
  });

  it('handles quoted fields, embedded delimiters, newlines and escaped quotes', () => {
    const text = 'name,note\n"Smith, J.","said ""hi""\nnext line"\n';
    expect(parseDelimited(text)).toEqual([
      ['name', 'note'],
      ['Smith, J.', 'said "hi"\nnext line'],
    ]);
  });

  it('strips a BOM and skips blank lines', () => {
    expect(parseDelimited('\uFEFFa,b\n\n1,2\n\n')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
  });

  it('detects tab and semicolon delimiters', () => {
    expect(detectDelimiter('a\tb\tc')).toBe('\t');
    expect(detectDelimiter('a;b;c')).toBe(';');
    expect(parseDelimited('a\tb\n1\t2')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
    expect(parseDelimited('a;b\n1;2')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
  });

  it('keeps an explicit delimiter even when the text has none of it', () => {
    expect(parseDelimited('single', '\t')).toEqual([['single']]);
  });
});

describe('tableFromRows / normalizeTable', () => {
  it('uses the first row as headers and pads short rows', () => {
    const table = tableFromRows([
      ['name', 'code', ''],
      ['A', '1'],
    ]);
    expect(table.headers).toEqual(['name', 'code', 'column3']);
    expect(table.rows).toEqual([['A', '1', '']]);
    expect(table.truncated).toBe(false);
  });

  it('makes duplicate headers unique', () => {
    expect(normalizeTable(['x', 'x', 'x 2'], []).headers).toEqual(['x', 'x 2', 'x 2 2']);
  });

  it('caps rows and flags truncation', () => {
    const rows = Array.from({ length: MAX_TABLE_ROWS + 5 }, (_, i) => [String(i)]);
    const table = normalizeTable(['n'], rows);
    expect(table.rows).toHaveLength(MAX_TABLE_ROWS);
    expect(table.truncated).toBe(true);
  });
});

describe('mapping helpers', () => {
  it('maps keys to same-name columns, case-insensitively when needed', () => {
    expect(defaultColumnMapping(['title', 'VALUE', 'extra'], ['title', 'value', 'missing'])).toEqual({
      title: 0,
      value: 1,
      missing: -1,
    });
  });

  it('overlays a row on the values without dropping unmapped keys', () => {
    const values = { title: 'Old', code: 'KEEP', serial: '' };
    expect(mergeRow(values, { title: 0, serial: 2, code: -1 }, ['New', 'x', '42'])).toEqual({
      title: 'New',
      code: 'KEEP',
      serial: '42',
    });
  });

  it('fills missing cells with an empty string', () => {
    expect(mergeRow({ a: 'x' }, { a: 3 }, ['only'])).toEqual({ a: '' });
  });
});

describe('safeFileNamePart', () => {
  it('replaces path and space characters', () => {
    expect(safeFileNamePart('NIIM 001/A:B')).toBe('NIIM-001-A-B');
    expect(safeFileNamePart('   ')).toBe('label');
    expect(safeFileNamePart('a'.repeat(100))).toHaveLength(60);
  });
});
