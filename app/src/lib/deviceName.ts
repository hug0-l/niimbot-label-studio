// Friendly device names, remembered links and reconnect timing shared by the
// printer hook and the printer panel. Pure functions so they can be unit
// tested without a desktop backend.

import { DEVICES } from '../deviceCatalog';
import type { PrinterDevice, PrinterInfo, SerialDeviceInfo } from './tauri';

/** How often the active link is checked with a heartbeat. */
export const HEARTBEAT_INTERVAL_MS = 5000;
/** localStorage key holding the last successfully used link. */
export const LAST_LINK_STORAGE_KEY = 'niimbot.lastLink';
/** localStorage key holding remembered BLE devices (name + address). */
export const REMEMBERED_BLE_STORAGE_KEY = 'niimbot.bleDevices';
/** Upper bound on remembered BLE devices. */
export const REMEMBERED_BLE_LIMIT = 12;

export interface NameFallbacks {
  /** Fallback for a serial port with no handshake result and no OS description. */
  unknownSerial: string;
  /** Fallback for a BLE device whose advertisement carries no name. */
  unnamedBle: string;
}

export type LastLink =
  | { link: 'serial'; port: string }
  | { link: 'ble'; address: string };

/** "D11_Pro" -> "D11 Pro" (display form of a catalog model name). */
export function prettyModelName(name: string): string {
  return name.replace(/_/g, ' ').trim();
}

/** Human model name for a hardware code (PrinterInfo 0x08), e.g. 531 -> "D11 Pro". */
export function modelLabelForHardwareCode(code: number): string | null {
  const spec = DEVICES.find((device) => device.hardwareCodes.includes(code));
  if (!spec || !spec.name) return null;
  return prettyModelName(spec.name) || null;
}

/** Trim an OS description and drop a trailing "(COM11)" / "(port)" suffix. */
function cleanOsDescription(description: string | null, port: string): string | null {
  if (!description) return null;
  let text = description.trim();
  const portSuffix = `(${port})`;
  if (text.toLowerCase().endsWith(portSuffix.toLowerCase())) {
    text = text.slice(0, -portSuffix.length).trimEnd();
  }
  // Platform descriptions sometimes carry another device parenthetical.
  text = text.replace(/\s*\([A-Za-z][^()]*\)\s*$/, '').trim();
  return text.length > 0 ? text : null;
}

/**
 * Friendly name for a serial port:
 * 1. NIIMBOT handshake result: `NIIMBOT D11 Pro (COM11)`
 * 2. OS description: `<description> (COM11)`
 * 3. `unknown device (COM10)` (localized through `fallbacks.unknownSerial`)
 */
export function formatSerialDevice(
  device: SerialDeviceInfo,
  fallbacks: Partial<NameFallbacks> = {},
): string {
  const unknown = fallbacks.unknownSerial ?? 'unknown device';
  if (device.niimbot_model !== null && device.niimbot_model !== undefined) {
    const model = modelLabelForHardwareCode(device.niimbot_model);
    return `NIIMBOT ${model ?? 'printer'} (${device.port})`;
  }
  const description =
    cleanOsDescription(device.description, device.port) ??
    cleanOsDescription(
      [device.manufacturer, device.product].filter(Boolean).join(' '),
      device.port,
    );
  if (description) return `${description} (${device.port})`;
  return `${unknown} (${device.port})`;
}

/** Friendly name for a BLE scan result: `name (address)` with an unnamed fallback. */
export function formatBleDevice(
  device: Pick<PrinterDevice, 'name' | 'address'>,
  unnamed = 'Unnamed device',
): string {
  const name = (device.name ?? '').trim();
  if (!name || name.toLowerCase() === device.address.toLowerCase()) {
    return `${unnamed} (${device.address})`;
  }
  return `${name} (${device.address})`;
}

/** Resolved name of the connected printer, always with its technical id in brackets. */
export function formatConnectedLabel(
  info: PrinterInfo,
  serialDevices: SerialDeviceInfo[],
  rememberedBle: PrinterDevice[],
  fallbacks: Partial<NameFallbacks> = {},
): string {
  if (info.link === 'serial') {
    const found = serialDevices.find((device) => device.port === info.address);
    const device: SerialDeviceInfo = found
      ? {
          ...found,
          niimbot_model: info.model ?? found.niimbot_model,
          niimbot_serial: info.serial_number ?? found.niimbot_serial,
        }
      : {
          port: info.address,
          kind: 'unknown',
          description: null,
          vid: null,
          pid: null,
          manufacturer: null,
          product: null,
          niimbot_model: info.model,
          niimbot_serial: info.serial_number,
        };
    return formatSerialDevice(device, fallbacks);
  }

  const address = info.address.toLowerCase();
  const remembered = rememberedBle.find(
    (device) => device.address.toLowerCase() === address,
  );
  const modelName =
    info.model !== null && info.model !== undefined
      ? (modelLabelForHardwareCode(info.model) ?? 'printer')
      : null;
  const name = info.name ?? remembered?.name ?? (modelName ? `NIIMBOT ${modelName}` : null);
  return formatBleDevice(
    { address: info.address, name },
    fallbacks.unnamedBle ?? 'Unnamed device',
  );
}

