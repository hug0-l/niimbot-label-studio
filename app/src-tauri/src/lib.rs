//! Tauri shell for the NIIMBOT label editor.
//!
//! Holds at most one BLE printer connection. The frontend scans, connects and
//! disconnects through the commands below; the byte-level protocol lives in
//! `niimbot-transport` (`PrinterSession` over `BtleTransport`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use calamine::{open_workbook_auto, Data, Reader};
use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::sync::Mutex;

use niimbot_render::{render, Document, Rendered};
use niimbot_transport::ble::{scan, BleError, BtleConfig, BtleTransport};
use niimbot_transport::{PrintOptions, PrinterSession, SessionError};

/// How long a scan listens for advertisements before returning.
const SCAN_DURATION: Duration = Duration::from_secs(5);
/// GATT connect and service-discovery timeout (WinRT discovery can hang).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// A printer advertisement seen during a BLE scan.
#[derive(Debug, Clone, Serialize)]
pub struct PrinterDevice {
    /// Platform address: Bluetooth MAC on Windows, opaque UUID on macOS.
    pub address: String,
    /// Advertised name, when the printer broadcasts one.
    pub name: Option<String>,
    /// Advertisement signal strength in dBm.
    pub rssi: Option<i16>,
}

/// Snapshot of the connected printer.
#[derive(Debug, Clone, Serialize)]
pub struct PrinterStatus {
    /// Address the connection was opened to.
    pub address: String,
    /// Advertised name, when known.
    pub name: Option<String>,
    /// Protocol major version (e.g. `3` for protocol 3.2), when reported.
    pub protocol_version: Option<u8>,
    /// Largest write the printer accepts, in bytes.
    pub max_send_size: Option<u16>,
    /// Human-readable state or error detail.
    pub message: String,
}

/// The live printer connection: BLE transport, session state machine and the
/// last status snapshot.
pub struct ConnectedPrinter {
    session: PrinterSession<BtleTransport>,
    status: PrinterStatus,
}

/// Tauri-managed application state: one printer at a time.
///
/// The mutex is async because BLE operations (connect, status, disconnect) are
/// awaited while it is held.
#[derive(Default)]
pub struct PrinterState {
    printer: Mutex<Option<ConnectedPrinter>>,
}

/// Turn a BLE error into an actionable message for the UI.
fn ble_error_message(err: BleError) -> String {
    match err {
        BleError::NoAdapter => {
            "No Bluetooth adapter found. Enable Bluetooth (or plug in an adapter) and try again."
                .to_string()
        }
        BleError::NoWritableCharacteristic => {
            "The printer does not expose a writable notify characteristic. Move closer, power-cycle the printer and retry."
                .to_string()
        }
        BleError::Btle(inner) => format!(
            "Bluetooth error: {inner}. Check that Bluetooth is enabled and that the app is allowed to use it."
        ),
    }
}

/// Describe a printer status for the `message` field.
fn status_message(status: &niimbot_transport::PrinterStatus) -> String {
    format!(
        "Connected: protocol {}, max write {} bytes, packet interval {} ms",
        status.protocol_version, status.max_send_size, status.packet_interval
    )
}

/// Scan for nearby NIIMBOT printers.
#[tauri::command]
async fn scan_printers() -> Result<Vec<PrinterDevice>, String> {
    let found = scan(SCAN_DURATION).await.map_err(ble_error_message)?;
    Ok(found
        .into_iter()
        .map(|printer| PrinterDevice {
            address: printer.address,
            name: (!printer.name.is_empty()).then_some(printer.name),
            rssi: printer.rssi,
        })
        .collect())
}

/// Connect to a printer by address (from [`scan_printers`]), handshake, read
/// its status and cache the connection.
#[tauri::command]
async fn connect_printer(
    address: String,
    state: State<'_, PrinterState>,
) -> Result<PrinterStatus, String> {
    let found = scan(SCAN_DURATION).await.map_err(ble_error_message)?;
    let printer = found
        .into_iter()
        .find(|printer| {
            printer.address.eq_ignore_ascii_case(&address) || printer.id == address
        })
        .ok_or_else(|| {
            format!(
                "Printer {address} was not found. Make sure it is powered on, nearby, and not connected to another app."
            )
        })?;
    let name = (!printer.name.is_empty()).then(|| printer.name.clone());

    let transport = printer
        .connect(BtleConfig {
            connect_timeout: CONNECT_TIMEOUT,
            ..BtleConfig::default()
        })
        .await
        .map_err(ble_error_message)?;
    let mut session = PrinterSession::new(transport);

    if let Err(err) = session.connect().await {
        let _ = session.transport_mut().disconnect().await;
        return Err(format!("Printer handshake failed: {err}"));
    }
    let status = match session.status().await {
        Ok(status) => status,
        Err(err) => {
            let _ = session.transport_mut().disconnect().await;
            return Err(format!("Could not read printer status: {err}"));
        }
    };

    // The printer's own limits are authoritative for GATT writes.
    session
        .transport_mut()
        .set_chunk_size(status.max_send_size as usize);
    session
        .transport_mut()
        .set_packet_interval(Duration::from_millis(status.packet_interval as u64));

    let snapshot = PrinterStatus {
        address: address.clone(),
        name,
        protocol_version: Some(status.protocol_version.major),
        max_send_size: Some(status.max_send_size),
        message: status_message(&status),
    };

    let mut guard = state.printer.lock().await;
    if let Some(mut previous) = guard.take() {
        let _ = previous.session.transport_mut().disconnect().await;
    }
    *guard = Some(ConnectedPrinter {
        session,
        status: snapshot.clone(),
    });
    Ok(snapshot)
}

