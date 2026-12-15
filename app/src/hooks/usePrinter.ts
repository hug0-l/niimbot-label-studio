import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useT } from '../i18n';
import type { PrinterDevice, PrinterInfo, SerialDeviceInfo } from '../lib/tauri';
import {
  connectPrinter,
  connectSerialPrinter,
  disconnectPrinter,
  isTauri,
  listSerialDevices,
  listSerialPorts,
  printerHeartbeat,
  printerStatus,
  scanPrinters,
} from '../lib/tauri';
import {
  HEARTBEAT_INTERVAL_MS,
  LAST_LINK_STORAGE_KEY,
  REMEMBERED_BLE_STORAGE_KEY,
  formatConnectedLabel,
  formatSerialDevice,
  mergeBleDevices,
  parseLastLink,
  parseRememberedBle,
  reconnectDelayMs,
  serializeLastLink,
  serializeRememberedBle,
  type LastLink,
} from '../lib/deviceName';

/** Error to render through i18n: `key` is a message key, `detail` the backend text. */
export interface PrinterNotice {
  key: string;
  detail?: string;
}

/** High-level state of the active link, shown in the panel, toolbar and footer. */
export type LinkState =
  | 'disconnected'
  | 'connecting'
  | 'connected'
  | 'reconnecting';

