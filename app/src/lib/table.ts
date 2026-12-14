/**
 * Dependency-free table helpers for mail merge.
 *
 * Delimited text (CSV/TSV) is parsed here; XLSX is read by the Rust
 * `read_table` command. Everything in this module is pure so it can be tested
 * without a DOM.
 */

/** Imported table: header names plus rows normalised to the header width. */
export interface TableData {
  headers: string[];
  rows: string[][];
  /** True when rows beyond the cap were dropped. */
  truncated: boolean;
}

/** Hard cap on imported rows; keeps a stray giant file from freezing the app. */
export const MAX_TABLE_ROWS = 2000;

/** Sniff the delimiter from the first line: tab, comma or semicolon. */
export function detectDelimiter(text: string): string {
  const firstLine = text.replace(/^\uFEFF/, '').split(/\r?\n/, 1)[0] ?? '';
  const candidates = ['\t', ',', ';'];
  let best = ',';
  let bestCount = 0;
  for (const delimiter of candidates) {
    let count = 0;
    let quoted = false;
    for (const ch of firstLine) {
      if (ch === '"') quoted = !quoted;
      else if (!quoted && ch === delimiter) count += 1;
    }
    if (count > bestCount) {
      best = delimiter;
      bestCount = count;
    }
  }
  return best;
}

/**
 * Parse CSV/TSV text (RFC 4180 quoting: `"a,b"`, `""` escapes a quote) into
 * rows of cells. Handles CRLF/LF, a UTF-8 BOM and a trailing newline.
 */
export function parseDelimited(text: string, delimiter?: string): string[][] {
  const src = text.replace(/^\uFEFF/, '');
  const delim = delimiter ?? detectDelimiter(src);
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;

  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    if (quoted) {
      if (ch === '"') {
        if (src[i + 1] === '"') {
          field += '"';
          i += 1;
        } else {
          quoted = false;
        }
      } else {
        field += ch;
      }
      continue;
    }
    if (ch === '"' && field === '') {
      quoted = true;
    } else if (ch === delim) {
      row.push(field);
      field = '';
    } else if (ch === '\n') {
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else if (ch !== '\r') {
      field += ch;
    }
  }
  if (field !== '' || row.length > 0) {
    row.push(field);
    rows.push(row);
  }

  // Blank lines (and the trailing newline) are noise, not data rows.
  return rows.filter((cells) => cells.some((cell) => cell.trim() !== ''));
}

/** Trim header names, fill empty ones and make duplicates unique. */
function normalizeHeaders(headers: string[]): string[] {
  const seen = new Set<string>();
  return headers.map((raw, index) => {
    const base = raw.trim() || `column${index + 1}`;
    let name = base;
    let n = 2;
    while (seen.has(name)) {
      name = `${base} ${n}`;
      n += 1;
    }
    seen.add(name);
    return name;
  });
}

/** Normalise a table from any source: headers fixed up, rows padded/truncated. */
export function normalizeTable(
  headers: string[],
  rows: string[][],
  maxRows = MAX_TABLE_ROWS,
): TableData {
  const unique = normalizeHeaders(headers);
  const body = rows.map((row) => unique.map((_, index) => String(row[index] ?? '')));
  const truncated = body.length > maxRows;
  return {
    headers: unique,
    rows: truncated ? body.slice(0, maxRows) : body,
    truncated,
  };
}

/** First row is the header line, the rest is data. */
export function tableFromRows(rows: string[][], maxRows = MAX_TABLE_ROWS): TableData {
  if (rows.length === 0) return { headers: [], rows: [], truncated: false };
  return normalizeTable(rows[0], rows.slice(1), maxRows);
}

/**
 * Default column mapping: a value key maps to the column with the same name
 * (exact match first, then case-insensitive). Unmapped keys are -1.
 */
export function defaultColumnMapping(
  headers: string[],
  keys: string[],
): Record<string, number> {
  const mapping: Record<string, number> = {};
  for (const key of keys) {
    const exact = headers.indexOf(key);
    mapping[key] =
      exact >= 0 ? exact : headers.findIndex((h) => h.toLowerCase() === key.toLowerCase());
  }
  return mapping;
}

/** Overlay one table row on the document values through the column mapping. */
export function mergeRow(
  values: Record<string, string>,
  mapping: Record<string, number>,
  row: string[],
): Record<string, string> {
  const next = { ...values };
  for (const [key, column] of Object.entries(mapping)) {
    if (column >= 0) next[key] = row[column] ?? '';
  }
  return next;
}

/** File-name-safe fragment for exported PNGs. */
export function safeFileNamePart(value: string): string {
  const cleaned = value
    .replace(/[\\/:*?"<>|\s]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60);
  return cleaned || 'label';
}