/// Close the current printer connection, if any.
///
/// Returns `Result` because Tauri requires it from async commands that borrow
/// managed state; every outcome is reported as `Ok` with a message.
#[tauri::command]
async fn disconnect_printer(state: State<'_, PrinterState>) -> Result<String, String> {
    let mut guard = state.printer.lock().await;
    Ok(match guard.take() {
        Some(mut connected) => match connected.session.transport_mut().disconnect().await {
            Ok(()) => "disconnected".to_string(),
            Err(err) => format!("disconnected, but Bluetooth reported: {err}"),
        },
        None => "not connected".to_string(),
    })
}

/// Return the cached printer status, refreshing it from the printer when the
/// link still answers. `Ok(None)` when nothing is connected.
#[tauri::command]
async fn printer_status(state: State<'_, PrinterState>) -> Result<Option<PrinterStatus>, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Ok(None);
    };
    match connected.session.status().await {
        Ok(status) => {
            connected.status.protocol_version = Some(status.protocol_version.major);
            connected.status.max_send_size = Some(status.max_send_size);
            connected.status.message = status_message(&status);
        }
        Err(err) => {
            connected.status.message = format!(
                "Printer did not answer the status query: {err}. The last known values are shown."
            );
        }
    }
    Ok(Some(connected.status.clone()))
}

// ---------------------------------------------------------------------------
// RFID consumable tags
// ---------------------------------------------------------------------------

/// RfidInfo request opcode (paper tag).
const RFID_INFO: u8 = 0x1A;
/// RfidInfo2 request opcode (ribbon tag).
const RFID_INFO2: u8 = 0x1C;

/// Parsed RFID tag contents (RfidInfo `0x1b` / RfidInfo2 `0x1d`).
///
/// Layout: `uuid[8] barcode(lp) serial(lp) capacity:u16 used:u16 type:u8
/// [capacity:u16] [uuid2:8]`. A payload of at most one byte means "tag not
/// present"; the single byte is then the printer status.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RfidInfo {
    /// Whether a tag answered at all.
    pub tag_present: bool,
    /// First 8-byte tag UUID, uppercase hex.
    pub uuid: Option<String>,
    /// Consumable barcode (length-prefixed ASCII).
    pub barcode: Option<String>,
    /// Roll serial number (length-prefixed ASCII).
    pub serial: Option<String>,
    /// Labels the roll holds.
    pub capacity: Option<u16>,
    /// Labels already used.
    pub used: Option<u16>,
    /// Consumable type byte (paper, ribbon, ...).
    pub consumable_type: Option<u8>,
    /// Extra capacity field some tags carry.
    pub extra_capacity: Option<u16>,
    /// Second 8-byte UUID some tags carry.
    pub uuid2: Option<String>,
    /// Status byte when no tag is present.
    pub status_byte: Option<u8>,
    /// Bytes after the known layout, for future reverse engineering.
    pub trailing: Option<String>,
    /// Full payload as spaced lowercase hex.
    pub raw: String,
}

fn hex_spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Read a 1-byte length-prefixed ASCII string, clamped to the payload.
fn read_lpstr(data: &[u8], index: usize) -> (String, usize) {
    if index >= data.len() {
        return (String::new(), index);
    }
    let len = data[index] as usize;
    let start = index + 1;
    let end = start.saturating_add(len).min(data.len());
    (String::from_utf8_lossy(&data[start..end]).into_owned(), end)
}

/// Parse an RfidInfo/RfidInfo2 response (port of `parse_rfid` in the Python lab).
fn parse_rfid(data: &[u8]) -> RfidInfo {
    let mut info = RfidInfo {
        raw: hex_spaced(data),
        ..RfidInfo::default()
    };
    if data.len() <= 1 {
        info.tag_present = false;
        info.status_byte = data.first().copied();
        return info;
    }
    info.tag_present = true;
    if data.len() < 8 {
        return info;
    }
    info.uuid = Some(hex_upper(&data[..8]));
    let mut index = 8;
    let (barcode, next) = read_lpstr(data, index);
    index = next;
    let (serial, next) = read_lpstr(data, index);
    index = next;
    info.barcode = Some(barcode);
    info.serial = Some(serial);
    if data.len() - index >= 2 {
        info.capacity = Some(u16::from_be_bytes([data[index], data[index + 1]]));
        index += 2;
    }
    if data.len() - index >= 2 {
        info.used = Some(u16::from_be_bytes([data[index], data[index + 1]]));
        index += 2;
    }
    if data.len() - index >= 1 {
        info.consumable_type = Some(data[index]);
        index += 1;
    }
    match data.len() - index {
        remaining if remaining >= 10 => {
            info.extra_capacity = Some(u16::from_be_bytes([data[index], data[index + 1]]));
            index += 2;
            info.uuid2 = Some(hex_upper(&data[index..index + 8]));
            index += 8;
        }
        2 => {
            info.extra_capacity = Some(u16::from_be_bytes([data[index], data[index + 1]]));
            index += 2;
        }
        8 => {
            info.uuid2 = Some(hex_upper(&data[index..index + 8]));
            index += 8;
        }
        _ => {}
    }
    if data.len() > index {
        info.trailing = Some(hex_spaced(&data[index..]));
    }
    info
}

