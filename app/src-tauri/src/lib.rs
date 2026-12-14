//! Tauri shell for the NIIMBOT label editor.
//!
//! Holds at most one BLE printer connection. The frontend scans, connects and
//! disconnects through the commands below; the byte-level protocol lives in
//! `niimbot-transport` (`PrinterSession` over `BtleTransport`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use calamine::{open_workbook_auto, Data, Reader};
use serde::Serialize;
use tauri::State;
use tokio::sync::Mutex;

use niimbot_render::{render, Document, Rendered};
use niimbot_transport::ble::{scan, BleError, BtleConfig, BtleTransport};
use niimbot_transport::{PrintOptions, PrinterSession};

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
            read_table,
            scan_printers,
            connect_printer,
            disconnect_printer,
            printer_status,
            list_templates,
            read_template
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
