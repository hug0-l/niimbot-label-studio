import { useEffect, useRef, useState } from 'react';
import type { DeviceSpec } from '../deviceCatalog';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { consumableKey, remainingLabels, rollLimitState } from '../lib/consumable';
import type { RollSnapshot } from '../lib/roll';
import { defaultPrinterSettings, rollCanvasSize } from '../lib/rollAuto';
import { paperFormFromLabelType } from '../paper';
import type { PaperForm } from '../paper';
import {
  configurePrinter,
  deleteLabelSize,
  getLabelSize,
  queryOfficialLabelSize,
  readRfid,
  saveLabelSize,
} from '../lib/tauri';
import type { LabelSizeEntry, RfidInfo } from '../lib/tauri';
import { NumberInput } from './NumberInput';

interface Props {
  printer: PrinterController;
  /** Selected printer model; its printable width clips wide rolls. */
  spec: DeviceSpec;
  /** Paper form applied to the printer's label-type setting. */
  paperType: PaperForm;
  /** Update the paper form when the roll metadata names one (e.g. paperType 5). */
  onPaperTypeChange: (paperType: PaperForm) => void;
  /** Apply a catalog size to the label document (adapts the design). */
  onApplySize: (widthMm: number, heightMm: number) => void;
  /** Publish the current roll (bounds + catalog state) to the app. */
  onRollChange: (roll: RollSnapshot | null) => void;
  /** Show a page-level toast for automatic roll application. */
  onNotify?: (text: string, kind?: 'info' | 'success' | 'error') => void;
}

interface Notice {
  key: string;
  params?: Record<string, string | number>;
  kind: 'info' | 'error' | 'success';
}

interface FormState {
  width: number;
  height: number;
  labelType: string;
  material: string;
  note: string;
}

const EMPTY_FORM: FormState = { width: 30, height: 20, labelType: '', material: '', note: '' };

/** Which catalog action is in flight, for button labels and disabling. */
type BusyAction = 'lookup' | 'save' | 'delete' | 'official' | 'apply' | null;

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function formFromEntry(entry: LabelSizeEntry): FormState {
  return {
    width: entry.width_mm,
    height: entry.height_mm,
    labelType: entry.label_type,
    material: entry.material,
    note: entry.note,
  };
}

