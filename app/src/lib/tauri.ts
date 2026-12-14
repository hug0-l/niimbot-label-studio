export interface BackendStatus {
  inTauri: boolean;
  printLabel: (json: string) => Promise<string>;
}

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Thrown by printer commands when the frontend runs in a plain browser. */
export class DesktopOnlyError extends Error {
  constructor() {
    super('desktop app only');
    this.name = 'DesktopOnlyError';
  }
}

async function invokeCommand<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) throw new DesktopOnlyError();
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, args);
}

/**
 * Ask the Tauri shell to print a label JSON document.
 * Rendering to the printer is not wired yet, so the Rust side reports the
 * connection state instead of printing. In a plain browser there is no shell.
 */
export async function printLabel(json: string): Promise<string> {
  if (!isTauri()) return 'not connected (browser preview)';
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<string>('print_label', { json });
}

/** A printer advertisement from `scan_printers` (Rust `PrinterDevice`). */
export interface PrinterDevice {
  address: string;
  name: string | null;
  rssi: number | null;
}

/** Snapshot returned by `connect_printer` / `printer_status` (Rust `PrinterStatus`). */
export interface PrinterInfo {
  address: string;
  name: string | null;
  protocol_version: number | null;
  max_send_size: number | null;
  message: string;
}

function normalizeDevice(raw: unknown): PrinterDevice | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const address = String(o.address ?? '');
  if (!address) return null;
  const rssi = Number(o.rssi);
  return {
    address,
    name: typeof o.name === 'string' && o.name ? o.name : null,
    rssi: Number.isFinite(rssi) ? rssi : null,
  };
}

function normalizePrinter(raw: unknown): PrinterInfo | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const address = String(o.address ?? '');
  if (!address) return null;
  const protocol = Number(o.protocol_version);
  const maxSend = Number(o.max_send_size);
  return {
    address,
    name: typeof o.name === 'string' && o.name ? o.name : null,
    protocol_version: Number.isFinite(protocol) ? protocol : null,
    max_send_size: Number.isFinite(maxSend) ? maxSend : null,
    message: String(o.message ?? ''),
  };
}

/** Scan for nearby NIIMBOT printers over BLE. */
export async function scanPrinters(): Promise<PrinterDevice[]> {
  const raw = await invokeCommand<unknown>('scan_printers');
  if (!Array.isArray(raw)) return [];
  return raw
    .map(normalizeDevice)
    .filter((device): device is PrinterDevice => device !== null);
}

/** Connect, handshake and read the printer limits. */
export async function connectPrinter(address: string): Promise<PrinterInfo> {
  const raw = await invokeCommand<unknown>('connect_printer', { address });
  const info = normalizePrinter(raw);
  if (!info) throw new Error('Unexpected response from connect_printer');
  return info;
}

/** Close the current connection; resolves with the backend's message. */
export async function disconnectPrinter(): Promise<string> {
  return invokeCommand<string>('disconnect_printer');
}

/** Cached status (refreshed from the printer when it answers), or null. */
export async function printerStatus(): Promise<PrinterInfo | null> {
  const raw = await invokeCommand<unknown>('printer_status');
  return normalizePrinter(raw);
}
