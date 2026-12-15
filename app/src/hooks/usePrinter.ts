import { useCallback, useEffect, useState } from 'react';
import type { PrinterDevice, PrinterInfo } from '../lib/tauri';
import {
  connectPrinter,
  connectSerialPrinter,
  disconnectPrinter,
  isTauri,
  listSerialPorts,
  printerStatus,
  scanPrinters,
} from '../lib/tauri';

/** Error to render through i18n: `key` is a message key, `detail` the backend text. */
export interface PrinterNotice {
  key: string;
  detail?: string;
}

export interface PrinterController {
  desktop: boolean;
  devices: PrinterDevice[];
  connected: PrinterInfo | null;
  scanning: boolean;
  connecting: string | null;
  disconnecting: boolean;
  notice: PrinterNotice | null;
  /** Serial ports reported by the backend. */
  ports: string[];
  portsLoading: boolean;
  /** Port currently being connected, if any. */
  serialConnecting: string | null;
  scan: () => Promise<void>;
  connect: (address: string) => Promise<void>;
  connectSerial: (port: string) => Promise<void>;
  refreshPorts: () => Promise<void>;
  disconnect: () => Promise<void>;
}

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** Printer connection state (BLE or serial) shared by the toolbar chip and the Printer panel. */
export function usePrinter(): PrinterController {
  const desktop = isTauri();
  const [devices, setDevices] = useState<PrinterDevice[]>([]);
  const [connected, setConnected] = useState<PrinterInfo | null>(null);
  const [scanning, setScanning] = useState(false);
  const [connecting, setConnecting] = useState<string | null>(null);
  const [disconnecting, setDisconnecting] = useState(false);
  const [notice, setNotice] = useState<PrinterNotice | null>(null);
  const [ports, setPorts] = useState<string[]>([]);
  const [portsLoading, setPortsLoading] = useState(false);
  const [serialConnecting, setSerialConnecting] = useState<string | null>(null);

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    // A missing command or absent printer is not an error worth banner-ing on load.
    printerStatus()
      .then((info) => {
        if (!cancelled) setConnected(info);
      })
      .catch(() => {
        // Keep the "not connected" state; explicit actions surface errors.
      });
    // Ports can change while the app runs (pairing a printer creates a COM port);
    // load once here, the panel offers a Refresh button for later changes.
    listSerialPorts()
      .then((found) => {
        if (!cancelled) setPorts(found);
      })
      .catch(() => {
        // Same as above: the Refresh button reports real failures.
      });
    return () => {
      cancelled = true;
    };
  }, [desktop]);

  const scan = useCallback(async () => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setScanning(true);
    setNotice(null);
    try {
      setDevices(await scanPrinters());
    } catch (err) {
      setNotice({ key: 'printer.scanFailed', detail: errorText(err) });
    } finally {
      setScanning(false);
    }
  }, [desktop]);

  const connect = useCallback(async (address: string) => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setConnecting(address);
    setNotice(null);
    try {
      setConnected(await connectPrinter(address));
    } catch (err) {
      setNotice({ key: 'printer.connectFailed', detail: errorText(err) });
    } finally {
      setConnecting(null);
    }
  }, [desktop]);

  const connectSerial = useCallback(async (port: string) => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setSerialConnecting(port);
    setNotice(null);
    try {
      setConnected(await connectSerialPrinter(port));
    } catch (err) {
      setNotice({ key: 'printer.serialConnectFailed', detail: errorText(err) });
    } finally {
      setSerialConnecting(null);
    }
  }, [desktop]);

  const refreshPorts = useCallback(async () => {
    if (!desktop) {
      setNotice({ key: 'printer.desktopOnly' });
      return;
    }
    setPortsLoading(true);
    setNotice(null);
    try {
      setPorts(await listSerialPorts());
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
    setDisconnecting(true);
    setNotice(null);
    try {
      await disconnectPrinter();
      setConnected(null);
    } catch (err) {
      setNotice({ key: 'printer.disconnectFailed', detail: errorText(err) });
    } finally {
      setDisconnecting(false);
    }
  }, [desktop]);

  return {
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
  };
}