/// Map the `tag` argument to the ribbon flag: `paper` (default) or `ribbon`.
fn rfid_tag_kind(tag: Option<&str>) -> Result<bool, String> {
    match tag
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("") | Some("paper") => Ok(false),
        Some("ribbon") => Ok(true),
        Some(other) => Err(format!(
            "unknown RFID tag {other:?}; expected \"paper\" or \"ribbon\""
        )),
    }
}

/// Read the paper (`0x1a`) or ribbon (`0x1c`) RFID tag of the connected printer.
#[tauri::command]
async fn read_rfid(
    tag: Option<String>,
    state: State<'_, PrinterState>,
) -> Result<RfidInfo, String> {
    let ribbon = rfid_tag_kind(tag.as_deref())?;
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    let (cmd, what) = if ribbon {
        (RFID_INFO2, "ribbon")
    } else {
        (RFID_INFO, "paper")
    };
    let response = connected.session.request(cmd, &[0x01]).await.map_err(|err| {
        match err {
            SessionError::NoResponseMapping(code) => format!(
                "no response opcode is mapped for 0x{code:02x}: the {what} RFID tag cannot be read by this transport build"
            ),
            other => format!("{what} RFID read failed: {other}"),
        }
    })?;
    Ok(parse_rfid(&response.data))
}

/// Render a label JSON document into packed 1-bit rows and the print width.
fn prepare_label(json: &str) -> Result<(Rendered, u16), String> {
    let document = Document::from_json_str(json).map_err(|err| err.to_string())?;
    let rendered = render(&document).map_err(|err| err.to_string())?;
    let width = u16::try_from(rendered.width_px).map_err(|_| {
        format!(
            "label is {} px wide, more than the printer protocol supports",
            rendered.width_px
        )
    })?;
    Ok((rendered, width))
}

/// Describe a finished print job.
fn print_summary(rendered: &Rendered, copies: u8) -> String {
    if copies > 1 {
        format!(
            "printed {} rows at {} px x{copies}",
            rendered.height_px, rendered.width_px
        )
    } else {
        format!(
            "printed {} rows at {} px",
            rendered.height_px, rendered.width_px
        )
    }
}

fn partial_results(messages: &[String]) -> String {
    if messages.is_empty() {
        "none".to_string()
    } else {
        messages.join("; ")
    }
}

/// Print a single label document.
///
/// The JSON is parsed and rendered to the printer bitmap first; the job is
/// then sent over the connected printer session. Errors with `not connected`
/// when no printer is connected.
#[tauri::command]
async fn print_label(json: String, state: State<'_, PrinterState>) -> Result<String, String> {
    let (rendered, width) = prepare_label(&json)?;

    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    connected
        .session
        .print_job(&rendered.rows, width, &PrintOptions::default())
        .await
        .map_err(|err| format!("print failed: {err}"))?;
    Ok(print_summary(&rendered, 1))
}

/// Print several label documents in order, `copies` times each (default 1).
///
/// Returns one message per label. A label that fails to parse or render is
/// reported in place and does not stop the batch; the first printer failure
/// stops it and the error keeps the partial results.
#[tauri::command]
async fn print_batch(
    labels: Vec<String>,
    copies: Option<u8>,
    state: State<'_, PrinterState>,
) -> Result<Vec<String>, String> {
    if labels.is_empty() {
        return Ok(Vec::new());
    }
    let copies = copies.unwrap_or(1).max(1);
    // Rendering does not touch the printer: do it before taking the lock.
    let prepared: Vec<Result<(Rendered, u16), String>> =
        labels.iter().map(|json| prepare_label(json)).collect();

    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };

    let mut messages = Vec::with_capacity(labels.len());
    for (index, label) in prepared.iter().enumerate() {
        let (rendered, width) = match label {
            Ok(prepared) => prepared,
            Err(err) => {
                messages.push(format!("label {}: {err}", index + 1));
                continue;
            }
        };
        for copy in 0..copies {
            if let Err(err) = connected
                .session
                .print_job(&rendered.rows, *width, &PrintOptions::default())
                .await
            {
                return Err(format!(
                    "label {} (copy {}/{}): {err}. Partial results: {}",
                    index + 1,
                    copy + 1,
                    copies,
                    partial_results(&messages)
                ));
            }
        }
        messages.push(print_summary(rendered, copies));
    }
    Ok(messages)
}

// ---------------------------------------------------------------------------
// Print settings
// ---------------------------------------------------------------------------

/// SetDensity request.
const SET_DENSITY: u8 = 0x21;
/// SetPrintSpeed request.
const SET_SPEED: u8 = 0x22;
/// SetLabelType request.
const SET_LABEL_TYPE: u8 = 0x23;
/// SetPrintMode request.
const SET_PRINT_MODE: u8 = 0x2C;
/// PrintQuantity request.
const PRINT_QUANTITY: u8 = 0x15;
/// HalfCut request (`operation, value`; operation 1 = set).
const HALF_CUT: u8 = 0x5C;
/// PrintTestPage request.
const PRINT_TEST_PAGE: u8 = 0x5A;

/// Print settings requested by the Label tab.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ConfigureSettings {
    /// Print density (SetDensity `0x21`).
    pub density: Option<u8>,
    /// Print speed (SetPrintSpeed `0x22`).
    pub speed: Option<u8>,
    /// Paper form label-type code (SetLabelType `0x23`).
    pub label_type: Option<u8>,
    /// `1` thermal, `2` heat transfer (SetPrintMode `0x2c`).
    pub print_mode: Option<u8>,
    /// Half-cut value 0/1; only sent for models with a cutter (HalfCut `0x5c`).
    pub half_cut: Option<u8>,
    /// Copies for the test page (PrintQuantity `0x15`); 1 is the printer default.
    pub copies: Option<u16>,
    /// Print the printer's self-test page after applying the settings.
    #[serde(default)]
    pub test_page: bool,
}

