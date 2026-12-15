import { useState } from 'react';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { formatBleDevice, formatSerialDevice } from '../lib/deviceName';
import { DeviceSettingsModal } from './DeviceSettingsModal';

interface Props {
  printer: PrinterController;
}

type ConnectionKind = 'ble' | 'serial';

/**
 * Printer discovery / connection controls, shown in the Label tab.
 *
 * Two links are offered on the desktop: Bluetooth LE (scan + pick a device,
 * with remembered devices shown before the first scan) and classic serial
 * (ports with OS description and NIIMBOT handshake names). Both share the
 * connected status, the link state and the Disconnect button.
 */
export function PrinterPanel({ printer }: Props) {
  const t = useT();
  const [deviceOpen, setDeviceOpen] = useState(false);
  const [connection, setConnection] = useState<ConnectionKind>(
    () => printer.lastLink?.link ?? 'ble',
  );
  const [selectedPort, setSelectedPort] = useState('');
  const {
    desktop,
    devices,
    connected,
    displayName,
    linkState,
    reconnectAttempt,
    lastLink,
    scanning,
    connecting,
    disconnecting,
    notice,
    serialDevices,
    portsLoading,
    serialConnecting,
    scan,
    connect,
    connectSerial,
    refreshPorts,
    disconnect,
  } = printer;

  // Prefer the last used port when it is still present; otherwise keep the
  // dropdown valid as ports appear or disappear after a refresh.
  const availablePorts = serialDevices.map((device) => device.port);
  const lastPort = lastLink?.link === 'serial' ? lastLink.port : '';
  const port = availablePorts.includes(selectedPort)
    ? selectedPort
    : availablePorts.includes(lastPort)
      ? lastPort
      : (availablePorts[0] ?? '');

  const busy = connecting !== null || serialConnecting !== null;
  const active = connected !== null || linkState === 'reconnecting';
  const pillClass =
    linkState === 'connected' ? 'status-pill ok' : linkState !== 'disconnected' ? 'status-pill warn' : 'status-pill';
  const pillText =
    linkState === 'connected'
      ? t('printer.connected')
      : linkState === 'reconnecting'
        ? t('printer.reconnectingAttempt', { attempt: reconnectAttempt || 1 })
        : linkState === 'connecting'
          ? t('printer.connecting')
          : t('printer.notConnected');
  const linkLabel =
    connected?.link === 'serial'
      ? t('printer.linkSerial')
      : connected?.link === 'ble'
        ? t('printer.linkBle')
        : lastLink?.link === 'serial'
          ? t('printer.linkSerial')
          : lastLink?.link === 'ble'
            ? t('printer.linkBle')
            : '–';
  const unknownSerial = t('device.unknownSerial');
  const unnamedBle = t('device.unnamedBle');

  return (
    <div className="printer-panel">
      <div className="printer-row">
        <span className={pillClass}>
          <span className={linkState === 'connected' ? 'status-dot ok' : 'status-dot'} />
          {pillText}
        </span>
        {active && (
          <button
            type="button"
            className="btn ghost"
            disabled={disconnecting}
            onClick={() => void disconnect()}
          >
            {disconnecting ? t('printer.disconnecting') : t('printer.disconnect')}
          </button>
        )}
      </div>

      {connected && (
        <dl className="printer-meta">
          <div>
            <dt>{t('printer.printer')}</dt>
            <dd>{displayName ?? connected.address}</dd>
          </div>
          <div>
            <dt>{t('printer.connection')}</dt>
            <dd>{linkLabel}</dd>
          </div>
          {connected.serial_number && (
            <div>
              <dt>{t('printer.serialNumber')}</dt>
              <dd>{connected.serial_number}</dd>
            </div>
          )}
          <div>
            <dt>{t('printer.protocol')}</dt>
            <dd>{connected.protocol_version !== null ? `v${connected.protocol_version}` : '–'}</dd>
          </div>
          <div>
            <dt>{t('printer.maxSend')}</dt>
            <dd>{connected.max_send_size !== null ? `${connected.max_send_size} B` : '–'}</dd>
          </div>
        </dl>
      )}

      {connected?.message && <p className="hint">{connected.message}</p>}
      {linkState === 'reconnecting' && (
        <p className="hint">
          {t('printer.reconnectingAttempt', { attempt: reconnectAttempt || 1 })}
        </p>
      )}

      {desktop && (
        <div className="btn-row">
          <button
            type="button"
            className="btn ghost"
            disabled={!connected}
            title={connected ? undefined : t('device.notConnected')}
            onClick={() => setDeviceOpen(true)}
          >
            {t('device.open')}
          </button>
        </div>
      )}

      <DeviceSettingsModal
        open={deviceOpen}
        printer={printer}
        onClose={() => setDeviceOpen(false)}
      />

      {!desktop && <p className="hint">{t('printer.desktopOnly')}</p>}

      {desktop && (
        <>
          <div className="device-list-title">{t('printer.connection')}</div>
          <div className="seg" role="group" aria-label={t('printer.connection')}>
            <button
              type="button"
              className={connection === 'ble' ? 'active' : ''}
              aria-pressed={connection === 'ble'}
              onClick={() => setConnection('ble')}
            >
              {t('printer.linkBle')}
            </button>
            <button
              type="button"
              className={connection === 'serial' ? 'active' : ''}
              aria-pressed={connection === 'serial'}
              onClick={() => setConnection('serial')}
            >
              {t('printer.linkSerial')}
            </button>
          </div>
        </>
      )}

      {desktop && connection === 'ble' && (
        <>
          <div className="btn-row">
            <button type="button" className="btn" disabled={scanning} onClick={() => void scan()}>
              {scanning ? t('printer.scanning') : t('printer.scan')}
            </button>
          </div>

          {devices.length > 0 && (
            <>
              <div className="device-list-title">{t('printer.devices')}</div>
              <ul className="device-list">
                {devices.map((device) => {
                  const isConnected =
                    connected?.link === 'ble' && connected.address === device.address;
                  const meta = [
                    device.rssi !== null ? `${device.rssi} dBm` : null,
                    device.rssi === null ? t('printer.remembered') : null,
                  ]
                    .filter(Boolean)
                    .join(' · ');
                  return (
                    <li key={device.address} className="device-row">
                      <div className="device-info">
                        <span className="device-name">{formatBleDevice(device, unnamedBle)}</span>
                        {meta && <span className="device-meta">{meta}</span>}
                      </div>
                      <button
                        type="button"
                        className="small-btn"
                        disabled={busy || isConnected}
                        onClick={() => void connect(device.address, device.name)}
                      >
                        {connecting === device.address
                          ? t('printer.connecting')
                          : isConnected
                            ? t('printer.connected')
                            : t('printer.connect')}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </>
          )}

          {devices.length === 0 && !scanning && (
            <p className="hint">{t('printer.noDevices')}</p>
          )}
        </>
      )}

      {desktop && connection === 'serial' && (
        <>
          <div className="btn-row">
            <select
              aria-label={t('printer.serialPort')}
              value={port}
              disabled={portsLoading || serialDevices.length === 0}
              onChange={(event) => setSelectedPort(event.target.value)}
            >
              {serialDevices.length === 0 && (
                <option value="">{t('printer.noPortsOption')}</option>
              )}
              {serialDevices.map((device) => (
                <option key={device.port} value={device.port}>
                  {formatSerialDevice(device, { unknownSerial })}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="small-btn"
              disabled={portsLoading}
              onClick={() => void refreshPorts()}
            >
              {portsLoading ? t('printer.refreshing') : t('printer.refresh')}
            </button>
          </div>
          <div className="btn-row">
            <button
              type="button"
              className="btn"
              disabled={
                !port ||
                busy ||
                (connected?.link === 'serial' && connected.address === port)
              }
              onClick={() => void connectSerial(port)}
            >
              {serialConnecting ? t('printer.connecting') : t('printer.connect')}
            </button>
          </div>
          {serialDevices.length === 0 && !portsLoading && (
            <p className="hint">{t('printer.noPorts')}</p>
          )}
        </>
      )}

      {notice && (
        <p className="error-text">{t(notice.key, { error: notice.detail ?? '' })}</p>
      )}
    </div>
  );
}