export interface PrinterController {
  desktop: boolean;
  /** BLE scan results plus remembered devices (fresh results first). */
  devices: PrinterDevice[];
  connected: PrinterInfo | null;
  /** Resolved friendly name of the connected printer, with the id in brackets. */
  displayName: string | null;
  linkState: LinkState;
  /** Current auto-reconnect attempt (1-based), 0 when not reconnecting. */
  reconnectAttempt: number;
  /** Last link that connected successfully (persisted across restarts). */
  lastLink: LastLink | null;
  scanning: boolean;
  connecting: string | null;
  disconnecting: boolean;
  notice: PrinterNotice | null;
  /** Serial ports with OS description and NIIMBOT handshake results. */
  serialDevices: SerialDeviceInfo[];
  portsLoading: boolean;
  /** Port currently being connected, if any. */
  serialConnecting: string | null;
  scan: () => Promise<void>;
  connect: (address: string, name?: string | null) => Promise<void>;
  connectSerial: (port: string) => Promise<void>;
  refreshPorts: () => Promise<void>;
  disconnect: () => Promise<void>;
}

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function readStorage(key: string): string | null {
  try {
    return typeof window !== 'undefined' ? window.localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string): void {
  try {
    if (typeof window !== 'undefined') window.localStorage.setItem(key, value);
  } catch {
    // Private mode / quota: remembering is a convenience, never an error.
  }
}

function linkFromInfo(info: PrinterInfo): LastLink | null {
  if (info.link === 'serial') return { link: 'serial', port: info.address };
  if (info.link === 'ble') return { link: 'ble', address: info.address };
  return null;
}

/** Serial devices from the detailed command, falling back to plain port names. */
async function loadSerialDevices(): Promise<SerialDeviceInfo[]> {
  try {
    return await listSerialDevices();
  } catch {
    const ports = await listSerialPorts();
    return ports.map((port) => ({
      port,
      kind: 'unknown',
      description: null,
      vid: null,
      pid: null,
      manufacturer: null,
      product: null,
      niimbot_model: null,
      niimbot_serial: null,
    }));
  }
}

/** Printer connection state (BLE or serial) shared by the toolbar chip and the Printer panel. */
export function usePrinter(): PrinterController {
  const t = useT();
  const desktop = isTauri();
  const [devices, setDevices] = useState<PrinterDevice[]>(() =>
    parseRememberedBle(readStorage(REMEMBERED_BLE_STORAGE_KEY)),
  );
  const [connected, setConnected] = useState<PrinterInfo | null>(null);
  const [linkState, setLinkState] = useState<LinkState>('disconnected');
  const [reconnectAttempt, setReconnectAttempt] = useState(0);
  const [lastLink, setLastLink] = useState<LastLink | null>(() =>
    parseLastLink(readStorage(LAST_LINK_STORAGE_KEY)),
  );
  const [scanning, setScanning] = useState(false);
  const [connecting, setConnecting] = useState<string | null>(null);
  const [disconnecting, setDisconnecting] = useState(false);
  const [notice, setNotice] = useState<PrinterNotice | null>(null);
  const [serialDevices, setSerialDevices] = useState<SerialDeviceInfo[]>([]);
  const [portsLoading, setPortsLoading] = useState(false);
  const [serialConnecting, setSerialConnecting] = useState<string | null>(null);

  const lastLinkRef = useRef<LastLink | null>(lastLink);
  const devicesRef = useRef<PrinterDevice[]>(devices);
  /** Bumped whenever the user acts on the link; stale reconnect loops stop. */
  const reconnectGen = useRef(0);
  const reconnectTimer = useRef<number | null>(null);

  useEffect(() => {
    devicesRef.current = devices;
  }, [devices]);

  const rememberLink = useCallback((link: LastLink) => {
    lastLinkRef.current = link;
    setLastLink(link);
    writeStorage(LAST_LINK_STORAGE_KEY, serializeLastLink(link));
  }, []);

  const cancelReconnect = useCallback(() => {
    reconnectGen.current += 1;
    if (reconnectTimer.current !== null) {
      window.clearTimeout(reconnectTimer.current);
      reconnectTimer.current = null;
    }
    setReconnectAttempt(0);
  }, []);

  /** Auto-reconnect with exponential backoff until it succeeds or is cancelled. */
  const startReconnect = useCallback((link: LastLink) => {
    cancelReconnect();
    const gen = reconnectGen.current;
    setNotice(null);
    let attempt = 0;
    const step = async () => {
      if (reconnectGen.current !== gen) return;
      attempt += 1;
      setReconnectAttempt(attempt);
      try {
        const info =
          link.link === 'serial'
            ? await connectSerialPrinter(link.port)
            : await connectPrinter(link.address);
        if (reconnectGen.current !== gen) {
          // A manual action superseded this attempt: close the extra link.
          void disconnectPrinter().catch(() => undefined);
          return;
        }
        setConnected(info);
        setLinkState('connected');
        setReconnectAttempt(0);
        setNotice(null);
      } catch {
        if (reconnectGen.current !== gen) return;
        const delay = reconnectDelayMs(attempt);
        reconnectTimer.current = window.setTimeout(() => void step(), delay);
      }
    };
    void step();
  }, [cancelReconnect]);

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    // A missing command or absent printer is not an error worth banner-ing on load.
    printerStatus()
      .then((info) => {
        if (cancelled || !info) return;
        setConnected(info);
        setLinkState('connected');
        const link = linkFromInfo(info);
        if (link) rememberLink(link);
      })
      .catch(() => {
        // Keep the "not connected" state; explicit actions surface errors.
      });
    // Ports can change while the app runs (pairing a printer creates a COM port);
    // load once here, the panel offers a Refresh button for later changes.
    loadSerialDevices()
      .then((found) => {
        if (!cancelled) setSerialDevices(found);
      })
      .catch(() => {
        // Same as above: the Refresh button reports real failures.
      });
    return () => {
      cancelled = true;
    };
  }, [desktop, rememberLink]);

  // Stop any reconnect loop and pending timer on unmount.
  useEffect(
    () => () => {
      reconnectGen.current += 1;
      if (reconnectTimer.current !== null) window.clearTimeout(reconnectTimer.current);
    },
    [],
  );

  // Heartbeat keep-alive: a silent printer triggers auto-reconnect with backoff.
  useEffect(() => {
    if (!desktop || !connected) return;
    let cancelled = false;
    let busy = false;
    const timer = window.setInterval(() => {
      if (busy || cancelled) return;
      busy = true;
      printerHeartbeat()
        .catch(() => {
          if (cancelled) return;
          const link = lastLinkRef.current ?? linkFromInfo(connected);
          setConnected(null);
          setLinkState('reconnecting');
          setNotice({ key: 'printer.linkLost' });
          if (link) {
            startReconnect(link);
          } else {
            setLinkState('disconnected');
          }
        })
        .finally(() => {
          busy = false;
        });
    }, HEARTBEAT_INTERVAL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [desktop, connected, startReconnect]);

  const scan = useCallback(async () => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setScanning(true);
    setNotice(null);
    try {
      const found = await scanPrinters();
      const merged = mergeBleDevices(found, devicesRef.current);
      setDevices(merged);
      writeStorage(REMEMBERED_BLE_STORAGE_KEY, serializeRememberedBle(merged));
    } catch (err) {
      setNotice({ key: 'printer.scanFailed', detail: errorText(err) });
    } finally {
      setScanning(false);
    }
  }, [desktop]);

  const connect = useCallback(
    async (address: string, name?: string | null) => {
      if (!desktop) {
        setNotice({ key: 'printer.desktopOnly' });
        return;
      }
      cancelReconnect();
      setConnecting(address);
      setLinkState('connecting');
      setNotice(null);
      try {
        const info = await connectPrinter(address);
        setConnected(info);
        setLinkState('connected');
        rememberLink({ link: 'ble', address: info.address });
        // Keep the advertised name with the remembered device for the next start.
        const merged = mergeBleDevices(
          [{ address: info.address, name: info.name ?? name ?? null, rssi: null }],
          devicesRef.current,
        );
        setDevices(merged);
        writeStorage(REMEMBERED_BLE_STORAGE_KEY, serializeRememberedBle(merged));
      } catch (err) {
        setLinkState('disconnected');
        setNotice({ key: 'printer.connectFailed', detail: errorText(err) });
      } finally {
        setConnecting(null);
      }
    },
    [desktop, cancelReconnect, rememberLink],
  );

  const connectSerial = useCallback(
    async (port: string) => {
      if (!desktop) {
        setNotice({ key: 'printer.desktopOnly' });
        return;
      }
      cancelReconnect();
      setSerialConnecting(port);
      setLinkState('connecting');
      setNotice(null);
      try {
        const info = await connectSerialPrinter(port);
        setConnected(info);
        setLinkState('connected');
        rememberLink({ link: 'serial', port: info.address });
        // Refresh the port's handshake fields (model/serial) now that we know them.
        setSerialDevices((current) =>
          current.map((device) =>
            device.port === info.address
              ? {
                  ...device,
                  niimbot_model: info.model ?? device.niimbot_model,
                  niimbot_serial: info.serial_number ?? device.niimbot_serial,
                }
              : device,
          ),
        );
      } catch (err) {
        setLinkState('disconnected');
        setNotice({ key: 'printer.serialConnectFailed', detail: errorText(err) });
      } finally {
        setSerialConnecting(null);
      }
    },
    [desktop, cancelReconnect, rememberLink],
  );

  const refreshPorts = useCallback(async () => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setPortsLoading(true);
    setNotice(null);
    try {
      setSerialDevices(await loadSerialDevices());
    } catch (err) {
      setNotice({ key: 'printer.portsFailed', detail: errorText(err) });
    } finally {
      setPortsLoading(false);
    }
  }, [desktop]);

  const disconnect = useCallback(async () => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    cancelReconnect();
    setDisconnecting(true);
    setNotice(null);
    try {
      await disconnectPrinter();
      setConnected(null);
      setLinkState('disconnected');
    } catch (err) {
      setNotice({ key: 'printer.disconnectFailed', detail: errorText(err) });
    } finally {
      setDisconnecting(false);
    }
  }, [desktop, cancelReconnect]);

  const displayName = useMemo(() => {
    if (!connected) return null;
    return formatConnectedLabel(connected, serialDevices, devices, {
      unknownSerial: t('device.unknownSerial'),
      unnamedBle: t('device.unnamedBle'),
    });
  }, [connected, serialDevices, devices, t]);

  return {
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
  };
}

/** Friendly label for a serial device (helper for the panel). */
export function serialDeviceLabel(device: SerialDeviceInfo, unknownSerial: string): string {
  return formatSerialDevice(device, { unknownSerial });
}
