import { useRef, useState } from 'react';
import { useT } from '../i18n';
import { readTextFile } from '../lib/files';
import { isTauri, readTable } from '../lib/tauri';
import {
  MAX_TABLE_ROWS,
  defaultColumnMapping,
  mergeRow,
  normalizeTable,
  parseDelimited,
  safeFileNamePart,
  tableFromRows,
} from '../lib/table';
import type { TableData } from '../lib/table';
import { estimateBatch } from '../lib/batchEstimate';
import { remainingOnRoll } from '../lib/roll';
import type { RollSnapshot } from '../lib/roll';

interface Props {
  /** Current document values (also updated by the row preview). */
  values: Record<string, string>;
  /** Last RFID roll read, for the batch estimate. */
  roll: RollSnapshot | null;
  /** Apply a full values map to the document. */
  onApplyValues: (values: Record<string, string>) => void;
  /** Export one PNG per merged row; `names` are the file names. */
  onExportRows: (rows: Array<Record<string, string>>, names: string[]) => Promise<void>;
  /** Print one document per merged row through the backend. */
  onPrintRows: (rows: Array<Record<string, string>>, copies: number) => Promise<void>;
}

const TABLE_ACCEPT = '.csv,.tsv,text/csv,text/tab-separated-values';

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/**
 * Mail merge: import a table, map its columns to the document value keys,
 * preview one label per row on the canvas, then export PNGs or print them.
 */
