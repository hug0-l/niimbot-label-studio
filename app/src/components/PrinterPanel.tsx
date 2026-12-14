import { useState } from 'react';
import type { PrinterController } from '../hooks/usePrinter';
import { useT } from '../i18n';
import { DeviceSettingsModal } from './DeviceSettingsModal';

interface Props {
  printer: PrinterController;
}

/** BLE printer discovery / connection controls, shown in the Label tab. */
export function PrinterPanel({ printer }: Props) {
  const t = useT();
  const [deviceOpen, setDeviceOpen] = useState(false);
  const {
    desktop,
    devices,
    connected,
    scanning,
    connecting,
    disconnecting,
    notice,
    scan,
    connect,
    disconnect,
  } = printer;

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

      <div className="btn-row">
        <button
          type="button"
          className="btn"
          disabled={!desktop || scanning}
          onClick={() => void scan()}
        >
          {scanning ? t('printer.scanning') : t('printer.scan')}
        </button>
      </div>

      {desktop && devices.length > 0 && (
        <>
          <div className="device-list-title">{t('printer.devices')}</div>
          <ul className="device-list">
            {devices.map((device) => {
              const isConnected = connected?.address === device.address;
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

      {desktop && devices.length === 0 && !scanning && (
        <p className="hint">{t('printer.noDevices')}</p>
      )}

      {notice && (
        <p className="error-text">{t(notice.key, { error: notice.detail ?? '' })}</p>
      )}
    </div>
  );
}