/// One command in a settings plan: opcode plus payload.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PrinterCommand {
    opcode: u8,
    payload: Vec<u8>,
}

fn printer_command(opcode: u8, payload: Vec<u8>) -> PrinterCommand {
    PrinterCommand { opcode, payload }
}

/// Map print settings to the commands to send, in order. Pure for tests.
fn configure_plan(settings: &ConfigureSettings) -> Vec<PrinterCommand> {
    let mut plan = Vec::new();
    if let Some(density) = settings.density {
        plan.push(printer_command(SET_DENSITY, vec![density]));
    }
    if let Some(speed) = settings.speed {
        plan.push(printer_command(SET_SPEED, vec![speed]));
    }
    if let Some(label_type) = settings.label_type {
        plan.push(printer_command(SET_LABEL_TYPE, vec![label_type]));
    }
    if let Some(print_mode) = settings.print_mode {
        plan.push(printer_command(SET_PRINT_MODE, vec![print_mode]));
    }
    if let Some(half_cut) = settings.half_cut {
        // Operation 1 = set, followed by the requested value.
        plan.push(printer_command(HALF_CUT, vec![0x01, half_cut]));
    }
    if let Some(copies) = settings.copies.filter(|copies| *copies > 1) {
        plan.push(printer_command(
            PRINT_QUANTITY,
            copies.to_be_bytes().to_vec(),
        ));
    }
    if settings.test_page {
        plan.push(printer_command(PRINT_TEST_PAGE, vec![0x01]));
    }
    plan
}

/// Send one planned command.
///
/// Commands whose response opcode is mapped go through the request API. The
/// protocol crate does not map responses for SetPrintMode, HalfCut or
/// PrintTestPage, so those are sent one-way (the failed request wrote nothing).
async fn send_printer_command(
    connected: &mut ConnectedPrinter,
    command: &PrinterCommand,
) -> Result<(), String> {
    let opcode = command.opcode;
    match connected.session.request(opcode, &command.payload).await {
        Ok(_) => Ok(()),
        Err(SessionError::NoResponseMapping(_)) => connected
            .session
            .send(opcode, &command.payload)
            .await
            .map_err(|err| format!("0x{opcode:02x}: {err}")),
        Err(err) => Err(format!("0x{opcode:02x}: {err}")),
    }
}

/// Apply print settings on the connected printer and optionally print a test page.
///
/// Errors with `not connected` when no printer is connected.
#[tauri::command]
async fn configure_printer(
    settings: ConfigureSettings,
    state: State<'_, PrinterState>,
) -> Result<String, String> {
    let plan = configure_plan(&settings);
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    for command in &plan {
        send_printer_command(connected, command).await?;
    }
    Ok(format!("sent {} setting command(s)", plan.len()))
}

/// Upper bound on data rows returned by [`read_table`].
const MAX_TABLE_ROWS: usize = 5000;
/// A table read from a CSV, TSV or spreadsheet file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableData {
    /// Column names from the first non-empty row.
    pub headers: Vec<String>,
    /// Data rows (empty rows skipped), each padded to `headers.len()`.
    pub rows: Vec<Vec<String>>,
}

/// Read a table from a `.csv`, `.tsv`, `.xlsx` or `.xls` file.
///
/// The first non-empty row is the header, fully empty rows are skipped and at
/// most [`MAX_TABLE_ROWS`] data rows are returned.
#[tauri::command]
fn read_table(path: String) -> Result<TableData, String> {
    read_table_file(Path::new(&path))
}

fn read_table_file(path: &Path) -> Result<TableData, String> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "csv" => read_delimited(path, b','),
        "tsv" => read_delimited(path, b'\t'),
        "xlsx" | "xls" => read_spreadsheet(path),
        "" => Err(format!(
            "{}: no file extension; expected .csv, .tsv, .xlsx or .xls",
            path.display()
        )),
        other => Err(format!(
            "{}: unsupported table format .{other}; expected .csv, .tsv, .xlsx or .xls",
            path.display()
        )),
    }
}

fn read_delimited(path: &Path, delimiter: u8) -> Result<TableData, String> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .has_headers(false)
        .from_path(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;

    let mut records = reader.records();
    let headers = loop {
        match records.next() {
            None => {
                return Err(format!(
                    "{}: the table is empty (no header row)",
                    path.display()
                ))
            }
            Some(record) => {
                let record = record.map_err(|err| format!("{}: {err}", path.display()))?;
                let cells: Vec<String> = record.iter().map(table_cell).collect();
                if !cells.iter().all(|cell| cell.is_empty()) {
                    break header_cells(cells);
                }
            }
        }
    };

    let mut rows = Vec::new();
    for record in records {
        if rows.len() == MAX_TABLE_ROWS {
            break;
        }
        let record = record.map_err(|err| format!("{}: {err}", path.display()))?;
        let cells: Vec<String> = record.iter().map(table_cell).collect();
        if cells.iter().all(|cell| cell.is_empty()) {
            continue;
        }
        rows.push(pad_row(cells, headers.len()));
    }
    Ok(TableData { headers, rows })
}

