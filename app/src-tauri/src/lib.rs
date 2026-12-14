//! Tauri shell for the NIIMBOT label editor.
//!
//! Holds at most one BLE printer connection. The frontend scans, connects and
//! disconnects through the commands below; the byte-level protocol lives in
//! `niimbot-transport` (`PrinterSession` over `BtleTransport`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use tauri::State;
use tokio::sync::Mutex;

use niimbot_transport::ble::{scan, BleError, BtleConfig, BtleTransport};
use niimbot_transport::PrinterSession;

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

/// Print a label document.
///
/// Rendering to the printer is not wired yet: the command validates the
/// document and reports whether a printer is connected. The frontend calls it
/// from the Print button.
#[tauri::command]
async fn print_label(json: String, state: State<'_, PrinterState>) -> Result<String, String> {
    if serde_json::from_str::<serde_json::Value>(&json).is_err() {
        return Err("invalid label JSON".to_string());
    }
    let guard = state.printer.lock().await;
    match guard.as_ref() {
        Some(connected) => Ok(format!(
            "rendering not wired yet (printer {} connected)",
            connected.status.address
        )),
        None => Ok("not connected".to_string()),
    }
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
        assert!(entries.iter().any(|entry| entry.name == "a" && entry.size == 2));
        assert!(entries.iter().any(|entry| entry.name == "b"));
        let _ = std::fs::remove_dir_all(&dir);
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
