import type { LabelDocument } from '../types';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { NumberInput } from './NumberInput';
import { PrinterPanel } from './PrinterPanel';
import { ConsumablePanel } from './ConsumablePanel';

interface Props {
  doc: LabelDocument;
  onChange: (patch: Partial<Pick<LabelDocument, 'width_mm' | 'height_mm' | 'dpi'>>) => void;
  onTestBackend: () => void;
  backendBusy: boolean;
  printer: PrinterController;
}

export function LabelSettings({ doc, onChange, onTestBackend, backendBusy, printer }: Props) {
  const t = useT();
  const valueCount = Object.keys(doc.values).length;

  return (
    <div>
      <section className="section">
        <h3>{t('label.title')}</h3>
        <div className="grid-2">
          <NumberInput
            label={t('common.width')}
            value={doc.width_mm}
            min={1}
            max={500}
            suffix="mm"
            onChange={(v) => onChange({ width_mm: v })}
          />
          <NumberInput
            label={t('common.height')}
            value={doc.height_mm}
            min={1}
            max={500}
            suffix="mm"
            onChange={(v) => onChange({ height_mm: v })}
          />
        </div>
        <NumberInput
          label={t('label.printResolution')}
          value={doc.dpi}
          min={72}
          max={1200}
          step={1}
          suffix="dpi"
          onChange={(v) => onChange({ dpi: Math.round(v) })}
        />
        <p className="hint">
          {t('label.geometryHint')} <code>px = round(dpi / 25.4 × mm)</code>.{' '}
          {t('label.geometryHint2')}
        </p>
      </section>

      <section className="section">
        <h3>{t('printer.title')}</h3>
        <PrinterPanel printer={printer} />
        {!printer.connected && <p className="hint">{t('printer.disabledHint')}</p>}
        <button type="button" className="btn" disabled={backendBusy} onClick={onTestBackend}>
          {backendBusy ? t('printer.checking') : t('printer.checkBackend')}
        </button>
      </section>

      <section className="section">
        <h3>{t('consumable.title')}</h3>
        <ConsumablePanel
          printer={printer}
          onApplySize={(width_mm, height_mm) => onChange({ width_mm, height_mm })}
        />
      </section>

      <section className="section">
        <h3>{t('label.document')}</h3>
        <p className="hint">
          {t('label.docSummary', {
            elements: t('footer.elements', { count: doc.elements.length }),
            values: t('footer.values', { count: valueCount }),
            version: doc.version,
          })}
        </p>
      </section>
    </div>
  );
}
