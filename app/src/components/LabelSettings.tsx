import type { LabelDocument } from '../types';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import {
  modelDisplayName,
  profileForModel,
  sortedDevices,
  validateDocument,
} from '../printerProfile';
import { NumberInput } from './NumberInput';
import { PrinterPanel } from './PrinterPanel';
import { ConsumablePanel } from './ConsumablePanel';

interface Props {
  doc: LabelDocument;
  onChange: (patch: Partial<Pick<LabelDocument, 'width_mm' | 'height_mm' | 'dpi'>>) => void;
  /** Selected printer model id (catalog DeviceSpec id). */
  modelId: string;
  onModelChange: (modelId: string) => void;
  /** Apply the model's dpi and width limit to the document. */
  onApplyModelDefaults: () => void;
  onTestBackend: () => void;
  backendBusy: boolean;
  printer: PrinterController;
}

export function LabelSettings({
  doc,
  onChange,
  modelId,
  onModelChange,
  onApplyModelDefaults,
  onTestBackend,
  backendBusy,
  printer,
}: Props) {
  const t = useT();
  const valueCount = Object.keys(doc.values).length;
  const profile = profileForModel(modelId);
  const warnings = validateDocument(doc, profile.spec);
  const [minWidth, maxWidth] = profile.widthRange;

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
        <h3>{t('model.title')}</h3>
        <label className="field">
          <span className="label">{t('model.select')}</span>
          <select value={modelId} onChange={(event) => onModelChange(event.target.value)}>
            {sortedDevices().map((device) => (
              <option key={device.id} value={device.id}>
                {modelDisplayName(device)}
              </option>
            ))}
          </select>
        </label>
        <dl className="model-meta">
          <div>
            <dt>{t('model.resolution')}</dt>
            <dd>{profile.spec.dpi} dpi</dd>
          </div>
          <div>
            <dt>{t('model.widthRange')}</dt>
            <dd>
              {minWidth === maxWidth ? `${maxWidth} mm` : `${minWidth}–${maxWidth} mm`}
            </dd>
          </div>
          <div>
            <dt>{t('model.maxHeight')}</dt>
            <dd>{profile.spec.maxPrintHeightMm} mm</dd>
          </div>
          <div>
            <dt>{t('model.rfid')}</dt>
            <dd>{profile.spec.rfidType}</dd>
          </div>
        </dl>
        <div className="model-badges">
          {profile.features.map((feature) => (
            <span
              key={feature.id}
              className={feature.enabled ? 'model-badge on' : 'model-badge'}
            >
              {t(`model.feature.${feature.id}`)}
            </span>
          ))}
        </div>
        {profile.consumables.length > 0 ? (
          <ul className="model-consumables">
            {profile.consumables.map((consumable) => (
              <li key={consumable.code}>{consumable.name}</li>
            ))}
          </ul>
        ) : (
          <p className="hint">{t('model.noConsumables')}</p>
        )}
        <button type="button" className="btn" onClick={onApplyModelDefaults}>
          {t('model.applyDefaults')}
        </button>
        {warnings.length > 0 && (
          <div className="model-warnings">
            {warnings.map((warning) => (
              <div key={warning.messageKey} className={`model-warning ${warning.level}`}>
                <span>{t(warning.messageKey, warning.params)}</span>
                {warning.messageKey === 'model.warn.dpiMismatch' && (
                  <button
                    type="button"
                    className="small-btn"
                    onClick={() => onChange({ dpi: profile.spec.dpi })}
                  >
                    {t('model.fixDpi', { dpi: profile.spec.dpi })}
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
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
