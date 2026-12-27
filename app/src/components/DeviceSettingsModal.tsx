import { useEffect, useState } from 'react';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import type { Translate } from '../i18n';
import { usePresence } from '../hooks/usePresence';
import { deviceSettings, flashFirmware, validateFirmware } from '../lib/tauri';
import type { DeviceAction, DeviceResult, FirmwareInfo } from '../lib/tauri';
import { NumberInput } from './NumberInput';

interface Props {
  open: boolean;
  printer: PrinterController;
  onClose: () => void;
}

interface ResultView {
  text: string;
  raw: string | null;
}

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function hexOpcode(opcode: number): string {
  return `0x${opcode.toString(16).padStart(2, '0')}`;
}

/** Localized one-liner for a parsed device reply. */
function describeResult(t: Translate, result: DeviceResult): string {
  if (!result.responded) return t('device.noResponse');
  const v = result.values;
  switch (result.action) {
    case 'paper_info':
      return t('device.paperInfoResult', {
        width: v.width_mm ?? '–',
        height: v.height_mm ?? '–',
        gap: v.gap_mm ?? '–',
      });
    case 'usage':
      return t('device.usageResult', { inner: v.inner ?? '–', outer: v.outer ?? '–' });
    case 'times':
      return t('device.timesResult', { first: v.first ?? '–', second: v.second ?? '–' });
    case 'firmware':
      return t('device.firmwareResult', { version: v.firmware ?? '–' });
    case 'serial':
      return t('device.serialResult', { serial: v.serial ?? '–' });
    default:
      return v.accepted === 'false' ? t('device.rejected') : t('device.accepted');
  }
}

