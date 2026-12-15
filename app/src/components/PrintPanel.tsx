import type { LabelDocument } from '../types';
import type { PrinterController } from '../hooks/usePrinter';
import type { PrintQueueController } from '../hooks/usePrintQueue';
import { useT } from '../i18n';
import { remainingOnRoll } from '../lib/roll';
import type { RollSnapshot } from '../lib/roll';
import { effectiveMaxWidthMm, profileForModel } from '../printerProfile';
import { printMetrics } from '../lib/printMetrics';
import { normalizeRotation } from '../rotation';
import type { Rotation } from '../rotation';
import type { PaperForm } from '../paper';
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
}

/**
 * Print tab: printer connection, print-quality settings, a preview of the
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
}: Props) {
  const t = useT();
  const profile = profileForModel(modelId);
  const metrics = printMetrics(doc, profile.spec);
  const remaining = roll ? remainingOnRoll(roll) : null;

  return (
    <div>
      <section className="section">
        <h3>{t('printer.title')}</h3>
        <PrinterPanel printer={printer} />
        {!printer.connected && <p className="hint">{t('printer.disabledHint')}</p>}
        <div className="btn-row">
          <button type="button" className="btn primary" disabled={!canPrint} onClick={onPrint}>
            {t('print.printLabel')}
          </button>
          <button type="button" className="btn ghost" disabled={backendBusy} onClick={onTestBackend}>
            {backendBusy ? t('printer.checking') : t('printer.checkBackend')}
          </button>
        </div>
      </section>

      <PrintQueuePanel queue={queue} />

      <section className="section">
        <h3>{t('printSettings.title')}</h3>
        <PrintSettings key={modelId} spec={profile.spec} paperType={paperType} printer={printer} />
      </section>

      <section className="section print-preview">
        <h3>{t('print.previewTitle')}</h3>
        <TemplatePreview doc={doc} />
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
          <div>
            <dt>{t('print.previewDots')}</dt>
            <dd>
              {metrics.widthDots} × {metrics.heightDots} dots
            </dd>
          </div>
          <div>
            <dt>{t('print.previewRows')}</dt>
            <dd>{t('print.previewRowsValue', { count: metrics.rows })}</dd>
          </div>
          <div>
            <dt>{t('print.previewHead')}</dt>
            <dd>
              {metrics.headDots} dots · {effectiveMaxWidthMm(profile.spec)} mm
            </dd>
          </div>
          <div>
            <dt>{t('print.previewResolution')}</dt>
            <dd>{profile.spec.dpi} dpi</dd>
          </div>
        </dl>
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
