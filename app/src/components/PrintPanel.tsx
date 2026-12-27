import { useEffect, useState } from 'react';
import type { LabelDocument } from '../types';
import type { PrinterController } from '../hooks/usePrinter';
import type { PrintQueueController } from '../hooks/usePrintQueue';
import { serializeDocument } from '../document';
import { useT } from '../i18n';
import { remainingOnRoll } from '../lib/roll';
import type { RollSnapshot } from '../lib/roll';
import { readKeyFunction, readPrintingHistory, renderLabelPreview } from '../lib/tauri';
import type { KeyFunctionInfo, PrintingHistoryRecord } from '../lib/tauri';
import { profileForModel } from '../printerProfile';
import { printMetrics } from '../lib/printMetrics';
import { normalizeRotation } from '../rotation';
import type { Rotation } from '../rotation';
import type { PaperForm } from '../paper';
import { ConsoleUnlockPanel } from './ConsoleUnlockPanel';
import { PrinterPanel } from './PrinterPanel';
import { PrintQueuePanel } from './PrintQueuePanel';
import { PrintSettings } from './PrintSettings';
import { TemplatePreview } from './TemplatePreview';

interface Props {
  doc: LabelDocument;
  /** Selected printer model id; drives the preview raster size. */
  modelId: string;
  paperType: PaperForm;
  printer: PrinterController;
  queue: PrintQueueController;
  /** Enqueue the current label for printing (disabled without a printer). */
  onPrint: () => void;
  canPrint: boolean;
  /** Set the clockwise print turn (0/90/180/270) directly. */
  onPrintRotationChange: (rotation: Rotation) => void;
  onTestBackend: () => void;
  backendBusy: boolean;
  /** Open the mail-merge / batch tab. */
  onOpenBatch: () => void;
  /** Last RFID roll read, for the batch entry point. */
  roll: RollSnapshot | null;
  /** True when 16-level grayscale print is selected for label jobs. */
  grayPrint: boolean;
  /** True when the connected printer advertised 16-level grayscale support. */
  grayAvailable: boolean;
  onGrayPrintChange: (value: boolean) => void;
  /** D11 Pro USB-CDC console port (e.g. `COM5`) for the `#20001` RFID unlock. */
  consolePort: string;
  /** True when the `#20001` line is sent before every print job. */
  unlockBeforePrint: boolean;
  onConsolePortChange: (value: string) => void;
  onUnlockBeforePrintChange: (value: boolean) => void;
}

/**
 * Print tab: printer connection, print-quality settings, a real preview of the
 * current label at the model's resolution and the batch entry point. Design
 * geometry and paper stay in the Label tab; hardware maintenance lives in the
 * device settings dialog opened from the printer panel.
 */