/** Device maintenance and status dialog, opened from the printer panel. */
export function DeviceSettingsModal({ open, printer, onClose }: Props) {
  const t = useT();
  const { mounted, closing } = usePresence(open);
  const desktop = printer.desktop;
  const address = printer.connected?.address ?? null;
  const connectedName = printer.displayName ?? address;
  const [firmware, setFirmware] = useState<string | null>(null);
  const [serial, setSerial] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [result, setResult] = useState<ResultView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [shutdown, setShutdown] = useState(1);
  const [volume, setVolume] = useState(1);
  const [soundBt, setSoundBt] = useState(true);
  const [soundPower, setSoundPower] = useState(true);
  const [soundMessage, setSoundMessage] = useState<string | null>(null);
  const [fwInfo, setFwInfo] = useState<FirmwareInfo | null>(null);
  const [fwConfirm, setFwConfirm] = useState(false);
  const [fwMessage, setFwMessage] = useState<string | null>(null);
  const [fwError, setFwError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  // Read the read-only firmware/serial pair whenever the dialog opens on a
  // (new) connection. Failures stay silent: the explicit buttons report them.
  useEffect(() => {
    setFirmware(null);
    setSerial(null);
    setSoundMessage(null);
    setFwInfo(null);
    setFwConfirm(false);
    setFwMessage(null);
    setFwError(null);
    if (!open || !desktop || !address) return;
    let cancelled = false;
    (async () => {
      try {
        const fw = await deviceSettings({ kind: 'firmware' });
        if (cancelled) return;
        if (fw.responded) setFirmware(fw.values.firmware ?? null);
        const sn = await deviceSettings({ kind: 'serial' });
        if (!cancelled && sn.responded) setSerial(sn.values.serial ?? null);
      } catch {
        // Leave the dashes; the user can retry with "Read info".
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open, desktop, address]);

  const run = async (action: DeviceAction, key: string) => {
    setBusy(key);
    setError(null);
    try {
      const response = await deviceSettings(action);
      setResult({
        text: describeResult(t, response),
        raw: response.responded && response.raw
          ? `${hexOpcode(response.opcode)} · ${response.raw}`
          : null,
      });
      if (response.action === 'firmware' && response.responded) {
        setFirmware(response.values.firmware ?? null);
      }
      if (response.action === 'serial' && response.responded) {
        setSerial(response.values.serial ?? null);
      }
    } catch (err) {
      setResult(null);
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const refreshInfo = async () => {
    setBusy('info');
    setError(null);
    try {
      const fw = await deviceSettings({ kind: 'firmware' });
      setFirmware(fw.responded ? (fw.values.firmware ?? null) : null);
      const sn = await deviceSettings({ kind: 'serial' });
      setSerial(sn.responded ? (sn.values.serial ?? null) : null);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const readSounds = async () => {
    setBusy('sound-read');
    setError(null);
    setSoundMessage(null);
    try {
      const bt = await deviceSettings({ kind: 'sound', target: 1 });
      const power = await deviceSettings({ kind: 'sound', target: 2 });
      if (bt.values.enabled !== undefined) setSoundBt(bt.values.enabled === 'true');
      if (power.values.enabled !== undefined) setSoundPower(power.values.enabled === 'true');
      const label = (value: string | undefined) =>
        value === undefined ? '–' : value === 'true' ? t('device.soundOn') : t('device.soundOff');
      setSoundMessage(
        t('device.soundResult', {
          bt: label(bt.values.enabled),
          power: label(power.values.enabled),
        }),
      );
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const applySounds = async () => {
    setBusy('sound-apply');
    setError(null);
    setSoundMessage(null);
    try {
      const bt = await deviceSettings({ kind: 'sound', target: 1, value: soundBt });
      const power = await deviceSettings({ kind: 'sound', target: 2, value: soundPower });
      const accepted =
        bt.values.enabled !== undefined && power.values.enabled !== undefined;
      setSoundMessage(accepted ? t('device.soundApplied') : t('device.rejected'));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const pickFirmware = async () => {
    setFwError(null);
    setFwMessage(null);
    setFwConfirm(false);
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: 'Firmware', extensions: ['bin'] }],
      });
      if (typeof picked !== 'string') return;
      const info = await validateFirmware(picked);
      setFwInfo(info);
    } catch (err) {
      setFwInfo(null);
      setFwError(t('device.firmwareInvalid', { error: errorText(err) }));
    }
  };

  const doFlash = async () => {
    if (!fwInfo) return;
    setBusy('flash');
    setFwError(null);
    setFwMessage(null);
    try {
      const message = await flashFirmware(fwInfo.path);
      setFwMessage(t('device.flashDone', { message }));
      setFwConfirm(false);
    } catch (err) {
      setFwError(t('device.flashFailed', { error: errorText(err) }));
      setFwConfirm(false);
    } finally {
      setBusy(null);
    }
  };

  if (!mounted) return null;

  const ready = desktop && address !== null && busy === null;

  const button = (key: string, label: string, action: DeviceAction) => (
    <button
      type="button"
      className="small-btn"
      disabled={!ready}
      onClick={() => void run(action, key)}
    >
      {busy === key ? t('device.working') : label}
    </button>
  );

  return (
    <div
      className={`modal-backdrop${closing ? ' closing' : ''}`}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="modal device-modal"
        role="dialog"
        aria-modal="true"
        aria-label={t('device.title')}
      >
        <div className="modal-head">
          <div>
            <div className="modal-title">{t('device.title')}</div>
            <div className="modal-sub">
              {address ? connectedName : t('device.subtitle')}
            </div>
          </div>
          <button type="button" className="small-btn modal-close" onClick={onClose}>
            {t('device.close')}
          </button>
        </div>

        <div className="modal-body">
          {!desktop ? (
            <p className="hint">{t('printer.desktopOnly')}</p>
          ) : !address ? (
            <p className="hint">{t('device.notConnected')}</p>
          ) : (
            <>
              <dl className="printer-meta">
                <div>
                  <dt>{t('device.firmware')}</dt>
                  <dd>{firmware ?? '–'}</dd>
                </div>
                <div>
                  <dt>{t('device.serial')}</dt>
                  <dd>{serial ?? '–'}</dd>
                </div>
              </dl>

              <div className="btn-row">
                <button
                  type="button"
                  className="small-btn"
                  disabled={busy !== null}
                  onClick={() => void refreshInfo()}
                >
                  {busy === 'info' ? t('device.reading') : t('device.readInfo')}
                </button>
                {button('calibrate', t('device.calibrate'), { kind: 'calibrate' })}
                {button('paper', t('device.paperInfo'), { kind: 'paperInfo' })}
                {button('usage', t('device.usage'), { kind: 'usage' })}
                {button('times', t('device.times'), { kind: 'times' })}
                {button('test', t('device.testPage'), { kind: 'testPage' })}
                {button('reset', t('device.reset'), { kind: 'reset' })}
              </div>
              <p className="hint">{t('device.resetHint')}</p>

              <div className="device-settings-row">
                <label className="field">
                  <span className="label">{t('device.autoShutdown')}</span>
                  <select
                    value={shutdown}
                    onChange={(event) => setShutdown(Number(event.target.value))}
                  >
                    {[1, 2, 3, 4].map((value) => (
                      <option key={value} value={value}>
                        {t(`device.shutdown.${value}`)}
                      </option>
                    ))}
                  </select>
                </label>
                <button
                  type="button"
                  className="btn"
                  disabled={!ready}
                  onClick={() => void run({ kind: 'autoShutdown', value: shutdown }, 'shutdown')}
                >
                  {busy === 'shutdown' ? t('device.working') : t('device.apply')}
                </button>
              </div>
              <p className="hint">{t('device.shutdownHint')}</p>

              <div className="device-settings-row">
                <NumberInput
                  label={t('device.volume')}
                  value={volume}
                  min={0}
                  max={255}
                  step={1}
                  onChange={setVolume}
                />
                <button
                  type="button"
                  className="btn"
                  disabled={!ready}
                  onClick={() => void run({ kind: 'volume', value: volume }, 'volume')}
                >
                  {busy === 'volume' ? t('device.working') : t('device.apply')}
                </button>
              </div>
              <p className="hint">{t('device.volumeHint')}</p>

              <div className="device-settings-row">
                <label className="check-row">
                  <input
                    type="checkbox"
                    checked={soundBt}
                    onChange={(event) => setSoundBt(event.target.checked)}
                  />
                  {t('device.soundBt')}
                </label>
                <label className="check-row">
                  <input
                    type="checkbox"
                    checked={soundPower}
                    onChange={(event) => setSoundPower(event.target.checked)}
                  />
                  {t('device.soundPower')}
                </label>
              </div>
              <div className="btn-row">
                <button
                  type="button"
                  className="small-btn"
                  disabled={!ready}
                  onClick={() => void readSounds()}
                >
                  {busy === 'sound-read' ? t('device.working') : t('device.soundRead')}
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={!ready}
                  onClick={() => void applySounds()}
                >
                  {busy === 'sound-apply' ? t('device.working') : t('device.soundApply')}
                </button>
              </div>
              {soundMessage && <p className="hint">{soundMessage}</p>}

              <div className="firmware-section">
                <div className="label">{t('device.firmwareUpdate')}</div>
                <p className="hint">{t('device.firmwareHint')}</p>
                <div className="btn-row">
                  <button
                    type="button"
                    className="small-btn"
                    disabled={!desktop || address === null || busy !== null}
                    onClick={() => void pickFirmware()}
                  >
                    {fwInfo ? t('device.chooseAnother') : t('device.chooseFirmware')}
                  </button>
                </div>
                {fwInfo && (
                  <div className="firmware-summary">
                    <div className="firmware-path">{fwInfo.path}</div>
                    <div>
                      {t('device.firmwareSummary', {
                        version: fwInfo.version,
                        model: fwInfo.model_id,
                        size: fwInfo.total_len,
                        chunks: fwInfo.chunks,
                        crc: fwInfo.whole_crc32,
                      })}
                    </div>
                  </div>
                )}
                {fwInfo && !fwConfirm && (
                  <div className="btn-row">
                    <button
                      type="button"
                      className="btn danger"
                      disabled={!ready}
                      onClick={() => setFwConfirm(true)}
                    >
                      {busy === 'flash' ? t('device.flashing') : t('device.flashFirmware')}
                    </button>
                  </div>
                )}
                {fwConfirm && fwInfo && (
                  <div className="model-warning firmware-confirm">
                    <p>
                      {t('device.flashConfirm', {
                        version: fwInfo.version,
                        model: fwInfo.model_id,
                        crc: fwInfo.whole_crc32,
                        printer: connectedName ?? 'printer',
                      })}
                    </p>
                    <div className="btn-row">
                      <button
                        type="button"
                        className="btn danger"
                        disabled={busy !== null}
                        onClick={() => void doFlash()}
                      >
                        {busy === 'flash' ? t('device.flashing') : t('device.flashConfirmBtn')}
                      </button>
                      <button
                        type="button"
                        className="small-btn"
                        disabled={busy !== null}
                        onClick={() => setFwConfirm(false)}
                      >
                        {t('device.cancel')}
                      </button>
                    </div>
                  </div>
                )}
                {busy === 'flash' && <p className="hint">{t('device.flashingHint')}</p>}
                {fwMessage && <div className="model-warning info device-result">{fwMessage}</div>}
                {fwError && <p className="error-text">{fwError}</p>}
              </div>

              {result && (
                <div className="model-warning info device-result">
                  <span>
                    {result.text}
                    {result.raw && <code className="device-raw">{result.raw}</code>}
                  </span>
                </div>
              )}
              {error && (
                <p className="error-text">{t('device.failed', { error })}</p>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