/** Friendly label for the remembered last link (used before/without a connection). */
export function formatLastLinkLabel(
  link: LastLink,
  serialDevices: SerialDeviceInfo[],
  rememberedBle: PrinterDevice[],
  fallbacks: Partial<NameFallbacks> = {},
): string {
  if (link.link === 'serial') {
    const found = serialDevices.find((device) => device.port === link.port);
    if (found) return formatSerialDevice(found, fallbacks);
    return `${fallbacks.unknownSerial ?? 'unknown device'} (${link.port})`;
  }
  const address = link.address.toLowerCase();
  const remembered = rememberedBle.find(
    (device) => device.address.toLowerCase() === address,
  );
  return formatBleDevice(
    { address: link.address, name: remembered?.name ?? null },
    fallbacks.unnamedBle ?? 'Unnamed device',
  );
}

/** Parse a persisted last link; malformed input yields null. */
export function parseLastLink(raw: string | null): LastLink | null {
  if (!raw) return null;
  try {
    const data = JSON.parse(raw) as Record<string, unknown> | null;
    if (!data || typeof data !== 'object') return null;
    if (data.link === 'serial' && typeof data.port === 'string' && data.port.trim()) {
      return { link: 'serial', port: data.port.trim() };
    }
    if (data.link === 'ble' && typeof data.address === 'string' && data.address.trim()) {
      return { link: 'ble', address: data.address.trim() };
    }
  } catch {
    // Corrupt storage: fall through to null.
  }
  return null;
}

export function serializeLastLink(link: LastLink): string {
  return JSON.stringify(link);
}

/** Parse remembered BLE devices; ignores malformed entries and duplicates. */
export function parseRememberedBle(raw: string | null): PrinterDevice[] {
  if (!raw) return [];
  try {
    const data: unknown = JSON.parse(raw);
    if (!Array.isArray(data)) return [];
    const out: PrinterDevice[] = [];
    const seen = new Set<string>();
    for (const item of data) {
      if (!item || typeof item !== 'object') continue;
      const o = item as Record<string, unknown>;
      const address = typeof o.address === 'string' ? o.address.trim() : '';
      if (!address) continue;
      const key = address.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      const name = typeof o.name === 'string' && o.name.trim() ? o.name.trim() : null;
      out.push({ address, name, rssi: null });
      if (out.length >= REMEMBERED_BLE_LIMIT) break;
    }
    return out;
  } catch {
    return [];
  }
}

export function serializeRememberedBle(devices: PrinterDevice[]): string {
  return JSON.stringify(
    devices
      .slice(0, REMEMBERED_BLE_LIMIT)
      .map((device) => ({ address: device.address, name: device.name })),
  );
}

/**
 * Combine fresh scan results with remembered devices: fresh results first,
 * remembered devices that were not seen after them (up to `limit`). A fresh
 * entry without a name borrows the remembered name for the same address.
 */
export function mergeBleDevices(
  incoming: PrinterDevice[],
  remembered: PrinterDevice[],
  limit: number = REMEMBERED_BLE_LIMIT,
): PrinterDevice[] {
  const out: PrinterDevice[] = [];
  const seen = new Set<string>();
  for (const device of incoming) {
    if (out.length >= limit) return out;
    const key = device.address.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const previous = remembered.find((entry) => entry.address.toLowerCase() === key);
    out.push({
      address: device.address,
      name: device.name ?? previous?.name ?? null,
      rssi: device.rssi,
    });
  }
  for (const device of remembered) {
    if (out.length >= limit) return out;
    const key = device.address.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ address: device.address, name: device.name, rssi: null });
  }
  return out;
}

/** Delay before reconnect attempt `attempt` (1-based): 1 s, 2 s, 4 s, ... capped at 30 s. */
export function reconnectDelayMs(
  attempt: number,
  baseMs = 1000,
  maxMs = 30000,
): number {
  if (!Number.isFinite(attempt) || attempt < 1) return baseMs;
  return Math.min(maxMs, baseMs * 2 ** (attempt - 1));
}