/** RFID tag reader and local consumable catalog, shown in the Label tab. */
export function ConsumablePanel({
  printer,
  spec,
  paperType,
  onPaperTypeChange,
  onApplySize,
  onRollChange,
  onNotify,
}: Props) {
  const t = useT();
  const desktop = printer.desktop;
  const connected = printer.connected !== null;
  const connectedAddress = printer.connected?.address ?? null;
  const connectedSerial = printer.connected?.serial_number ?? null;
  /** Last connection for which the RFID tag was read automatically. */
  const autoReadKey = useRef<string | null>(null);
  const [tag, setTag] = useState<RfidInfo | null>(null);
  const [reading, setReading] = useState(false);
  const [key, setKey] = useState('');
  const [entry, setEntry] = useState<LabelSizeEntry | null>(null);
  const [lookedUp, setLookedUp] = useState(false);
  const [form, setForm] = useState<FormState>(EMPTY_FORM);
  const [busy, setBusy] = useState<BusyAction>(null);
  const [notice, setNotice] = useState<Notice | null>(null);

  const patchForm = (patch: Partial<FormState>) =>
    setForm((current) => ({ ...current, ...patch }));

  /** Typing a new key invalidates the entry shown for the previous one. */
  const changeKey = (value: string) => {
    setKey(value);
    setEntry(null);
    setLookedUp(false);
  };

  const lookup = async (rawKey: string) => {
    const target = rawKey.trim();
    if (!desktop || !target) {
      setNotice({ key: 'consumable.keyRequired', kind: 'error' });
      return;
    }
    setBusy('lookup');
    setNotice(null);
    try {
      const found = await getLabelSize(target);
      setEntry(found);
      setLookedUp(true);
      setForm(found ? formFromEntry(found) : EMPTY_FORM);
    } catch (err) {
      setNotice({ key: 'consumable.lookupFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  /** Apply a looked-up size to the canvas and push matching printer settings. */
  const applyResolved = async (
    found: LabelSizeEntry,
    source: 'local' | 'cloud' | 'manual',
  ) => {
    const size = rollCanvasSize(found.width_mm, found.height_mm, spec);
    onApplySize(size.width_mm, size.height_mm);
    const form = paperFormFromLabelType(found.label_type) ?? paperType;
    if (form !== paperType) onPaperTypeChange(form);
    try {
      await configurePrinter(defaultPrinterSettings(spec, form));
    } catch (err) {
      setNotice({
        key: 'consumable.autoSettingsFailed',
        params: { error: errorText(err) },
        kind: 'error',
      });
      return;
    }
    const noticeKey =
      source === 'cloud' ? 'consumable.autoAppliedCloud' : 'consumable.autoApplied';
    const params = { width: size.width_mm, height: size.height_mm };
    setNotice({ key: noticeKey, params, kind: 'success' });
    onNotify?.(t(noticeKey, params), 'success');
  };

  /**
   * Read the paper RFID tag, resolve its size from the local catalog (falling
   * back to one official cloud lookup and caching the result), then apply the
   * size to the canvas and the model/paper settings to the printer.
   */
  const read = async () => {
    setReading(true);
    setNotice(null);
    try {
      const info = await readRfid('paper');
      setTag(info);
      const tagKey = consumableKey(info);
      if (!tagKey) {
        setEntry(null);
        setLookedUp(false);
        return;
      }
      setKey(tagKey);
      let found: LabelSizeEntry | null = null;
      let source: 'local' | 'cloud' = 'local';
      try {
        found = await getLabelSize(tagKey);
      } catch {
        found = null;
      }
      if (!found) {
        try {
          const official = await queryOfficialLabelSize(tagKey);
          source = 'cloud';
          found = official;
          try {
            found = await saveLabelSize(tagKey, {
              width_mm: official.width_mm,
              height_mm: official.height_mm,
              label_type: official.label_type,
              material: official.material,
              note: official.note || 'official',
            });
          } catch {
            // Caching is best effort; the size is still applied below.
          }
        } catch (err) {
          setEntry(null);
          setLookedUp(true);
          setForm(EMPTY_FORM);
          setNotice({
            key: 'consumable.autoUnknown',
            params: { key: tagKey, error: errorText(err) },
            kind: 'error',
          });
          return;
        }
      }
      setEntry(found);
      setLookedUp(true);
      setForm(formFromEntry(found));
      await applyResolved(found, source);
    } catch (err) {
      setNotice({ key: 'consumable.readFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setReading(false);
    }
  };

  const save = async () => {
    const target = key.trim();
    if (!target) {
      setNotice({ key: 'consumable.keyRequired', kind: 'error' });
      return;
    }
    if (!(form.width > 0) || !(form.height > 0)) {
      setNotice({ key: 'consumable.sizeRequired', kind: 'error' });
      return;
    }
    setBusy('save');
    setNotice(null);
    try {
      const saved = await saveLabelSize(target, {
        width_mm: form.width,
        height_mm: form.height,
        label_type: form.labelType,
        material: form.material,
        note: form.note,
      });
      setEntry(saved);
      setLookedUp(true);
      setNotice({ key: 'consumable.saved', kind: 'success' });
    } catch (err) {
      setNotice({ key: 'consumable.saveFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  const remove = async () => {
    const target = key.trim();
    if (!target) return;
    setBusy('delete');
    setNotice(null);
    try {
      await deleteLabelSize(target);
      setEntry(null);
      setLookedUp(false);
      setNotice({ key: 'consumable.deleted', kind: 'success' });
    } catch (err) {
      setNotice({ key: 'consumable.deleteFailed', params: { error: errorText(err) }, kind: 'error' });
    } finally {
      setBusy(null);
    }
  };

  const queryOfficial = async () => {
    const target = key.trim();
    if (!target) {
      setNotice({ key: 'consumable.keyRequired', kind: 'error' });
      return;
    }
    setBusy('official');
    setNotice(null);
    try {
      const official = await queryOfficialLabelSize(target);
      let found = official;
      try {
        // Cache the one-off cloud lookup locally for offline reuse.
        found = await saveLabelSize(target, {
          width_mm: official.width_mm,
          height_mm: official.height_mm,
          label_type: official.label_type,
          material: official.material,
          note: official.note || 'official',
        });
      } catch {
        // Keep showing the cloud result even if the cache write fails.
      }
      setEntry(found);
      setLookedUp(true);
      setForm(formFromEntry(found));
    } catch (err) {
      setNotice({
        key: 'consumable.officialFailed',
        params: { error: errorText(err) },
        kind: 'error',
      });
    } finally {
      setBusy(null);
    }
  };

  const apply = async () => {
    if (!entry || busy !== null) return;
    setBusy('apply');
    setNotice(null);
    try {
      await applyResolved(entry, 'manual');
    } finally {
      setBusy(null);
    }
  };

  const remaining = tag ? remainingLabels(tag) : null;
  // D11 Pro R5 lock: the firmware blocks printing (0xDB 14 WriteRfidFail) when
  // the tag is missing/unreadable or `used >= limit` (the RfidInfo `capacity`
  // field is the roll limit). The USB-CDC console unlock bypasses the check.
  const limitState = tag ? rollLimitState(tag) : 'unknown';

  // Share the current roll with the Data tab. `entry` tracks the local catalog
  // state of this roll, so the batch estimate only shows once it is known.
  useEffect(() => {
    if (!tag || !tag.tag_present) return;
    const tagKey = consumableKey(tag);
    if (!tagKey) return;
    onRollChange({
      key: tagKey,
      barcode: tag.barcode,
      capacity: tag.capacity,
      used: tag.used,
      catalog: entry !== null,
      updated: new Date().toISOString(),
    });
  }, [tag, entry, onRollChange]);

  // When the printer connects (or reconnects), read the paper roll once and
  // auto-apply its size and printer settings. A manual read button stays
  // available for swapping rolls while connected.
  useEffect(() => {
    if (!desktop || !connectedAddress) {
      autoReadKey.current = null;
      return;
    }
    const key = `${connectedAddress}:${connectedSerial ?? ''}`;
    if (autoReadKey.current === key) return;
    autoReadKey.current = key;
    void read();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [desktop, connectedAddress, connectedSerial]);

  return (
    <div className="printer-panel">
      {!desktop && <p className="hint">{t('consumable.desktopOnly')}</p>}
      {desktop && !connected && <p className="hint">{t('consumable.connectFirst')}</p>}

      <div className="btn-row">
        <button
          type="button"
          className="btn"
          disabled={!desktop || !connected || reading}
          onClick={() => void read()}
        >
          {reading ? t('consumable.reading') : t('consumable.readRfid')}
        </button>
        {desktop && (
          <button
            type="button"
            className="btn ghost"
            disabled={busy !== null || !key.trim()}
            onClick={() => void queryOfficial()}
          >
            {busy === 'official' ? t('consumable.querying') : t('consumable.queryOfficial')}
          </button>
        )}
      </div>
      {desktop && <p className="hint">{t('consumable.officialHint')}</p>}

      {tag &&
        (tag.tag_present ? (
          <>
            <dl className="printer-meta">
              {tag.barcode && (
                <div>
                  <dt>{t('consumable.barcode')}</dt>
                  <dd>{tag.barcode}</dd>
                </div>
              )}
              {tag.uuid && (
                <div>
                  <dt>{t('consumable.uuid')}</dt>
                  <dd>{tag.uuid}</dd>
                </div>
              )}
              {tag.serial && (
                <div>
                  <dt>{t('consumable.serial')}</dt>
                  <dd>{tag.serial}</dd>
                </div>
              )}
              {tag.capacity !== null && (
                <div>
                  <dt>{t('consumable.capacity')}</dt>
                  <dd>{tag.capacity}</dd>
                </div>
              )}
              {tag.used !== null && (
                <div>
                  <dt>{t('consumable.used')}</dt>
                  <dd>{tag.used}</dd>
                </div>
              )}
              {remaining !== null && (
                <div>
                  <dt>{t('consumable.remaining')}</dt>
                  <dd>{remaining}</dd>
                </div>
              )}
              {tag.consumable_type !== null && (
                <div>
                  <dt>{t('consumable.consumableType')}</dt>
                  <dd>{tag.consumable_type}</dd>
                </div>
              )}
            </dl>
            {limitState === 'over-limit' && tag && (
              <div className="model-warning warn" role="alert">
                {t('consumable.limitExceeded', {
                  used: tag.used ?? 0,
                  limit: tag.capacity ?? 0,
                })}
              </div>
            )}
            {limitState === 'at-limit' && tag && (
              <div className="model-warning warn">
                {t('consumable.limitReached', {
                  used: tag.used ?? 0,
                  limit: tag.capacity ?? 0,
                })}
              </div>
            )}
          </>
        ) : (
          <p className="hint">{t('consumable.noTag')}</p>
        ))}

      <div className="field">
        <span className="label">{t('consumable.key')}</span>
        <div className="btn-row">
          <input
            type="text"
            value={key}
            placeholder={t('consumable.keyPlaceholder')}
            onChange={(event) => changeKey(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void lookup(key);
            }}
          />
          <button
            type="button"
            className="small-btn"
            disabled={!desktop || busy !== null || !key.trim()}
            onClick={() => void lookup(key)}
          >
            {busy === 'lookup' ? t('consumable.looking') : t('consumable.lookup')}
          </button>
        </div>
      </div>

      {lookedUp &&
        (entry ? (
          <>
            <dl className="printer-meta">
              <div>
                <dt>{t('consumable.known')}</dt>
                <dd>
                  {entry.width_mm} × {entry.height_mm} mm
                </dd>
              </div>
              {entry.label_type && (
                <div>
                  <dt>{t('consumable.labelType')}</dt>
                  <dd>{entry.label_type}</dd>
                </div>
              )}
              {entry.material && (
                <div>
                  <dt>{t('consumable.material')}</dt>
                  <dd>{entry.material}</dd>
                </div>
              )}
              {entry.note && (
                <div>
                  <dt>{t('consumable.note')}</dt>
                  <dd>{entry.note}</dd>
                </div>
              )}
            </dl>
            {entry.updated && (
              <p className="hint">{t('consumable.updated', { date: entry.updated })}</p>
            )}
            <div className="btn-row">
              <button
                type="button"
                className="btn"
                disabled={busy !== null}
                onClick={() => void apply()}
              >
                {busy === 'apply' ? t('consumable.applying') : t('consumable.apply')}
              </button>
              <button
                type="button"
                className="small-btn"
                disabled={busy !== null}
                onClick={() => void remove()}
              >
                {t('consumable.delete')}
              </button>
            </div>
          </>
        ) : (
          <p className="hint">{t('consumable.unknown')}</p>
        ))}

      {lookedUp && (
        <div className="consumable-form">
          <div className="grid-2">
            <NumberInput
              label={t('consumable.width')}
              value={form.width}
              min={1}
              max={500}
              suffix="mm"
              onChange={(width) => patchForm({ width })}
            />
            <NumberInput
              label={t('consumable.height')}
              value={form.height}
              min={1}
              max={500}
              suffix="mm"
              onChange={(height) => patchForm({ height })}
            />
          </div>
          <label className="field">
            <span className="label">{t('consumable.labelType')}</span>
            <input
              type="text"
              value={form.labelType}
              onChange={(event) => patchForm({ labelType: event.target.value })}
            />
          </label>
          <label className="field">
            <span className="label">{t('consumable.material')}</span>
            <input
              type="text"
              value={form.material}
              onChange={(event) => patchForm({ material: event.target.value })}
            />
          </label>
          <label className="field">
            <span className="label">{t('consumable.note')}</span>
            <input
              type="text"
              value={form.note}
              onChange={(event) => patchForm({ note: event.target.value })}
            />
          </label>
          <div className="btn-row">
            <button type="button" className="btn" disabled={busy !== null} onClick={() => void save()}>
              {busy === 'save' ? t('consumable.saving') : t('consumable.save')}
            </button>
          </div>
        </div>
      )}

      {notice && (
        <p
          className={notice.kind === 'error' ? 'error-text' : 'hint'}
          role={notice.kind === 'error' ? 'alert' : undefined}
        >
          {t(notice.key, { error: '', ...notice.params })}
        </p>
      )}
    </div>
  );
}
