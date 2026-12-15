import { useState } from 'react';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { DeviceSettingsModal } from './DeviceSettingsModal';

interface Props {
  printer: PrinterController;
}

type ConnectionKind = 'ble' | 'serial';

/**
 * Printer discovery / connection controls, shown in the Label tab.
 *
 * Two links are offered on the desktop: Bluetooth LE (scan + pick a device)
 * and classic serial (pick a COM port). Both share the connected status and
 * the Disconnect button.
 */
export function PrinterPanel({ printer }: Props) {
  const t = useT();
  const [deviceOpen, setDeviceOpen] = useState(false);
  const [connection, setConnection] = useState<ConnectionKind>('ble');
  const [selectedPort, setSelectedPort] = useState('');
  const {
    desktop,
    devices,
    connected,
    scanning,
    connecting,
    disconnecting,
    notice,
    ports,
    portsLoading,
    serialConnecting,
    scan,
    connect,
    connectSerial,
    refreshPorts,
    disconnect,
  } = printer;

  // Keep the dropdown valid when ports appear or disappear after a refresh.
  const port = ports.includes(selectedPort) ? selectedPort : ports[0] || '';
  const linkLabel =
    connected?.link === 'serial'
      ? t('printer.linkSerial')
      : connected?.link === 'ble'
        ? t('printer.linkBle')
        : '–';

  return (
    <div className="printer-panel">
      <div className="printer-row">
        <span className={connected ? 'status-pill ok' : 'status-pill'}>
          <span className={connected ? 'status-dot ok' : 'status-dot'} />
          {connected ? t('printer.connected') : t('printer.notConnected')}
        </span>
        {connected && (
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
            <dt>{t('printer.connection')}</dt>
            <dd>{linkLabel}</dd>
          </div>
          <div>
            <dt>{t('printer.address')}</dt>
            <dd>{connected.address}</dd>
          </div>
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
                  return (
                    <li key={device.address} className="device-row">
                      <div className="device-info">
                        <span className="device-name">{device.name ?? device.address}</span>
                        <span className="device-meta">
                          {device.address}
                          {device.rssi !== null ? ` · ${device.rssi} dBm` : ''}
                        </span>
                      </div>
                      <button
                        type="button"
                        className="small-btn"
                        disabled={connecting !== null || isConnected}
                        onClick={() => void connect(device.address)}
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
              disabled={portsLoading || ports.length === 0}
              onChange={(event) => setSelectedPort(event.target.value)}
            >
              {ports.length === 0 && <option value="">{t('printer.noPortsOption')}</option>}
              {ports.map((name) => (
                <option key={name} value={name}>
                  {name}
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
                serialConnecting !== null ||
                (connected?.link === 'serial' && connected.address === port)
              }
              onClick={() => void connectSerial(port)}
            >
              {serialConnecting ? t('printer.connecting') : t('printer.connect')}
            </button>
          </div>
          {ports.length === 0 && !portsLoading && (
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