export function DataPanel({ values, roll, onApplyValues, onExportRows, onPrintRows }: Props) {
  const t = useT();
  const desktop = isTauri();
  const [table, setTable] = useState<TableData | null>(null);
  const [fileName, setFileName] = useState('');
  const [mapping, setMapping] = useState<Record<string, number>>({});
  const [rowIndex, setRowIndex] = useState(0);
  const [copies, setCopies] = useState(1);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<'export' | 'print' | null>(null);
  // Document values captured when the first table was imported; restored on close.
  const originalValuesRef = useRef<Record<string, string> | null>(null);

  const keys = Object.keys(values);
  const rowCount = table?.rows.length ?? 0;

  const previewRow = (data: TableData, map: Record<string, number>, index: number) => {
    const row = data.rows[index];
    if (!row) return;
    const base = originalValuesRef.current ?? values;
    onApplyValues(mergeRow(base, map, row));
    setRowIndex(index);
  };

  const importData = async () => {
    setError(null);
    try {
      let data: TableData;
      let name: string;
      if (desktop) {
        const { open } = await import('@tauri-apps/plugin-dialog');
        const picked = await open({
          multiple: false,
          directory: false,
          filters: [{ name: 'Table', extensions: ['csv', 'tsv', 'xlsx'] }],
        });
        if (!picked || Array.isArray(picked)) return;
        const raw = await readTable(picked);
        data = normalizeTable(raw.headers, raw.rows);
        name = baseName(picked);
      } else {
        const file = await readTextFile(TABLE_ACCEPT);
        if (!file) return;
        if (/\.xlsx$/i.test(file.name)) {
          setError(t('data.xlsxDesktopOnly'));
          return;
        }
        const rows = parseDelimited(file.text, /\.tsv$/i.test(file.name) ? '\t' : undefined);
        data = tableFromRows(rows);
        name = file.name;
      }

      if (data.headers.length === 0) {
        setError(t('data.emptyTable', { name }));
        return;
      }

      if (!originalValuesRef.current) originalValuesRef.current = { ...values };
      const nextMapping = defaultColumnMapping(data.headers, keys);
      setTable(data);
      setFileName(name);
      setMapping(nextMapping);
      setRowIndex(0);
      if (data.rows.length > 0) previewRow(data, nextMapping, 0);
    } catch (err) {
      setError(
        t('data.parseFailed', {
          error: err instanceof Error ? err.message : String(err),
        }),
      );
    }
  };

  const close = () => {
    if (originalValuesRef.current) onApplyValues(originalValuesRef.current);
    originalValuesRef.current = null;
    setTable(null);
    setMapping({});
    setRowIndex(0);
    setError(null);
    setFileName('');
  };

  const changeMapping = (key: string, column: number) => {
    const next = { ...mapping, [key]: column };
    setMapping(next);
    if (table) previewRow(table, next, rowIndex);
  };

  const mergedRows = (): Array<Record<string, string>> => {
    if (!table) return [];
    const base = originalValuesRef.current ?? values;
    return table.rows.map((row) => mergeRow(base, mapping, row));
  };

  const exportNames = (): string[] => {
    if (!table) return [];
    const firstMapped = Object.keys(mapping).find((key) => mapping[key] >= 0);
    const column = firstMapped ? mapping[firstMapped] : -1;
    return table.rows.map((row, index) => {
      const label = column >= 0 ? safeFileNamePart(row[column] ?? '') : firstMapped ?? 'label';
      return `${index + 1}_${label}.png`;
    });
  };

  const exportAll = async () => {
    if (!table) return;
    setBusy('export');
    try {
      await onExportRows(mergedRows(), exportNames());
    } finally {
      setBusy(null);
    }
  };

  const printAll = async () => {
    if (!table) return;
    setBusy('print');
    try {
      await onPrintRows(mergedRows(), Math.max(1, Math.min(99, Math.round(copies) || 1)));
    } finally {
      setBusy(null);
    }
  };

  const canNavigate = rowCount > 1 && busy === null;
  // Remaining labels come from the last RFID read; the estimate from the table.
  const remaining = roll ? remainingOnRoll(roll) : null;
  const estimate = estimateBatch(rowCount, copies, remaining);

  return (
    <div className="data-panel">
      <div className="layers-head">
        <h3>{t('data.title')}</h3>
        {table && (
          <span className="muted">
            {t('data.source', { name: fileName, count: rowCount })}
          </span>
        )}
      </div>
      <p className="hint">{t('data.hint')}</p>

      <div className="btn-row">
        <button type="button" className="btn" onClick={() => void importData()} disabled={busy !== null}>
          {t('data.import')}
        </button>
        {table && (
          <button type="button" className="btn ghost" onClick={close} disabled={busy !== null}>
            {t('data.close')}
          </button>
        )}
      </div>

      {error && <p className="error-text">{error}</p>}

      {!table ? (
        <p className="hint">{t('data.noData')}</p>
      ) : (
        <>
          {table.truncated && (
            <p className="hint">{t('data.rowsCapped', { max: MAX_TABLE_ROWS })}</p>
          )}

          <section className="section">
            <h3>{t('data.mapping')}</h3>
            {keys.length === 0 && <p className="hint">{t('data.noValues')}</p>}
            {keys.map((key) => (
              <label className="field data-map-row" key={key}>
                <span className="label">{key}</span>
                <select
                  value={mapping[key] ?? -1}
                  onChange={(event) => changeMapping(key, Number(event.target.value))}
                  aria-label={t('data.mapAria', { key })}
                >
                  <option value={-1}>{t('data.ignore')}</option>
                  {table.headers.map((header, index) => (
                    <option key={`${header}-${index}`} value={index}>
                      {header}
                    </option>
                  ))}
                </select>
              </label>
            ))}
          </section>

          <section className="section">
            <h3>{t('data.preview')}</h3>
            <div className="data-nav">
              <button
                type="button"
                className="small-btn"
                title={t('data.first')}
                aria-label={t('data.first')}
                disabled={!canNavigate || rowIndex === 0}
                onClick={() => table && previewRow(table, mapping, 0)}
              >
                ⏮
              </button>
              <button
                type="button"
                className="small-btn"
                title={t('data.prev')}
                aria-label={t('data.prev')}
                disabled={!canNavigate || rowIndex === 0}
                onClick={() => table && previewRow(table, mapping, rowIndex - 1)}
              >
                ◀
              </button>
              <span className="data-row-readout">
                {rowCount > 0
                  ? t('data.row', { index: rowIndex + 1, count: rowCount })
                  : t('data.noRows')}
              </span>
              <button
                type="button"
                className="small-btn"
                title={t('data.next')}
                aria-label={t('data.next')}
                disabled={!canNavigate || rowIndex >= rowCount - 1}
                onClick={() => table && previewRow(table, mapping, rowIndex + 1)}
              >
                ▶
              </button>
              <button
                type="button"
                className="small-btn"
                title={t('data.last')}
                aria-label={t('data.last')}
                disabled={!canNavigate || rowIndex >= rowCount - 1}
                onClick={() => table && previewRow(table, mapping, rowCount - 1)}
              >
                ⏭
              </button>
            </div>

            <div className="btn-row data-actions">
              <button
                type="button"
                className="btn"
                disabled={rowCount === 0 || busy !== null}
                onClick={() => void exportAll()}
              >
                {busy === 'export' ? t('data.exporting') : t('data.exportAll')}
              </button>
              {desktop && (
                <>
                  <label className="data-copies">
                    <span>{t('data.copies')}</span>
                    <input
                      type="number"
                      min={1}
                      max={99}
                      value={copies}
                      onChange={(event) => setCopies(Number(event.target.value))}
                    />
                  </label>
                  <button
                    type="button"
                    className="btn"
                    disabled={rowCount === 0 || busy !== null}
                    onClick={() => void printAll()}
                  >
                    {busy === 'print' ? t('data.printing') : t('data.printAll')}
                  </button>
                </>
              )}
            </div>
            {!desktop && <p className="hint">{t('data.desktopPrintOnly')}</p>}

            {roll?.catalog && (
              <section className="section">
                <h3>{t('estimate.title')}</h3>
                <dl className="printer-meta">
                  <div>
                    <dt>{t('estimate.roll')}</dt>
                    <dd>{roll.key}</dd>
                  </div>
                  <div>
                    <dt>{t('estimate.remaining')}</dt>
                    <dd>{remaining ?? t('estimate.unknown')}</dd>
                  </div>
                  <div>
                    <dt>{t('estimate.exportBatch')}</dt>
                    <dd>{t('estimate.labels', { count: rowCount })}</dd>
                  </div>
                  <div>
                    <dt>{t('estimate.printBatch')}</dt>
                    <dd>{t('estimate.labels', { count: estimate.labels })}</dd>
                  </div>
                </dl>
                {estimate.exceeds && (
                  <div className="model-warning warn" role="alert">
                    {t('estimate.exceeds', {
                      labels: estimate.labels,
                      remaining: remaining ?? 0,
                    })}
                  </div>
                )}
                <p className="hint">{t('estimate.hint')}</p>
              </section>
            )}
          </section>
        </>
      )}
    </div>
  );
}