fn read_spreadsheet(path: &Path) -> Result<TableData, String> {
    let mut workbook =
        open_workbook_auto(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| format!("{}: the workbook has no worksheet", path.display()))?
        .map_err(|err| format!("{}: {err}", path.display()))?;

    let mut rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(cell_text).collect::<Vec<String>>())
        .filter(|row: &Vec<String>| !row.iter().all(|cell| cell.is_empty()))
        .collect();
    if rows.is_empty() {
        return Err(format!(
            "{}: the table is empty (no header row)",
            path.display()
        ));
    }
    let headers = header_cells(rows.remove(0));
    let rows = rows
        .into_iter()
        .take(MAX_TABLE_ROWS)
        .map(|row| pad_row(row, headers.len()))
        .collect();
    Ok(TableData { headers, rows })
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::String(text) => text.trim().to_string(),
        Data::Empty => String::new(),
        other => other.to_string().trim().to_string(),
    }
}

fn table_cell(cell: &str) -> String {
    cell.trim().trim_start_matches('\u{feff}').to_string()
}

/// Drop trailing empty header names, keeping at least one column.
fn header_cells(mut cells: Vec<String>) -> Vec<String> {
    while cells.len() > 1 && cells.last().is_some_and(|cell| cell.is_empty()) {
        cells.pop();
    }
    cells
}

fn pad_row(mut row: Vec<String>, width: usize) -> Vec<String> {
    if row.len() < width {
        row.resize(width, String::new());
    }
    row
}

/// A template JSON file found under `app/templates/`.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateEntry {
    /// File stem, used as the display name.
    pub name: String,
    /// Path of the template file.
    pub path: String,
    /// File size in bytes.
    pub size: u64,
}

/// Locate the local template directory.
///
/// Development builds run from `app/src-tauri`, so `../templates` next to the
/// crate is the primary location; `templates` / `../templates` relative to the
/// process cwd cover other launch styles. Returns `None` when none exists.
fn templates_dir() -> Option<PathBuf> {
    [
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates"),
        PathBuf::from("templates"),
        PathBuf::from("../templates"),
    ]
    .into_iter()
    .find(|dir| dir.is_dir())
}

fn collect_templates(dir: &Path, out: &mut Vec<TemplateEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_templates(&path, out);
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !is_json || !meta.is_file() {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("template")
            .to_string();
        out.push(TemplateEntry {
            name,
            path: path.to_string_lossy().into_owned(),
            size: meta.len(),
        });
    }
}

/// List the local NIIMBOT template JSON files. Empty when the folder is absent.
#[tauri::command]
fn list_templates() -> Vec<TemplateEntry> {
    let Some(dir) = templates_dir() else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    collect_templates(&dir, &mut entries);
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}

/// Read one template file (path from [`list_templates`]).
///
/// The path is canonicalized and must stay inside the template directory, so
/// the command cannot be used to read arbitrary files.
#[tauri::command]
fn read_template(path: String) -> Result<String, String> {
    let dir = templates_dir().ok_or_else(|| "template directory not found".to_string())?;
    let dir = dir
        .canonicalize()
        .map_err(|err| format!("template directory: {err}"))?;
    let file = PathBuf::from(&path)
        .canonicalize()
        .map_err(|err| format!("{path}: {err}"))?;
    if !file.starts_with(&dir) {
        return Err("template path is outside the template directory".to_string());
    }
    std::fs::read_to_string(&file).map_err(|err| format!("{}: {err}", file.display()))
}

// ---------------------------------------------------------------------------
// Local consumable catalog
// ---------------------------------------------------------------------------

/// One remembered label size for a consumable RFID key.
///
/// Stored in `%APPDATA%\niimbot-label-studio\consumables.json`, keyed by the
/// RFID barcode (UUID fallback).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelSizeEntry {
    /// Label width in millimetres.
    pub width_mm: f64,
    /// Label height in millimetres.
    pub height_mm: f64,
    /// Paper form (gap, black mark, continuous, ...), free text.
    #[serde(default)]
    pub label_type: String,
    /// Material (paper, synthetic, transparent, ...), free text.
    #[serde(default)]
    pub material: String,
    /// User note.
    #[serde(default)]
    pub note: String,
    /// ISO-8601 UTC timestamp of the last save.
    #[serde(default)]
    pub updated: String,
}

/// A catalog entry together with the RFID key it is stored under.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LabelSizeRecord {
    pub key: String,
    #[serde(flatten)]
    pub entry: LabelSizeEntry,
}

/// The catalog file contents: RFID key -> remembered size.
type Catalog = BTreeMap<String, LabelSizeEntry>;

fn home_dir() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .iter()
        .find_map(|var| std::env::var_os(var).filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// Application data directory (`%APPDATA%\niimbot-label-studio` on Windows).
fn app_data_dir() -> Result<PathBuf, String> {
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(appdata).join("niimbot-label-studio"));
    }
    // Fallback for non-Windows development builds.
    if let Some(home) = home_dir() {
        return Ok(home.join(".config").join("niimbot-label-studio"));
    }
    Err("could not locate the application data directory (APPDATA or HOME is not set)".to_string())
}

fn catalog_path() -> Result<PathBuf, String> {
    Ok(app_data_dir()?.join("consumables.json"))
}

fn normalize_catalog_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("consumable key is empty: read the RFID tag or enter its barcode".to_string());
    }
    Ok(key.to_string())
}

fn load_catalog(path: &Path) -> Result<Catalog, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Catalog::new()),
        Ok(text) => serde_json::from_str(&text)
            .map_err(|err| format!("{}: not a valid consumable catalog: {err}", path.display())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Catalog::new()),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

/// Write the catalog through a temporary file so a crash cannot truncate it.
fn save_catalog(path: &Path, catalog: &Catalog) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(catalog).map_err(|err| err.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{json}\n")).map_err(|err| format!("{}: {err}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {err}", path.display())
    })
}

