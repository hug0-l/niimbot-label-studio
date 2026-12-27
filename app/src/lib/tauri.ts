export interface BackendStatus {
  inTauri: boolean;
  printLabel: (json: string, gray?: boolean) => Promise<string>;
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
 * In a plain browser there is no shell. `gray` selects the 16-level
 * grayscale path (0x8d rows); `consolePort` is the D11 Pro USB-CDC debug
 * console port (e.g. `COM5`) — when set, the `#20001` RFID unlock line is
 * sent before the job (both on the 1-bit and the grayscale path).
 */
export async function printLabel(
  json: string,
  gray = false,
  consolePort?: string | null,
): Promise<string> {
  if (!isTauri()) return 'not connected (browser preview)';
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<string>('print_label', {
    json,
    gray,
    ...(consolePort ? { consolePort } : {}),
  });
}

/** Identity + `#20001` line built from the connected printer (Rust `ConsoleUnlockPlan`). */
export interface ConsoleUnlockPlan {
  /** Full line without CRLF, e.g. `#20001 V04.01,D11_Pro-IB27010469*`. */
  line: string;
  /** Device name `<model prefix><serial>`. */
  name: string;
  /** Hardware version `[major, minor]` (D11 Pro: `[4, 1]` → `V04.01`). */
  hardware_version: [number, number];
  /** Model prefix from the console table (`D11_Pro-`, ...), when present. */
  model_prefix: string | null;
}

/** Reply of the USB-CDC console to the `#20001` unlock line (Rust `ConsoleUnlockResult`). */
export interface ConsoleUnlockResult {
  /** Line that was sent. */
  line: string;
  /** Reply line, e.g. `#20001:1*38#`. */
  reply: string;
  /** True when the reply was `#20001:1` with a valid checksum. */
  accepted: boolean;
}

function normalizeUnlockPlan(raw: unknown): ConsoleUnlockPlan {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const hw = Array.isArray(o.hardware_version) ? o.hardware_version : [];
  return {
    line: String(o.line ?? ''),
    name: String(o.name ?? ''),
    hardware_version: [Number(hw[0]) || 0, Number(hw[1]) || 0],
    model_prefix: optionalString(o.model_prefix),
  };
}

function normalizeUnlockResult(raw: unknown): ConsoleUnlockResult {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  return {
    line: String(o.line ?? ''),
    reply: String(o.reply ?? ''),
    accepted: o.accepted === true,
  };
}

/** Dry run: build the `#20001` unlock line for the connected printer. */
export async function consoleUnlockLine(): Promise<ConsoleUnlockPlan> {
  const raw = await invokeCommand<unknown>('console_unlock_line');
  return normalizeUnlockPlan(raw);
}

/**
 * Send the `#20001` RFID unlock line to the USB-CDC console port now.
 * Needs the D11 Pro USB-CDC console port (USB VID:PID 3513:0001, e.g. COM5);
 * the flag is cleared at PrintEnd and on power-off, so it is re-sent before
 * every print job when a console port is configured.
 */
export async function unlockRfid(consolePort: string): Promise<ConsoleUnlockResult> {
  const raw = await invokeCommand<unknown>('unlock_rfid', { consolePort });
  return normalizeUnlockResult(raw);
}

/** One PDF page rasterized by the desktop backend (Rust `PdfPageImage`). */
export interface PdfPageImage {
  /** `data:image/png;base64,...`. */
  data_url: string;
  /** Zero-based page index that was rendered. */
  page_index: number;
  /** Total pages in the PDF (0 when unknown). */
  page_count: number;
  width_px: number;
  height_px: number;
}

/** Rasterize one page of a local PDF file (`page` is zero-based). */
export async function rasterizePdfPage(path: string, page?: number): Promise<PdfPageImage> {
  const raw = await invokeCommand<Record<string, unknown>>('rasterize_pdf_page', {
    path,
    ...(typeof page === 'number' ? { page } : {}),
  });
  return {
    data_url: String(raw.data_url ?? ''),
    page_index: Number(raw.page_index) || 0,
    page_count: Number(raw.page_count) || 0,
    width_px: Number(raw.width_px) || 0,
    height_px: Number(raw.height_px) || 0,
  };
}

/** Key-function readout from the printer (Rust `KeyFunctionInfo`). */
export interface KeyFunctionInfo {
  /** Raw response payload as lowercase hex (D11 Pro: `0100`). */
  raw: string;
  /** First payload byte: key id (1 on the D11 Pro). */
  key: number;
  /** Second payload byte: function value (0 on the D11 Pro). */
  function: number;
}

/** Read the printer's key-function setting (0x09 -> 0x0A; read-only). */
export async function readKeyFunction(): Promise<KeyFunctionInfo> {
  const raw = await invokeCommand<Record<string, unknown>>('read_key_function');
  return {
    raw: String(raw.raw ?? ''),
    key: Number(raw.key) || 0,
    function: Number(raw.function) || 0,
  };
}

/** One paper-roll record from the printer's printing history. */
export interface PrintingHistoryRecord {
  /** Paper RFID UUID (16 hex digits). */
  uuid: string;
  /** Roll capacity (same units as RfidInfo capacity). */
  capacity: number;
  /** Consumed labels (same units as RfidInfo used). */
  used: number;
}

/** Read the printer's per-roll printing history (0x52 -> 0x62/0x63). */
export async function readPrintingHistory(): Promise<PrintingHistoryRecord[]> {
  const raw = await invokeCommand<unknown>('read_printing_history');
  if (!Array.isArray(raw)) return [];
  return raw.map((entry) => {
    const o = (entry ?? {}) as Record<string, unknown>;
    return {
      uuid: String(o.uuid ?? ''),
      capacity: Math.max(0, Math.round(Number(o.capacity) || 0)),
      used: Math.max(0, Math.round(Number(o.used) || 0)),
    };
  });
}

/** Print several label documents, optionally `copies` times each.
 *
 * `consolePort` (D11 Pro USB-CDC console, e.g. `COM5`) makes the backend
 * re-send the `#20001` RFID unlock line before every printed copy.
 */
export async function printBatch(
  labels: string[],
  copies?: number,
  consolePort?: string | null,
): Promise<string[]> {
  const raw = await invokeCommand<unknown>('print_batch', {
    labels,
    ...(copies && copies > 1 ? { copies } : {}),
    ...(consolePort ? { consolePort } : {}),
  });
  return Array.isArray(raw) ? raw.map((entry) => String(entry)) : [];
}

/** A table read from CSV/TSV/XLSX by the Rust backend. */
export interface TableData {
  headers: string[];
  rows: string[][];
}

function normalizeTable(raw: unknown): TableData {
  if (!raw || typeof raw !== 'object') throw new Error('Unexpected response from read_table');
  const o = raw as Record<string, unknown>;
  const headers = Array.isArray(o.headers) ? o.headers.map((h) => String(h ?? '')) : [];
  const rows = Array.isArray(o.rows)
    ? o.rows.map((row) =>
        Array.isArray(row) ? row.map((cell) => String(cell ?? '')) : [],
      )
    : [];
  return { headers, rows };
}

/** Read a CSV/TSV/XLSX table through the desktop backend. */
export async function readTable(path: string): Promise<TableData> {
  const raw = await invokeCommand<unknown>('read_table', { path });
  return normalizeTable(raw);
}

/** A printer advertisement from `scan_printers` (Rust `PrinterDevice`). */
export interface PrinterDevice {
  address: string;
  name: string | null;
  rssi: number | null;
}

/** Which physical link the printer session runs over. */
export type PrinterLink = 'ble' | 'serial';

/** Snapshot returned by `connect_printer` / `connect_serial` / `printer_status`
 * (Rust `PrinterStatus`). */
export interface PrinterInfo {
  address: string;
  name: string | null;
  protocol_version: number | null;
  max_send_size: number | null;
  message: string;
  link: PrinterLink | null;
  /** Hardware model code from PrinterInfo 0x08 (e.g. 531 = D11 Pro). */
  model: number | null;
  /** Serial number from PrinterInfo 0x0b, when reported. */
  serial_number: string | null;
  /** Whether the printer advertises 16-level grayscale (0xAF field 0x20). */
  gray_supported: boolean | null;
}

/** One serial port with its OS description and NIIMBOT handshake result
 * (Rust `SerialDeviceInfo`, from `list_serial_devices`). */
export interface SerialDeviceInfo {
  port: string;
  /** `usb`, `bluetooth`, `pci` or `unknown`. */
  kind: string;
  description: string | null;
  vid: number | null;
  pid: number | null;
  manufacturer: string | null;
  product: string | null;
  /** Hardware model code answered by the NIIMBOT handshake. */
  niimbot_model: number | null;
  /** Serial number answered by the NIIMBOT handshake. */
  niimbot_serial: string | null;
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
  const model = Number(o.model);
  return {
    address,
    name: typeof o.name === 'string' && o.name ? o.name : null,
    protocol_version: Number.isFinite(protocol) ? protocol : null,
    max_send_size: Number.isFinite(maxSend) ? maxSend : null,
    message: String(o.message ?? ''),
    link: o.link === 'ble' || o.link === 'serial' ? o.link : null,
    model: Number.isFinite(model) && model > 0 ? model : null,
    serial_number:
      typeof o.serial_number === 'string' && o.serial_number ? o.serial_number : null,
    gray_supported: typeof o.gray_supported === 'boolean' ? o.gray_supported : null,
  };
}

function asOptionalText(value: unknown): string | null {
  return typeof value === 'string' && value.trim() ? value.trim() : null;
}

function asOptionalNumber(value: unknown): number | null {
  if (value === null || value === undefined || value === '') return null;
  const num = Number(value);
  return Number.isFinite(num) ? num : null;
}

function normalizeSerialDevice(raw: unknown): SerialDeviceInfo | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const port = String(o.port ?? '').trim();
  if (!port) return null;
  return {
    port,
    kind: asOptionalText(o.kind) ?? 'unknown',
    description: asOptionalText(o.description),
    vid: asOptionalNumber(o.vid),
    pid: asOptionalNumber(o.pid),
    manufacturer: asOptionalText(o.manufacturer),
    product: asOptionalText(o.product),
    niimbot_model: asOptionalNumber(o.niimbot_model),
    niimbot_serial: asOptionalText(o.niimbot_serial),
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

/** Serial ports on this machine (COM11, /dev/tty.*, ...). */
export async function listSerialPorts(): Promise<string[]> {
  const raw = await invokeCommand<unknown>('list_serial_ports');
  if (!Array.isArray(raw)) return [];
  return raw.map((port) => String(port ?? '')).filter((port) => port.length > 0);
}

/** Serial ports with OS description and NIIMBOT handshake results. */
export async function listSerialDevices(): Promise<SerialDeviceInfo[]> {
  const raw = await invokeCommand<unknown>('list_serial_devices');
  if (!Array.isArray(raw)) return [];
  return raw
    .map(normalizeSerialDevice)
    .filter((device): device is SerialDeviceInfo => device !== null);
}

/** Connect, handshake and read the printer limits over a serial port. */
export async function connectSerialPrinter(port: string): Promise<PrinterInfo> {
  const raw = await invokeCommand<unknown>('connect_serial', { port });
  const info = normalizePrinter(raw);
  if (!info) throw new Error('Unexpected response from connect_serial');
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

/** Send a heartbeat over the active link; rejects when the printer stays silent. */
export async function printerHeartbeat(): Promise<string> {
  return invokeCommand<string>('printer_heartbeat');
}

/** Render the label as a PNG data URL in physical canvas orientation. */
export async function renderLabelPreview(json: string): Promise<string> {
  return invokeCommand<string>('render_label_preview', { json });
}

/** Print settings sent to the printer by `configure_printer`. */
export interface PrinterSettings {
  /** Print density (SetDensity 0x21). */
  density?: number;
  /** Print speed (SetPrintSpeed 0x22). */
  speed?: number;
  /** Paper form label-type code (SetLabelType 0x23). */
  label_type?: number;
  /** 1 = thermal, 2 = heat transfer (SetPrintMode 0x2c). */
  print_mode?: number;
  /** Half-cut value, 0/1 (HalfCut 0x5c). */
  half_cut?: number;
  /** Copies for the test page (PrintQuantity 0x15). */
  copies?: number;
  /** Print the printer's self-test page (PrintTestPage 0x5a). */
  test_page?: boolean;
}

/** Apply print settings on the connected printer; resolves with a summary. */
export async function configurePrinter(settings: PrinterSettings): Promise<string> {
  return invokeCommand<string>('configure_printer', { settings });
}

/** A font file found by `list_fonts` (Rust `FontEntry`). */
export interface LocalFont {
  family: string;
  path: string;
  /** "system" for the OS font directory, "user" for fonts imported into the app. */
  source: 'system' | 'user';
}

function normalizeFont(raw: unknown): LocalFont | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const family = String(o.family ?? '');
  const path = String(o.path ?? '');
  if (!family || !path) return null;
  return { family, path, source: o.source === 'user' ? 'user' : 'system' };
}

/** Font files installed on this machine plus the ones imported into the app. */
export async function listFonts(): Promise<LocalFont[]> {
  const raw = await invokeCommand<unknown>('list_fonts');
  if (!Array.isArray(raw)) return [];
  return raw.map(normalizeFont).filter((font): font is LocalFont => font !== null);
}

/** Copy a dialog-picked font file into the app's font directory. */
export async function importFont(path: string): Promise<LocalFont> {
  const raw = await invokeCommand<unknown>('import_font', { path });
  const font = normalizeFont(raw);
  if (!font) throw new Error('Unexpected response from import_font');
  return font;
}

/** Remove an imported font. Only paths inside the app's font directory are accepted. */
export async function deleteFont(path: string): Promise<void> {
  await invokeCommand<void>('delete_font', { path });
}

/**
 * `data:` URL for a font file the webview cannot look up by family name
 * (imported fonts, custom paths). `null` for system fonts and empty paths.
 * Used with `new FontFace(family, url)` so the canvas renders the same face
 * the printer renderer reads from `font_path`.
 */
export async function fontPreviewUrl(path: string): Promise<string | null> {
  const raw = await invokeCommand<unknown>('font_preview_url', { path });
  return typeof raw === 'string' && raw.length > 0 ? raw : null;
}

/** Device actions understood by `device_settings` (Rust `DeviceAction`). */
export type DeviceAction =
  | { kind: 'calibrate' }
  | { kind: 'paperInfo' }
  | { kind: 'usage' }
  | { kind: 'times' }
  | { kind: 'autoShutdown'; value: number }
  | { kind: 'volume'; value: number }
  | { kind: 'sound'; target: number; value?: boolean }
  | { kind: 'testPage' }
  | { kind: 'reset' }
  | { kind: 'firmware' }
  | { kind: 'serial' };

/** Parsed reply from `device_settings` (Rust `DeviceResult`). */
export interface DeviceResult {
  action: string;
  /** Request opcode that was sent, e.g. 0x59. */
  opcode: number;
  /** Whether the printer answered at all. */
  responded: boolean;
  /** Response payload as spaced lowercase hex ("" when unanswered). */
  raw: string;
  /** Parsed fields keyed by stable names (firmware, serial, width_mm, inner, ...). */
  values: Record<string, string>;
}

function normalizeDeviceResult(raw: unknown): DeviceResult {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const values: Record<string, string> = {};
  if (o.values && typeof o.values === 'object') {
    for (const [key, value] of Object.entries(o.values as Record<string, unknown>)) {
      values[key] = String(value ?? '');
    }
  }
  return {
    action: String(o.action ?? ''),
    opcode: Number(o.opcode) || 0,
    responded: o.responded === true,
    raw: String(o.raw ?? ''),
    values,
  };
}

/** Query or change a printer device setting (calibration, paper info, ...). */
export async function deviceSettings(action: DeviceAction): Promise<DeviceResult> {
  const raw = await invokeCommand<unknown>('device_settings', { action });
  return normalizeDeviceResult(raw);
}

/** Validated firmware image metadata from `validate_firmware` (Rust `FirmwareInfo`). */
export interface FirmwareInfo {
  path: string;
  version: string;
  version_raw: number;
  major: number;
  minor: number;
  model_id: number;
  payload_len: number;
  total_len: number;
  chunks: number;
  whole_crc32: string;
  d11_pro_family: boolean;
}

function normalizeFirmwareInfo(raw: unknown): FirmwareInfo {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  return {
    path: String(o.path ?? ''),
    version: String(o.version ?? ''),
    version_raw: Number(o.version_raw) || 0,
    major: Number(o.major) || 0,
    minor: Number(o.minor) || 0,
    model_id: Number(o.model_id) || 0,
    payload_len: Number(o.payload_len) || 0,
    total_len: Number(o.total_len) || 0,
    chunks: Number(o.chunks) || 0,
    whole_crc32: String(o.whole_crc32 ?? ''),
    d11_pro_family: o.d11_pro_family === true,
  };
}

/** Validate a local `.bin` firmware image without contacting the printer. */
export async function validateFirmware(path: string): Promise<FirmwareInfo> {
  const raw = await invokeCommand<unknown>('validate_firmware', { path });
  return normalizeFirmwareInfo(raw);
}

/** Flash a validated firmware image to the connected printer (dangerous). */
export async function flashFirmware(path: string, force = false): Promise<string> {
  return invokeCommand<string>('flash_firmware', { path, force });
}

/** A template file from `list_templates` (Rust `TemplateEntry`). */
export interface TemplateEntry {
  name: string;
  path: string;
  size: number;
}

function normalizeTemplate(raw: unknown): TemplateEntry | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const path = String(o.path ?? '');
  if (!path) return null;
  const size = Number(o.size);
  return {
    name: String(o.name ?? path),
    path,
    size: Number.isFinite(size) ? size : 0,
  };
}

/** Template files under `app/templates/`. Empty outside the desktop app. */
export async function listTemplates(): Promise<TemplateEntry[]> {
  if (!isTauri()) return [];
  const raw = await invokeCommand<unknown>('list_templates');
  if (!Array.isArray(raw)) return [];
  return raw
    .map(normalizeTemplate)
    .filter((entry): entry is TemplateEntry => entry !== null);
}

/** Read one template JSON file (path from `listTemplates`). */
export async function readTemplate(path: string): Promise<string> {
  return invokeCommand<string>('read_template', { path });
}

/** Parsed RFID tag from `read_rfid` (Rust `RfidInfo`). */
export interface RfidInfo {
  tag_present: boolean;
  uuid: string | null;
  barcode: string | null;
  serial: string | null;
  capacity: number | null;
  used: number | null;
  consumable_type: number | null;
  extra_capacity: number | null;
  uuid2: string | null;
  status_byte: number | null;
  trailing: string | null;
  raw: string;
}

function optionalString(value: unknown): string | null {
  return typeof value === 'string' && value.length > 0 ? value : null;
}

function optionalNumber(value: unknown): number | null {
  if (value === null || value === undefined) return null;
  const n = Number(value);
  return Number.isFinite(n) ? n : null;
}

function normalizeRfid(raw: unknown): RfidInfo {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  return {
    tag_present: o.tag_present === true,
    uuid: optionalString(o.uuid),
    barcode: optionalString(o.barcode),
    serial: optionalString(o.serial),
    capacity: optionalNumber(o.capacity),
    used: optionalNumber(o.used),
    consumable_type: optionalNumber(o.consumable_type),
    extra_capacity: optionalNumber(o.extra_capacity),
    uuid2: optionalString(o.uuid2),
    status_byte: optionalNumber(o.status_byte),
    trailing: optionalString(o.trailing),
    raw: String(o.raw ?? ''),
  };
}

/** Read the connected printer's paper (`0x1a`) or ribbon (`0x1c`) RFID tag. */
export async function readRfid(tag: 'paper' | 'ribbon' = 'paper'): Promise<RfidInfo> {
  const raw = await invokeCommand<unknown>('read_rfid', { tag });
  return normalizeRfid(raw);
}

/** A remembered label size from the local consumable catalog. */
export interface LabelSizeEntry {
  width_mm: number;
  height_mm: number;
  label_type: string;
  material: string;
  note: string;
  updated: string;
}

/** Input for `saveLabelSize`; `updated` is stamped by the backend when omitted. */
export type LabelSizeInput = Omit<LabelSizeEntry, 'updated'> & { updated?: string };

function normalizeLabelSize(raw: unknown): LabelSizeEntry | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const width = Number(o.width_mm);
  const height = Number(o.height_mm);
  if (!Number.isFinite(width) || !Number.isFinite(height)) return null;
  return {
    width_mm: width,
    height_mm: height,
    label_type: String(o.label_type ?? ''),
    material: String(o.material ?? ''),
    note: String(o.note ?? ''),
    updated: String(o.updated ?? ''),
  };
}

