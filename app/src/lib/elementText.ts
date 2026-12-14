/**
 * Pure text builders shared by the canvas, the properties panel and tests for
 * the generated element types (date, serial, table, graph, material, bind).
 */
import type { SerialElement } from '../types';

export interface DateParts {
  year: number;
  month: number;
  day: number;
  hours: number;
  minutes: number;
  seconds: number;
}

const DATE_SOURCE =
  /^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2}))?)?$/;

/** Parse `YYYY-MM-DD` or `YYYY-MM-DD HH:MM[:SS]`; null when malformed. */
export function parseDateParts(source: string): DateParts | null {
  const match = DATE_SOURCE.exec(source.trim());
  if (!match) return null;
  const [, year, month, day, hours, minutes, seconds] = match;
  const parts: DateParts = {
    year: Number(year),
    month: Number(month),
    day: Number(day),
    hours: Number(hours ?? 0),
    minutes: Number(minutes ?? 0),
    seconds: Number(seconds ?? 0),
  };
  if (
    parts.month < 1 ||
    parts.month > 12 ||
    parts.day < 1 ||
    parts.day > 31 ||
    parts.hours > 23 ||
    parts.minutes > 59 ||
    parts.seconds > 59
  ) {
    return null;
  }
  return parts;
}

const pad2 = (n: number): string => String(n).padStart(2, '0');

/**
 * Render a format string with the yyyy / yy / MM / dd / HH / mm / ss tokens.
 * Unknown characters are copied verbatim. `source` falls back to `now`.
 */
export function formatDateText(format: string, source?: string, now: Date = new Date()): string {
  const parsed = source ? parseDateParts(source) : null;
  const parts: DateParts = parsed ?? {
    year: now.getFullYear(),
    month: now.getMonth() + 1,
    day: now.getDate(),
    hours: now.getHours(),
    minutes: now.getMinutes(),
    seconds: now.getSeconds(),
  };
  const tokens: Array<[string, string]> = [
    ['yyyy', String(parts.year)],
    ['yy', pad2(parts.year % 100)],
    ['MM', pad2(parts.month)],
    ['dd', pad2(parts.day)],
    ['HH', pad2(parts.hours)],
    ['mm', pad2(parts.minutes)],
    ['ss', pad2(parts.seconds)],
  ];
  let out = '';
  let rest = format;
  while (rest.length > 0) {
    const token = tokens.find(([name]) => rest.startsWith(name));
    if (token) {
      out += token[1];
      rest = rest.slice(token[0].length);
    } else {
      out += rest[0];
      rest = rest.slice(1);
    }
  }
  return out;
}

/** Plain number text: integers without a decimal part, others trimmed. */
export function numberText(value: number): string {
  if (!Number.isFinite(value)) return '';
  if (Number.isInteger(value)) return String(value);
  return String(Number(value.toFixed(6)));
}

/** Zero-pad a number to `pad` digits (the sign stays in front). */
export function padNumber(value: number, pad: number): string {
  const text = numberText(value);
  if (pad <= 0 || text.length >= pad) return text;
  return text.startsWith('-')
    ? `-${text.slice(1).padStart(pad, '0')}`
    : text.padStart(pad, '0');
}

/** Prefix + padded number + suffix for one label of the series. */
export function serialText(
  serial: Pick<SerialElement, 'start' | 'step' | 'pad' | 'prefix' | 'suffix'>,
  index = 0,
): string {
  const value = serial.start + serial.step * index;
  return `${serial.prefix}${padNumber(value, serial.pad)}${serial.suffix}`;
}

export interface GraphPoints {
  values: number[];
  error: string | null;
}

/** Parse the comma-separated graph data; the first bad token is an error. */
export function parseGraphPoints(points: string): GraphPoints {
  const values: number[] = [];
  for (const token of points.split(',')) {
    const text = token.trim();
    if (!text) continue;
    const value = Number(text);
    if (!Number.isFinite(value)) {
      return { values, error: `"${text}" is not a number` };
    }
    values.push(value);
  }
  return { values, error: null };
}

/** Row / column count of a table, tolerating ragged rows. */
export function tableDimensions(cells: string[][]): { rows: number; cols: number } {
  return {
    rows: cells.length,
    cols: cells.reduce((max, row) => Math.max(max, row.length), 0),
  };
}

/** Resize a cell matrix, keeping existing text and filling new cells with ''. */
export function resizeCells(cells: string[][], rows: number, cols: number): string[][] {
  const next: string[][] = [];
  for (let r = 0; r < Math.max(0, rows); r += 1) {
    const row: string[] = [];
    for (let c = 0; c < Math.max(0, cols); c += 1) {
      row.push(cells[r]?.[c] ?? '');
    }
    next.push(row);
  }
  return next;
}