/// Current UTC time as an ISO-8601 timestamp with second precision.
fn iso_now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    iso_from_unix(seconds)
}

fn iso_from_unix(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 -> (year, month, day).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Look up the remembered size for a consumable key (barcode or UUID).
#[tauri::command]
fn get_label_size(key: String) -> Result<Option<LabelSizeEntry>, String> {
    let key = key.trim();
    if key.is_empty() {
        return Ok(None);
    }
    Ok(load_catalog(&catalog_path()?)?.get(key).cloned())
}

/// Remember a label size for a consumable key, stamping `updated` when unset.
#[tauri::command]
fn save_label_size(key: String, mut entry: LabelSizeEntry) -> Result<LabelSizeEntry, String> {
    if !(entry.width_mm > 0.0) || !(entry.height_mm > 0.0) {
        return Err("label width and height must be greater than zero".to_string());
    }
    let key = normalize_catalog_key(&key)?;
    let path = catalog_path()?;
    let mut catalog = load_catalog(&path)?;
    if entry.updated.trim().is_empty() {
        entry.updated = iso_now();
    }
    catalog.insert(key, entry.clone());
    save_catalog(&path, &catalog)?;
    Ok(entry)
}

/// Every remembered label size, sorted by consumable key.
#[tauri::command]
fn list_label_sizes() -> Result<Vec<LabelSizeRecord>, String> {
    let catalog = load_catalog(&catalog_path()?)?;
    Ok(catalog
        .into_iter()
        .map(|(key, entry)| LabelSizeRecord { key, entry })
        .collect())
}

/// Forget the size stored under a consumable key; `true` when one was removed.
#[tauri::command]
fn delete_label_size(key: String) -> Result<bool, String> {
    let key = key.trim();
    if key.is_empty() {
        return Ok(false);
    }
    let path = catalog_path()?;
    let mut catalog = load_catalog(&path)?;
    if catalog.remove(key).is_none() {
        return Ok(false);
    }
    save_catalog(&path, &catalog)?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// Official label-size lookup (read-only, public helper)
// ---------------------------------------------------------------------------

/// Documented by the NIIMBOT community wiki (CC-BY-SA-4.0):
/// `POST https://print.niimbot.com/api/template/getCloudTemplateByOneCode`
/// with `{"oneCode": "<rfid one code>"}` and a `niimbot-user-agent` header.
const OFFICIAL_ONE_CODE_URL: &str =
    "https://print.niimbot.com/api/template/getCloudTemplateByOneCode";

/// First `{width, height}` numeric pair in a JSON tree, breadth first so the
/// label's own size wins over the sizes of its elements.
fn find_label_size(value: &serde_json::Value) -> Option<(f64, f64)> {
    let mut queue = std::collections::VecDeque::from([value]);
    while let Some(node) = queue.pop_front() {
        match node {
            serde_json::Value::Object(map) => {
                let width = map.get("width").and_then(|v| v.as_f64());
                let height = map.get("height").and_then(|v| v.as_f64());
                if let (Some(w), Some(h)) = (width, height) {
                    if w > 0.0 && h > 0.0 {
                        return Some((w, h));
                    }
                }
                queue.extend(map.values());
            }
            serde_json::Value::Array(items) => queue.extend(items),
            _ => {}
        }
    }
    None
}

/// Look up an official label size by consumable one-code (read-only).
///
/// Uses the public endpoint documented by the community wiki; no account token
/// is required.
#[tauri::command]
async fn query_official_label_size(barcode: String) -> Result<LabelSizeEntry, String> {
    let one_code = barcode.trim().to_string();
    if one_code.is_empty() {
        return Err("one code is empty".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|err| format!("http client: {err}"))?;
    let response = client
        .post(OFFICIAL_ONE_CODE_URL)
        .header("niimbot-user-agent", "AppVersionName/999.0.0")
        .json(&serde_json::json!({ "oneCode": one_code }))
        .send()
        .await
        .map_err(|err| format!("official lookup failed: {err}"))?;
    let status = response.status();
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|err| format!("official lookup returned invalid JSON (HTTP {status}): {err}"))?;
    if !status.is_success() {
        return Err(format!("official lookup failed: HTTP {status}"));
    }
    let (width_mm, height_mm) = find_label_size(&body).ok_or_else(|| {
        let preview: String = body.to_string().chars().take(300).collect();
        format!("official lookup response has no label size: {preview}")
    })?;
    Ok(LabelSizeEntry {
        width_mm,
        height_mm,
        label_type: String::new(),
        material: String::new(),
        note: "official".to_string(),
        updated: iso_now(),
    })
}

#[cfg(test)]
mod official_tests {
    use super::find_label_size;

    #[test]
    fn finds_the_first_label_size_pair() {
        let v = serde_json::json!({
            "data": { "template": {
                "width": 12.0, "height": 22.0,
                "elements": [{ "width": 3, "height": 3 }]
            }}
        });
        assert_eq!(find_label_size(&v), Some((12.0, 22.0)));
        assert_eq!(find_label_size(&serde_json::json!({ "x": 1 })), None);
        assert_eq!(find_label_size(&serde_json::json!([{ "width": 0, "height": 5 }])), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use niimbot_transport::{PrinterStatus as SessionStatus, ProtocolVersion};

    #[test]
    fn ble_errors_are_actionable() {
        assert!(ble_error_message(BleError::NoAdapter).contains("Bluetooth"));
        assert!(ble_error_message(BleError::NoWritableCharacteristic).contains("characteristic"));
    }

    #[test]
    fn status_message_reports_protocol_and_limits() {
        let status = SessionStatus {
            protocol_version: ProtocolVersion { major: 3, minor: 2 },
            max_send_size: 20,
            packet_interval: 10,
            raw: Vec::new(),
        };
        let message = status_message(&status);
        assert!(message.contains("3.2"));
        assert!(message.contains("max write 20 bytes"));
        assert!(message.contains("packet interval 10 ms"));
    }

    #[test]
    fn template_scan_collects_json_files_recursively() {
        let dir = std::env::temp_dir().join(format!(
            "niimbot-templates-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = dir.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(dir.join("a.json"), "{}").unwrap();
        std::fs::write(nested.join("b.JSON"), "{}").unwrap();
        std::fs::write(nested.join("c.png"), "x").unwrap();

        let mut entries = Vec::new();
        collect_templates(&dir, &mut entries);
        entries.sort_by(|a, b| a.path.cmp(&b.path));

        assert_eq!(entries.len(), 2, "only the two JSON files are listed");
        assert!(entries
            .iter()
            .any(|entry| entry.name == "a" && entry.size == 2));
        assert!(entries.iter().any(|entry| entry.name == "b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "niimbot-table-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn read_table_reads_csv_with_header_and_skips_empty_rows() {
        let dir = temp_dir("csv");
        let path = dir.join("labels.csv");
        std::fs::write(
            &path,
            "Name,Code,Note\nWidget A,123,hello\n,,,,\nWidget B,456,\"quoted, value\"\n",
        )
        .unwrap();

        let table = read_table_file(&path).unwrap();
        assert_eq!(table.headers, ["Name", "Code", "Note"]);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0], ["Widget A", "123", "hello"]);
        assert_eq!(table.rows[1], ["Widget B", "456", "quoted, value"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_table_reads_tsv_and_pads_short_rows() {
        let dir = temp_dir("tsv");
        let path = dir.join("labels.tsv");
        std::fs::write(&path, "Name\tCode\tNote\nWidget\t42\n").unwrap();

        let table = read_table_file(&path).unwrap();
        assert_eq!(table.headers, ["Name", "Code", "Note"]);
        assert_eq!(
            table.rows,
            [vec!["Widget".to_string(), "42".to_string(), String::new()]]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_table_caps_at_max_rows() {
        let dir = temp_dir("cap");
        let path = dir.join("many.csv");
        let mut text = String::from("n\n");
        for row in 1..=MAX_TABLE_ROWS + 5 {
            text.push_str(&format!("{row}\n"));
        }
        std::fs::write(&path, text).unwrap();

        let table = read_table_file(&path).unwrap();
        assert_eq!(table.headers, ["n"]);
        assert_eq!(table.rows.len(), MAX_TABLE_ROWS);
        assert_eq!(table.rows[0], ["1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_table_rejects_unsupported_extensions() {
        let err = read_table_file(Path::new("labels.pdf")).unwrap_err();
        assert!(err.contains("unsupported table format"), "{err}");
    }

    #[test]
    fn read_table_reports_unreadable_files() {
        let err = read_table_file(Path::new("does-not-exist.csv")).unwrap_err();
        assert!(err.contains("does-not-exist.csv"), "{err}");
    }

    #[test]
    fn prepare_label_renders_printer_rows() {
        let json = r#"{
            "version": 1, "width_mm": 12.0, "height_mm": 10.0, "dpi": 300,
            "values": {"value": "NIIM-001"},
            "elements": [
                {"type": "qr", "x_mm": 1.2, "y_mm": 3.2, "w_mm": 9.6, "h_mm": 6.4,
                 "data": "{value}", "ec": "M"}
            ]
        }"#;
        let (rendered, width) = prepare_label(json).unwrap();
        assert_eq!((rendered.width_px, rendered.height_px), (142, 118));
        assert_eq!(width, 142);
        assert_eq!(rendered.rows.len(), 118);
        assert!(rendered.ink_count() > 0);
    }

    #[test]
    fn prepare_label_reports_malformed_json() {
        let err = prepare_label("{ not json").unwrap_err();
        assert!(err.contains("JSON"), "{err}");
    }

    #[test]
    fn parse_rfid_reports_absent_tag() {
        let empty = parse_rfid(&[]);
        assert!(!empty.tag_present);
        assert_eq!(empty.status_byte, None);

        let status = parse_rfid(&[0x02]);
        assert!(!status.tag_present);
        assert_eq!(status.status_byte, Some(0x02));
        assert_eq!(status.raw, "02");
    }

    #[test]
    fn parse_rfid_reads_the_full_layout() {
        let mut payload = vec![1, 2, 3, 4, 5, 6, 7, 8];
        payload.extend_from_slice(&[5, b'A', b'B', b'1', b'2', b'3']);
        payload.extend_from_slice(&[3, b'S', b'N', b'1']);
        payload.extend_from_slice(&[0x01, 0x00]); // capacity 256
        payload.extend_from_slice(&[0x00, 0x0a]); // used 10
        payload.push(0x01); // consumable type
        payload.extend_from_slice(&[0x00, 0xff]); // extra capacity
        payload.extend_from_slice(&[0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18]);
        payload.push(0x99); // trailing byte

        let info = parse_rfid(&payload);
        assert!(info.tag_present);
        assert_eq!(info.uuid.as_deref(), Some("0102030405060708"));
        assert_eq!(info.barcode.as_deref(), Some("AB123"));
        assert_eq!(info.serial.as_deref(), Some("SN1"));
        assert_eq!(info.capacity, Some(256));
        assert_eq!(info.used, Some(10));
        assert_eq!(info.consumable_type, Some(1));
        assert_eq!(info.extra_capacity, Some(255));
        assert_eq!(info.uuid2.as_deref(), Some("1112131415161718"));
        assert_eq!(info.trailing.as_deref(), Some("99"));
    }

    #[test]
    fn parse_rfid_tolerates_short_and_truncated_payloads() {
        // A present tag can still be shorter than the UUID field.
        let short = parse_rfid(&[0xaa, 0xbb, 0xcc]);
        assert!(short.tag_present);
        assert_eq!(short.uuid, None);

        // Length-prefixed strings clamp to the end of the payload.
        let mut payload = vec![0; 8];
        payload.extend_from_slice(&[9, b'X', b'Y']); // claims 9 bytes, only 2 present
        let info = parse_rfid(&payload);
        assert_eq!(info.barcode.as_deref(), Some("XY"));
        assert_eq!(info.serial.as_deref(), Some(""));
    }

    #[test]
    fn rfid_tag_kind_defaults_to_paper_and_rejects_unknown_tags() {
        assert_eq!(rfid_tag_kind(None), Ok(false));
        assert_eq!(rfid_tag_kind(Some("")), Ok(false));
        assert_eq!(rfid_tag_kind(Some("paper")), Ok(false));
        assert_eq!(rfid_tag_kind(Some(" Ribbon ")), Ok(true));
        assert!(rfid_tag_kind(Some("ink")).unwrap_err().contains("paper"));
    }

    #[test]
    fn configure_plan_maps_settings_to_protocol_commands() {
        let settings = ConfigureSettings {
            density: Some(3),
            speed: Some(2),
            label_type: Some(5),
            print_mode: Some(2),
            half_cut: Some(1),
            copies: Some(2),
            test_page: true,
        };
        let plan = configure_plan(&settings);
        let opcodes: Vec<u8> = plan.iter().map(|command| command.opcode).collect();
        assert_eq!(
            opcodes,
            [
                SET_DENSITY,
                SET_SPEED,
                SET_LABEL_TYPE,
                SET_PRINT_MODE,
                HALF_CUT,
                PRINT_QUANTITY,
                PRINT_TEST_PAGE,
            ]
        );
        assert_eq!(plan[0].payload, [3]);
        assert_eq!(plan[1].payload, [2]);
        assert_eq!(plan[2].payload, [5]);
        assert_eq!(plan[3].payload, [2]);
        // HalfCut is [operation = set, value].
        assert_eq!(plan[4].payload, [1, 1]);
        // Copies are big-endian, like every other multi-byte field.
        assert_eq!(plan[5].payload, [0, 2]);
        assert_eq!(plan[6].payload, [1]);
    }

    #[test]
    fn configure_plan_skips_unset_settings_and_single_copy() {
        assert!(configure_plan(&ConfigureSettings::default()).is_empty());
        let plan = configure_plan(&ConfigureSettings {
            copies: Some(1),
            half_cut: Some(0),
            ..ConfigureSettings::default()
        });
        // One copy is the printer default and is not sent; half cut off is explicit.
        assert_eq!(
            plan,
            [PrinterCommand {
                opcode: HALF_CUT,
                payload: vec![1, 0],
            }]
        );
    }

    #[test]
    fn iso_timestamps_cover_known_dates() {
        assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn label_size_entry_accepts_partial_json() {
        let entry: LabelSizeEntry =
            serde_json::from_str(r#"{"width_mm": 12.0, "height_mm": 30.0}"#).unwrap();
        assert_eq!(entry.label_type, "");
        assert_eq!(entry.material, "");
        assert_eq!(entry.updated, "");
    }

    #[test]
    fn catalog_roundtrip_creates_dirs_and_leaves_no_temp_file() {
        let dir = temp_dir("catalog");
        let path = dir.join("nested").join("consumables.json");
        let mut catalog = Catalog::new();
        catalog.insert(
            "ABC123".to_string(),
            LabelSizeEntry {
                width_mm: 12.0,
                height_mm: 22.0,
                label_type: "gap".to_string(),
                material: "paper".to_string(),
                note: "test roll".to_string(),
                updated: "2026-12-14T00:00:00Z".to_string(),
            },
        );

        save_catalog(&path, &catalog).unwrap();
        assert!(path.is_file(), "parent directories are created");
        assert!(
            !path.with_extension("json.tmp").exists(),
            "the temporary file is renamed over the catalog"
        );
        assert_eq!(load_catalog(&path).unwrap(), catalog);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_missing_file_is_empty_and_corrupt_file_errors() {
        let dir = temp_dir("catalog-missing");
        let path = dir.join("consumables.json");
        assert!(load_catalog(&path).unwrap().is_empty());

        std::fs::write(&path, "{ not json").unwrap();
        let err = load_catalog(&path).unwrap_err();
        assert!(err.contains("consumables.json"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_keys_are_trimmed_and_never_empty() {
        assert_eq!(normalize_catalog_key("  ABC ").unwrap(), "ABC");
        assert!(normalize_catalog_key("   ").is_err());
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(PrinterState::default())
        .invoke_handler(tauri::generate_handler![
            print_label,
            print_batch,
            configure_printer,
            read_table,
            scan_printers,
            connect_printer,
            disconnect_printer,
            printer_status,
            read_rfid,
            get_label_size,
            save_label_size,
            list_label_sizes,
            delete_label_size,
            query_official_label_size,
            list_templates,
            read_template
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