/** Look up a catalog entry by RFID barcode or UUID. */
export async function getLabelSize(key: string): Promise<LabelSizeEntry | null> {
  const raw = await invokeCommand<unknown>('get_label_size', { key });
  return normalizeLabelSize(raw);
}

/** Create or update the catalog entry for a consumable key. */
export async function saveLabelSize(
  key: string,
  entry: LabelSizeInput,
): Promise<LabelSizeEntry> {
  const raw = await invokeCommand<unknown>('save_label_size', { key, entry });
  const saved = normalizeLabelSize(raw);
  if (!saved) throw new Error('Unexpected response from save_label_size');
  return saved;
}

/** Every catalog entry, sorted by key by the backend. */
export async function listLabelSizes(): Promise<Array<LabelSizeEntry & { key: string }>> {
  const raw = await invokeCommand<unknown>('list_label_sizes');
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((record) => {
    if (!record || typeof record !== 'object') return [];
    const entry = normalizeLabelSize(record);
    if (!entry) return [];
    return [{ key: String((record as Record<string, unknown>).key ?? ''), ...entry }];
  });
}

/** Remove a catalog entry; resolves true when one was deleted. */
export async function deleteLabelSize(key: string): Promise<boolean> {
  return invokeCommand<boolean>('delete_label_size', { key });
}

/**
 * Ask NIIMBOT's official library for a label size by barcode.
 * Needs the user's own token; degrades with a clear error otherwise.
 */
export async function queryOfficialLabelSize(barcode: string): Promise<LabelSizeEntry> {
  const raw = await invokeCommand<unknown>('query_official_label_size', { barcode });
  const entry = normalizeLabelSize(raw);
  if (!entry) throw new Error('Unexpected response from query_official_label_size');
  return entry;
}
