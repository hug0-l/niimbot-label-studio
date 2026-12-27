import { useState } from 'react';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { unlockRfid } from '../lib/tauri';
import type { ConsoleUnlockResult } from '../lib/tauri';

/** USB VID of the NIIMBOT USB-CDC debug console (`USB Serial Device`). */
export const CONSOLE_USB_VID = 0x3513;
/** USB PID of the NIIMBOT USB-CDC debug console. */
export const CONSOLE_USB_PID = 0x0001;

interface Props {
  printer: PrinterController;
  /** Console port from the app preferences (e.g. `COM5`). */
  consolePort: string;
  /** True when the `#20001` line is sent before every print job. */
  unlockBeforePrint: boolean;
  onConsolePortChange: (value: string) => void;
  onUnlockBeforePrintChange: (value: boolean) => void;
}

/**
 * D11 Pro R5 RFID unlock through the USB-CDC debug console (`#20001`).
 *
 * The console is a separate USB CDC ACM port (VID:PID 3513:0001, e.g. COM5),
 * independent of the SPP/BLE printer link. `#20001 V04.01,D11_Pro-<serial>*`
 * sets the firmware bypass flag so PrintStart / SetPageSize / PrintQuantity
 * skip the `0xDB 14` (WriteRfidFail) abort when the tag is missing,
 * unreadable or over its limit. The flag is cleared at PrintEnd and on
 * power-off, so the line is re-sent before every job — the 16-level
 * grayscale path included.
 */
export function ConsoleUnlockPanel({
  printer,
  consolePort,
  unlockBeforePrint,
  onConsolePortChange,
  onUnlockBeforePrintChange,
}: Props) {
  const t = useT();
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ConsoleUnlockResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const connected = printer.connected !== null;
  const port = consolePort.trim();
  const candidates = printer.serialDevices.filter(
    (device) => device.vid === CONSOLE_USB_VID && device.pid === CONSOLE_USB_PID,
  );

  const sendNow = async () => {
    if (!port) {
      setError(t('consoleUnlock.portRequired'));
      return;
    }
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      setResult(await unlockRfid(port));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="console-unlock">
      <div className="device-list-title">{t('consoleUnlock.title')}</div>
      <p className="hint">{t('consoleUnlock.hint')}</p>
      <div className="field">
        <span className="label">{t('consoleUnlock.port')}</span>
        <div className="btn-row">
          <input
            type="text"
            list="niimbot-console-ports"
            value={consolePort}
            placeholder={t('consoleUnlock.portPlaceholder')}
            onChange={(event) => onConsolePortChange(event.target.value)}
          />
          <datalist id="niimbot-console-ports">
            {printer.serialDevices.map((device) => {
              const usb =
                device.vid !== null && device.pid !== null
                  ? `${device.vid.toString(16).padStart(4, '0')}:${device.pid
                      .toString(16)
                      .padStart(4, '0')}`
                  : null;
              return (
                <option key={device.port} value={device.port}>
                  {[device.port, usb, device.description ?? device.product]
                    .filter(Boolean)
                    .join(' — ')}
                </option>
              );
            })}
          </datalist>
          <button
            type="button"
            className="small-btn"
            disabled={printer.portsLoading}
            onClick={() => void printer.refreshPorts()}
          >
            {printer.portsLoading ? t('printer.refreshing') : t('printer.refresh')}
          </button>
        </div>
      </div>
      {candidates.length > 0 && (
        <p className="hint">
          {t('consoleUnlock.detected', {
            ports: candidates.map((device) => device.port).join(', '),
          })}
        </p>
      )}
      <label className="check-row">
        <input
          type="checkbox"
          checked={unlockBeforePrint}
          disabled={port.length === 0}
          onChange={(event) => onUnlockBeforePrintChange(event.target.checked)}
        />
        {t('consoleUnlock.beforePrint')}
      </label>
      <div className="btn-row">
        <button
          type="button"
          className="small-btn"
          disabled={!connected || busy || port.length === 0}
          onClick={() => void sendNow()}
        >
          {busy ? t('consoleUnlock.sending') : t('consoleUnlock.sendNow')}
        </button>
      </div>
      {result && (
        <div
          className={
            result.accepted
              ? 'model-warning info device-result'
              : 'model-warning warn device-result'
          }
        >
          <span>
            {result.accepted
              ? t('consoleUnlock.accepted', { line: result.line, reply: result.reply })
              : t('consoleUnlock.rejected', { line: result.line, reply: result.reply })}
          </span>
        </div>
      )}
      {error && <p className="error-text">{t('consoleUnlock.failed', { error })}</p>}
    </div>
  );
}
