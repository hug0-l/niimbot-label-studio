import { useState } from 'react';
import type { LabelDocument } from '../types';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import type { RollSnapshot } from '../lib/roll';
import { normalizeRotation } from '../rotation';
import {
  modelDisplayName,
  profileForModel,
  sortedDevices,
  validateDocument,
} from '../printerProfile';
import {
  PAPER_FORMS,
  matchesPreset,
  paperPresets,
  presetFitsModel,
} from '../paper';
import type { PaperForm } from '../paper';
import { NumberInput } from './NumberInput';
import { ConsumablePanel } from './ConsumablePanel';

interface Props {
  doc: LabelDocument;
  onChange: (
    patch: Partial<Pick<LabelDocument, 'width_mm' | 'height_mm' | 'dpi' | 'print_rotation'>>,
  ) => void;
  /** Selected printer model id (catalog DeviceSpec id). */
  modelId: string;
  onModelChange: (modelId: string) => void;
  /** Paper form of the loaded roll (gap, black mark, continuous, transparent). */
  paperType: PaperForm;
  onPaperTypeChange: (paperType: PaperForm) => void;
  /** Apply the model's dpi and width limit to the document. */
  onApplyModelDefaults: () => void;
  /** Apply a paper size, scaling the current design to fit it. */
  onApplySize: (widthMm: number, heightMm: number) => void;
  printer: PrinterController;
  /** Last RFID roll read, shared with the Data tab's batch estimate. */
  onRollChange: (roll: RollSnapshot | null) => void;
  /** Page-level toast for automatic roll application. */
  onNotify?: (text: string, kind?: 'info' | 'success' | 'error') => void;
}

export function LabelSettings({
  doc,
  onChange,
  modelId,
  onModelChange,
  paperType,
  onPaperTypeChange,
  onApplyModelDefaults,
  onApplySize,
  printer,
  onRollChange,
  onNotify,
}: Props) {
  const t = useT();
  const valueCount = Object.keys(doc.values).length;
  const profile = profileForModel(modelId);
  const warnings = validateDocument(doc, profile.spec);
  const [minWidth, maxWidth] = profile.widthRange;
  const presets = paperPresets(profile.spec);
  const activePreset = presets.find((preset) => matchesPreset(doc, preset)) ?? null;
  const [customOpen, setCustomOpen] = useState(false);
  const [calibrationHint, setCalibrationHint] = useState(false);
  // Any size that is not a preset is custom; the chip also opens the fields.
  const showCustom = customOpen || activePreset === null;
  const rotation = normalizeRotation(doc.print_rotation);
  const landscape = doc.width_mm >= doc.height_mm;
  /** Swap the label axes and turn the print raster a quarter clockwise. */
  const swapOrientation = () => {
    onChange({
      width_mm: doc.height_mm,
      height_mm: doc.width_mm,
      print_rotation: normalizeRotation(rotation + 90),
    });
  };
  const setOrientation = (target: 'portrait' | 'landscape') => {
    if ((target === 'landscape') === landscape) return;
    swapOrientation();
  };

  return (
    <div>
      <section className="section">
        <h3>{t('consumable.title')}</h3>
        <ConsumablePanel
          printer={printer}
          spec={profile.spec}
          paperType={paperType}
          onPaperTypeChange={onPaperTypeChange}
          onApplySize={onApplySize}
          onRollChange={onRollChange}
          onNotify={onNotify}
        />
      </section>

      <section className="section">
        <h3>{t('paper.title')}</h3>
        <div className="paper-chips" role="group" aria-label={t('label.orientation')}>
          <button
            type="button"
            className="paper-chip"
            aria-pressed={!landscape}
            onClick={() => setOrientation('portrait')}
          >
            {t('label.orientation.portrait')}
          </button>
          <button
            type="button"
            className="paper-chip"
            aria-pressed={landscape}
            onClick={() => setOrientation('landscape')}
          >
            {t('label.orientation.landscape')}
          </button>
          <button
            type="button"
            className="paper-chip"
            title={t('label.orientation.swapHint')}
            onClick={swapOrientation}
          >
            ⇄ {t('label.orientation.swap')}
          </button>
        </div>
        <p className="hint">
          {t('label.orientationHint', { width: doc.width_mm, height: doc.height_mm })}
        </p>
        <div className="paper-chips" role="group" aria-label={t('paper.presetsAria')}>
          {presets.map((preset) => {
            const fits = presetFitsModel(profile.spec, preset);
            const pressed = activePreset !== null && matchesPreset(activePreset, preset);
            return (
              <button
                key={`${preset.width_mm}x${preset.height_mm}`}
                type="button"
                className="paper-chip"
                aria-pressed={pressed}
                disabled={!fits}
                title={fits ? undefined : t('paper.presetTooLong')}
                onClick={() => {
                  setCustomOpen(false);
                  onApplySize(preset.width_mm, preset.height_mm);
                }}
              >
                {preset.width_mm} × {preset.height_mm} mm
              </button>
            );
          })}
          <button
            type="button"
            className="paper-chip"
            aria-pressed={showCustom}
            onClick={() => setCustomOpen(true)}
          >
            {t('paper.custom')}
          </button>
        </div>
        <p className="hint">{t('paper.sizeHint')}</p>
        {showCustom && (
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
        )}
        <label className="field">
          <span className="label">{t('paper.form')}</span>
          <select
            value={paperType}
            onChange={(event) => {
              onPaperTypeChange(event.target.value as PaperForm);
              setCalibrationHint(true);
            }}
          >
            {PAPER_FORMS.map((form) => (
              <option key={form} value={form}>
                {t(`paper.form.${form}`)}
              </option>
            ))}
          </select>
        </label>
        {calibrationHint && profile.spec.features.calibration && (
          <div className="model-warning info">
            <span>{t('paper.calibrationHint')}</span>
            <button
              type="button"
              className="small-btn"
              onClick={() => setCalibrationHint(false)}
            >
              {t('paper.dismiss')}
            </button>
          </div>
        )}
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
        <button type="button" className="btn" onClick={onApplyModelDefaults}>
          {t('model.applyDefaults')}
        </button>
        <details className="advanced-details">
          <summary>{t('model.details')}</summary>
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
        </details>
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
                {warning.messageKey === 'model.warn.tooWide' && (
                  <button
                    type="button"
                    className="small-btn"
                    onClick={onApplyModelDefaults}
                  >
                    {t('model.fixSize')}
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      <details className="advanced-details section-advanced">
        <summary>{t('label.advanced')}</summary>
        <div className="advanced-body">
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
          <h4>{t('label.document')}</h4>
          <p className="hint">
            {t('label.docSummary', {
              elements: t('footer.elements', { count: doc.elements.length }),
              values: t('footer.values', { count: valueCount }),
              version: doc.version,
            })}
          </p>
        </div>
      </details>
    </div>
  );
}
