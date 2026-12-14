import { useState } from 'react';
import type { DeviceSpec } from '../deviceCatalog';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { configurePrinter } from '../lib/tauri';
import { PAPER_FORM_CODES } from '../paper';
import type { PaperForm } from '../paper';

type PrintMode = 'thermal' | 'transfer';

/** Speed byte range offered in the UI (the protocol field is one byte). */
const SPEED_MIN = 1;
const SPEED_MAX = 5;
const SPEED_DEFAULT = 2;

interface Props {
  spec: DeviceSpec;
  paperType: PaperForm;
  printer: PrinterController;
}

interface Result {
  ok: boolean;
  text: string;
}

/**
 * Print-quality settings for the connected printer: density, speed, copies,
 * print mode, half cut (cutter models only) and a test page. The values are
 * applied by the `configure_printer` Tauri command.
 */
export function PrintSettings({ spec, paperType, printer }: Props) {
  const t = useT();
  const [density, setDensity] = useState(spec.density.default);
  const [speed, setSpeed] = useState(SPEED_DEFAULT);
  const [copies, setCopies] = useState(1);
  const [mode, setMode] = useState<PrintMode>('thermal');
  const [halfCut, setHalfCut] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Result | null>(null);

  // The backend reports "not connected" itself, but a disabled panel is clearer.
  const enabled = printer.desktop && printer.connected !== null;

  const send = async () => {
    setBusy(true);
    setResult(null);
    try {
      await configurePrinter({
        density,
        speed,
        label_type: PAPER_FORM_CODES[paperType],
        print_mode: mode === 'thermal' ? 1 : 2,
        ...(spec.features.cutter ? { half_cut: halfCut ? 1 : 0 } : {}),
        copies,
        test_page: true,
      });
      setResult({ ok: true, text: t('printSettings.sent') });
    } catch (err) {
      setResult({
        ok: false,
        text: t('printSettings.failed', {
          error: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="print-settings">
      {!printer.desktop && <p className="hint">{t('printer.desktopOnly')}</p>}
      {printer.desktop && !printer.connected && (
        <p className="hint">{t('printSettings.connectHint')}</p>
      )}

      <fieldset className="print-settings-fields" disabled={!enabled}>
        <label className="field">
          <span className="label">
            {t('printSettings.density')} · {density}
          </span>
          <input
            type="range"
            min={spec.density.start}
            max={spec.density.end}
            step={1}
            value={density}
            onChange={(event) => setDensity(Number(event.target.value))}
          />
        </label>

        <label className="field">
          <span className="label">
            {t('printSettings.speed')} · {speed}
          </span>
          <input
            type="range"
            min={SPEED_MIN}
            max={SPEED_MAX}
            step={1}
            value={speed}
            onChange={(event) => setSpeed(Number(event.target.value))}
          />
        </label>

        <div className="grid-2">
          <label className="field">
            <span className="label">{t('printSettings.copies')}</span>
            <input
              type="number"
              min={1}
              max={99}
              value={copies}
              onChange={(event) =>
                setCopies(Math.min(99, Math.max(1, Math.round(Number(event.target.value) || 1))))
              }
            />
          </label>
          <div className="field">
            <span className="label">{t('printSettings.mode')}</span>
            <div className="seg" role="group" aria-label={t('printSettings.mode')}>
              <button
                type="button"
                className={mode === 'thermal' ? 'active' : ''}
                aria-pressed={mode === 'thermal'}
                onClick={() => setMode('thermal')}
              >
                {t('printSettings.mode.thermal')}
              </button>
              <button
                type="button"
                className={mode === 'transfer' ? 'active' : ''}
                aria-pressed={mode === 'transfer'}
                onClick={() => setMode('transfer')}
              >
                {t('printSettings.mode.transfer')}
              </button>
            </div>
          </div>
        </div>

        {spec.features.cutter && (
          <label className="check-row">
            <input
              type="checkbox"
              checked={halfCut}
              onChange={(event) => setHalfCut(event.target.checked)}
            />
            {t('printSettings.halfCut')}
          </label>
        )}

        <button type="button" className="btn" disabled={busy} onClick={() => void send()}>
          {busy ? t('printSettings.printing') : t('printSettings.testPage')}
        </button>
      </fieldset>

      {result && (
        <p className={result.ok ? 'settings-message ok' : 'settings-message error'}>
          {result.text}
        </p>
      )}
    </div>
  );
}