export function PrintPanel({
  doc,
  modelId,
  paperType,
  printer,
  queue,
  onPrint,
  canPrint,
  onPrintRotationChange,
  onTestBackend,
  backendBusy,
  onOpenBatch,
  roll,
  grayPrint,
  grayAvailable,
  onGrayPrintChange,
  consolePort,
  unlockBeforePrint,
  onConsolePortChange,
  onUnlockBeforePrintChange,
}: Props) {
  const t = useT();
  const profile = profileForModel(modelId);
  const metrics = printMetrics(doc, profile.spec);
  const remaining = roll ? remainingOnRoll(roll) : null;
  const desktop = printer.desktop;
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);

  // Printer-side printing history (0x52), read on demand.
  const [history, setHistory] = useState<PrintingHistoryRecord[] | null>(null);
  const [historyBusy, setHistoryBusy] = useState(false);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const loadHistory = () => {
    setHistoryBusy(true);
    setHistoryError(null);
    readPrintingHistory()
      .then((records) => setHistory(records))
      .catch((err) => {
        setHistoryError(err instanceof Error ? err.message : String(err));
        setHistory(null);
      })
      .finally(() => setHistoryBusy(false));
  };

  // Key-function readout (0x09 -> 0x0A; the 4.28 firmware has no setter).
  const [keyInfo, setKeyInfo] = useState<KeyFunctionInfo | null>(null);
  const [keyBusy, setKeyBusy] = useState(false);
  const [keyError, setKeyError] = useState<string | null>(null);
  const loadKeyFunction = () => {
    setKeyBusy(true);
    setKeyError(null);
    readKeyFunction()
      .then((info) => setKeyInfo(info))
      .catch((err) => {
        setKeyError(err instanceof Error ? err.message : String(err));
        setKeyInfo(null);
      })
      .finally(() => setKeyBusy(false));
  };

  // Real raster preview in the desktop app (browser preview keeps the cheap
  // schematic thumbnail). Debounced so dragging elements stays smooth.
  useEffect(() => {
    if (!desktop) {
      setPreviewUrl(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      renderLabelPreview(JSON.stringify(serializeDocument(doc)))
        .then((url) => {
          if (!cancelled) setPreviewUrl(url);
        })
        .catch(() => {
          if (!cancelled) setPreviewUrl(null);
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [desktop, doc]);

  return (
    <div>
      <section className="section">
        <h3>{t('printer.title')}</h3>
        {desktop ? (
          <>
            <PrinterPanel printer={printer} />
            {!printer.connected && <p className="hint">{t('printer.disabledHint')}</p>}
            {printer.connected && grayAvailable && (
              <label className="check-row print-gray-toggle">
                <input
                  type="checkbox"
                  checked={grayPrint}
                  onChange={(event) => onGrayPrintChange(event.target.checked)}
                />
                {t('print.grayToggle')}
              </label>
            )}
            {printer.connected && grayAvailable && (
              <p className="hint print-gray-hint">{t('print.grayHint')}</p>
            )}
            <div className="btn-row">
              <button type="button" className="btn primary" disabled={!canPrint} onClick={onPrint}>
                {t('print.printLabel')}
              </button>
              <button
                type="button"
                className="btn ghost"
                disabled={backendBusy}
                onClick={onTestBackend}
              >
                {backendBusy ? t('printer.checking') : t('printer.checkBackend')}
              </button>
            </div>
            {printer.connected && (
              <div className="print-unlock">
                <ConsoleUnlockPanel
                  printer={printer}
                  consolePort={consolePort}
                  unlockBeforePrint={unlockBeforePrint}
                  onConsolePortChange={onConsolePortChange}
                  onUnlockBeforePrintChange={onUnlockBeforePrintChange}
                />
              </div>
            )}
          </>
        ) : (
          <div className="desktop-card">
            <p className="desktop-card-title">{t('print.desktopTitle')}</p>
            <p className="hint">{t('print.desktopBody')}</p>
          </div>
        )}
      </section>

      <PrintQueuePanel queue={queue} />

      {desktop && printer.connected && (
        <section className="section print-history">
          <h3>{t('print.historyTitle')}</h3>
          <p className="hint">{t('print.historyHint')}</p>
          <button type="button" className="btn" disabled={historyBusy} onClick={loadHistory}>
            {historyBusy ? t('print.historyLoading') : t('print.historyRead')}
          </button>
          {historyError && (
            <p className="error-text">
              {t('print.historyFailed', { error: historyError })}
            </p>
          )}
          {!historyError && history && history.length === 0 && (
            <p className="hint">{t('print.historyEmpty')}</p>
          )}
          {!historyError && history && history.length > 0 && (
            <ul className="print-history-list">
              {history.map((record) => (
                <li key={record.uuid}>
                  <span className="print-history-uuid">{record.uuid}</span>
                  <span>
                    {t('print.historyUsed', {
                      used: record.used,
                      capacity: record.capacity,
                    })}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {desktop && printer.connected && (
        <section className="section print-key-function">
          <h3>{t('print.keyFunctionTitle')}</h3>
          <p className="hint">{t('print.keyFunctionHint')}</p>
          <button type="button" className="btn" disabled={keyBusy} onClick={loadKeyFunction}>
            {keyBusy ? t('print.historyLoading') : t('print.keyFunctionRead')}
          </button>
          {keyError && (
            <p className="error-text">{t('print.keyFunctionFailed', { error: keyError })}</p>
          )}
          {!keyError && keyInfo && (
            <p className="hint print-key-function-value">
              {t('print.keyFunctionValue', {
                raw: keyInfo.raw,
                key: keyInfo.key,
                fn: keyInfo.function,
              })}
            </p>
          )}
        </section>
      )}

      {desktop && (
        <section className="section">
          <h3>{t('printSettings.title')}</h3>
          <PrintSettings key={modelId} spec={profile.spec} paperType={paperType} printer={printer} />
        </section>
      )}

      <section className="section print-preview">
        <h3>{t('print.previewTitle')}</h3>
        <div className={previewUrl ? 'print-preview-frame real' : 'print-preview-frame'}>
          {previewUrl ? (
            <img
              className="print-preview-image"
              src={previewUrl}
              alt={t('print.previewAlt')}
            />
          ) : (
            <TemplatePreview doc={doc} />
          )}
        </div>
        <dl className="printer-meta">
          <div>
            <dt>{t('print.previewSize')}</dt>
            <dd>
              {doc.width_mm} × {doc.height_mm} mm
            </dd>
          </div>
          <div>
            <dt>{t('print.previewRotation')}</dt>
            <dd>{t('print.rotationAuto', { degrees: normalizeRotation(doc.print_rotation) })}</dd>
          </div>
        </dl>
        <p className="hint raster-summary">
          {t('print.rasterSummary', {
            width: metrics.widthDots,
            height: metrics.heightDots,
            rows: metrics.rows,
            dpi: profile.spec.dpi,
          })}
        </p>
        {!metrics.fitsHead && (
          <div className="model-warning warn">
            {t('print.previewTooWide', {
              width: metrics.widthDots,
              head: metrics.headDots,
            })}
          </div>
        )}
        <p className="hint">{t('print.previewHint')}</p>
        <details className="advanced-print">
          <summary>{t('print.advancedRotation')}</summary>
          <span
            className="rotation-chips"
            role="group"
            aria-label={t('print.previewRotation')}
          >
            {([0, 90, 180, 270] as Rotation[]).map((deg) => (
              <button
                key={deg}
                type="button"
                className="small-btn"
                aria-pressed={normalizeRotation(doc.print_rotation) === deg}
                onClick={() => onPrintRotationChange(deg)}
              >
                {`${deg}°`}
              </button>
            ))}
          </span>
          <p className="hint">{t('print.rotationHint')}</p>
        </details>
      </section>

      <section className="section">
        <h3>{t('print.batchTitle')}</h3>
        <p className="hint">{t('print.batchHint')}</p>
        {remaining !== null && (
          <p className="hint">{t('print.batchRemaining', { count: remaining })}</p>
        )}
        <button type="button" className="btn" onClick={onOpenBatch}>
          {t('print.openBatch')}
        </button>
      </section>
    </div>
  );
}
