//! Tauri shell for the NIIMBOT label editor.
//!
//! Holds at most one printer connection, over BLE or a classic serial port.
//! The frontend scans or picks a port, connects and disconnects through the
//! commands below; the byte-level protocol lives in `niimbot-transport`
//! (`PrinterSession` over `BtleTransport` or `SerialTransport`).

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use calamine::{open_workbook_auto, Data, Reader};
use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::sync::Mutex;

use niimbot_protocol::console;
use niimbot_protocol::firmware::{
    check_compatibility, parse_hardware_version_response, parse_model_id_response,
    parse_software_version_response, plan_image, FirmwarePlan,
};
use niimbot_protocol::Frame;
use niimbot_render::{render, render_gray, Document, GrayRendered, Rendered};
use niimbot_transport::ble::{scan, BleError, BtleConfig, BtleTransport};
use niimbot_transport::serial::{
    list_serial_port_details as available_serial_port_details,
    list_serial_ports as available_serial_ports, SerialError, SerialTransport,
};
use niimbot_transport::{
    ConsoleLink, PrintOptions, PrinterSession, SessionConfig, SessionError, Transport,
};

/// How long a scan listens for advertisements before returning.
const SCAN_DURATION: Duration = Duration::from_secs(5);
/// GATT connect and service-discovery timeout (WinRT discovery can hang).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the serial-port NIIMBOT probe waits for the handshake and info.
const SERIAL_PROBE_TIMEOUT: Duration = Duration::from_millis(1800);
/// Per-request timeout inside the serial-port probe.
const SERIAL_PROBE_REQUEST_TIMEOUT: Duration = Duration::from_millis(500);
/// Upper bound on one print job so a silent link cannot leave the queue stuck
/// in "printing" forever.
const PRINT_JOB_TIMEOUT: Duration = Duration::from_secs(120);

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
    /// Address the connection was opened to (BLE address or COM port).
    pub address: String,
    /// Advertised name, when known.
    pub name: Option<String>,
    /// Protocol major version (e.g. `3` for protocol 3.2), when reported.
    pub protocol_version: Option<u8>,
    /// Largest write the printer accepts, in bytes.
    pub max_send_size: Option<u16>,
    /// Human-readable state or error detail.
    pub message: String,
    /// Active link: `ble` or `serial`.
    pub link: String,
    /// Hardware model code from PrinterInfo `0x08` (e.g. 531 = D11 Pro).
    pub model: Option<u16>,
    /// Serial number from PrinterInfo `0x0b`, when the printer reports it.
    pub serial_number: Option<String>,
    /// Whether the printer advertises 16-level grayscale printing (`0xAF`
    /// capability field `0x20`), once the capabilities were queried.
    pub gray_supported: Option<bool>,
}

/// One serial port with its OS description and NIIMBOT handshake result.
#[derive(Debug, Clone, Serialize)]
pub struct SerialDeviceInfo {
    /// OS port name (`COM11`, `/dev/tty.*`, ...).
    pub port: String,
    /// Link kind: `usb`, `bluetooth`, `pci` or `unknown`.
    pub kind: String,
    /// OS description (Windows PnP friendly name, USB product, ...).
    pub description: Option<String>,
    /// USB vendor id, when the port is a USB device.
    pub vid: Option<u16>,
    /// USB product id, when the port is a USB device.
    pub pid: Option<u16>,
    /// USB manufacturer string, when reported.
    pub manufacturer: Option<String>,
    /// USB product string, when reported.
    pub product: Option<String>,
    /// Model code answered by the NIIMBOT handshake, when it answered.
    pub niimbot_model: Option<u16>,
    /// Serial number answered by the NIIMBOT handshake, when reported.
    pub niimbot_serial: Option<String>,
}

/// The live printer connection: transport, session state machine and the
/// last status snapshot.
///
/// The transport is generic so tests can drive it with `MockTransport`; the
/// app uses `BtleTransport` or `SerialTransport`.
pub struct ConnectedPrinter<T: Transport = BtleTransport> {
    session: PrinterSession<T>,
    status: PrinterStatus,
}

/// The one live printer link: Bluetooth LE or classic serial.
///
/// Generic over both transports so tests can hold `MockTransport` in either
/// variant and exercise the dispatch.
pub enum Link<B: Transport = BtleTransport, S: Transport = SerialTransport> {
    Ble(ConnectedPrinter<B>),
    Serial(ConnectedPrinter<S>),
}

/// Tauri-managed application state: one printer at a time.
///
/// The mutex is async because printer operations (connect, status, disconnect)
/// are awaited while it is held.
#[derive(Clone, Default)]
pub struct PrinterState {
    printer: Arc<Mutex<Option<Link>>>,
    /// Last print settings sent by the UI/auto roll flow; reused by print jobs
    /// so SetLabelType/SetDensity in the job match the paper form and density.
    settings: Arc<Mutex<ConfigureSettings>>,
}

/// Build PrintOptions from the last applied printer settings.
async fn saved_print_options(state: &PrinterState) -> PrintOptions {
    let saved = state.settings.lock().await;
    let mut options = PrintOptions::default();
    if let Some(density) = saved.density {
        options.density = density;
    }
    if let Some(label_type) = saved.label_type {
        options.label_type = label_type;
    }
    if let Some(speed) = saved.speed {
        options.speed = speed;
    }
    options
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

/// Turn a serial error into an actionable message for the UI.
fn serial_error_message(err: SerialError) -> String {
    match err {
        SerialError::Open { port, source } => format!(
            "Could not open serial port {port}: {source}. Check that the printer is paired (Windows Bluetooth settings) and that no other app is using the port."
        ),
        SerialError::List(source) => format!("Could not list serial ports: {source}"),
        SerialError::Reader { port, source } => {
            format!("Could not start reading from {port}: {source}")
        }
    }
}

/// Describe a printer status for the `message` field.
fn status_message(status: &niimbot_transport::PrinterStatus) -> String {
    format!(
        "Connected: protocol {}, max write {} bytes, packet interval {} ms",
        status.protocol_version, status.max_send_size, status.packet_interval
    )
}

/// Best-effort model code (`PrinterInfo` `0x08`) and serial number (`0x0b`).
///
/// The PrinterInfo request is sent one-way and a status query then pumps the
/// link, so the answer is collected from the unsolicited event queue (the
/// same mechanism as device commands).
async fn query_model_and_serial<T: Transport>(
    session: &mut PrinterSession<T>,
) -> (Option<u16>, Option<String>) {
    let mut model = None;
    let mut serial = None;
    session.drain_events();
    if session.send(PRINTER_INFO, &[0x08]).await.is_ok() && session.status().await.is_ok() {
        if let Some(frame) = session
            .drain_events()
            .into_iter()
            .find(|frame| frame.cmd == PRINTER_INFO + 0x08)
        {
            model = be_u16_at(&frame.data, 0);
        }
    }
    session.drain_events();
    if session.send(PRINTER_INFO, &[0x0b]).await.is_ok() && session.status().await.is_ok() {
        if let Some(frame) = session
            .drain_events()
            .into_iter()
            .find(|frame| frame.cmd == PRINTER_INFO + 0x0b)
        {
            let text = serial_value(&frame.data);
            if !text.is_empty() {
                serial = Some(text);
            }
        }
    }
    (model, serial)
}

impl<B: Transport, S: Transport> Link<B, S> {
    /// Cached status snapshot.
    fn status(&self) -> &PrinterStatus {
        match self {
            Link::Ble(connected) => &connected.status,
            Link::Serial(connected) => &connected.status,
        }
    }

    /// Printhead width in dots (144 on the D11 Pro until capabilities say otherwise).
    fn printhead_width(&self) -> u16 {
        match self {
            Link::Ble(connected) => connected.session.printhead_width(),
            Link::Serial(connected) => connected.session.printhead_width(),
        }
    }

    /// Whether the printer advertises 16-level grayscale, once capabilities answered.
    fn gray_supported(&self) -> Option<bool> {
        match self {
            Link::Ble(connected) => connected.session.gray_supported(),
            Link::Serial(connected) => connected.session.gray_supported(),
        }
    }

    /// Mutable cached status snapshot.
    fn status_mut(&mut self) -> &mut PrinterStatus {
        match self {
            Link::Ble(connected) => &mut connected.status,
            Link::Serial(connected) => &mut connected.status,
        }
    }

    /// Query the printer status over whichever link is active.
    async fn query_status(&mut self) -> Result<niimbot_transport::PrinterStatus, SessionError> {
        match self {
            Link::Ble(connected) => connected.session.status().await,
            Link::Serial(connected) => connected.session.status().await,
        }
    }

    /// Send a heartbeat over whichever link is active; returns the response
    /// opcode (`dd`, `de`, `df` or `d9`).
    async fn heartbeat(&mut self) -> Result<u8, SessionError> {
        let frame = match self {
            Link::Ble(connected) => connected.session.heartbeat().await?,
            Link::Serial(connected) => connected.session.heartbeat().await?,
        };
        Ok(frame.cmd)
    }

    /// Send one request over whichever link is active.
    async fn request(&mut self, cmd: u8, data: &[u8]) -> Result<Vec<u8>, SessionError> {
        match self {
            Link::Ble(connected) => connected.session.request(cmd, data).await.map(|f| f.data),
            Link::Serial(connected) => connected.session.request(cmd, data).await.map(|f| f.data),
        }
    }

    /// Send one request with a single attempt over whichever link is active.
    async fn request_once(&mut self, cmd: u8, data: &[u8]) -> Result<(), SessionError> {
        match self {
            Link::Ble(connected) => connected.session.request_once(cmd, data).await.map(|_| ()),
            Link::Serial(connected) => connected.session.request_once(cmd, data).await.map(|_| ()),
        }
    }

    /// Send one one-way command over whichever link is active.
    async fn send(&mut self, cmd: u8, data: &[u8]) -> Result<(), SessionError> {
        match self {
            Link::Ble(connected) => connected.session.send(cmd, data).await,
            Link::Serial(connected) => connected.session.send(cmd, data).await,
        }
    }

    /// Query one `PrinterInfo` field over whichever link is active.
    async fn printer_info(&mut self, key: u8) -> Result<Frame, SessionError> {
        match self {
            Link::Ble(connected) => connected.session.printer_info(key).await,
            Link::Serial(connected) => connected.session.printer_info(key).await,
        }
    }

    /// Run the printer-driven firmware upload over whichever link is active.
    async fn firmware_upgrade(
        &mut self,
        image: &[u8],
        major: u8,
        minor: u8,
    ) -> Result<(), SessionError> {
        match self {
            Link::Ble(connected) => connected.session.firmware_upgrade(image, major, minor).await,
            Link::Serial(connected) => {
                connected.session.firmware_upgrade(image, major, minor).await
            }
        }
    }

    /// Print one page over whichever link is active.
    async fn print_job(
        &mut self,
        rows: &[Vec<u8>],
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        match self {
            Link::Ble(connected) => connected.session.print_job(rows, width, options).await,
            Link::Serial(connected) => connected.session.print_job(rows, width, options).await,
        }
    }

    /// Read the printer's key-function setting (`0x09`).
    async fn key_function(&mut self) -> Result<Vec<u8>, SessionError> {
        match self {
            Link::Ble(connected) => connected.session.key_function().await,
            Link::Serial(connected) => connected.session.key_function().await,
        }
    }

    /// Read the printer's paper-roll printing history (`0x52` pages).
    async fn printing_history(
        &mut self,
    ) -> Result<Vec<niimbot_protocol::payload::HistoryRecord>, SessionError> {
        match self {
            Link::Ble(connected) => connected.session.printing_history().await,
            Link::Serial(connected) => connected.session.printing_history().await,
        }
    }

    /// Print one 16-level grayscale page over whichever link is active.
    async fn print_gray_job(
        &mut self,
        levels: &[u8],
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        match self {
            Link::Ble(connected) => {
                connected.session.print_gray_job(levels, width, options).await
            }
            Link::Serial(connected) => {
                connected.session.print_gray_job(levels, width, options).await
            }
        }
    }

    /// Run one device action over whichever link is active.
    async fn run_device_command(&mut self, action: &DeviceAction) -> Result<DeviceResult, String> {
        match self {
            Link::Ble(connected) => run_device_command(connected, action).await,
            Link::Serial(connected) => run_device_command(connected, action).await,
        }
    }

    /// Close the link and describe the outcome.
    async fn disconnect(&mut self) -> String {
        match self {
            Link::Ble(connected) => match connected.session.transport_mut().close().await {
                Ok(()) => "disconnected".to_string(),
                Err(err) => format!("disconnected, but Bluetooth reported: {err}"),
            },
            Link::Serial(connected) => match connected.session.transport_mut().close().await {
                Ok(()) => "disconnected".to_string(),
                Err(err) => format!("disconnected, but the serial port reported: {err}"),
            },
        }
    }
}

/// Cache a freshly connected link, closing any previous connection first.
async fn store_link(state: &PrinterState, link: Link) {
    let mut guard = state.printer.lock().await;
    if let Some(mut previous) = guard.take() {
        let _ = previous.disconnect().await;
    }
    *guard = Some(link);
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

    // Best effort: capabilities give the printhead width and whether the
    // printer advertises the 16-level grayscale path (`0x20`).
    let _ = session.query_printhead_width().await;
    let gray_supported = session.gray_supported();
    let (model, serial_number) = query_model_and_serial(&mut session).await;

    let snapshot = PrinterStatus {
        address: address.clone(),
        name,
        protocol_version: Some(status.protocol_version.major),
        max_send_size: Some(status.max_send_size),
        message: status_message(&status),
        link: "ble".to_string(),
        model,
        serial_number,
        gray_supported,
    };

    store_link(
        &state,
        Link::Ble(ConnectedPrinter {
            session,
            status: snapshot.clone(),
        }),
    )
    .await;
    Ok(snapshot)
}

/// List the serial ports on this machine (`COM11`, `/dev/tty.*`, ...).
#[tauri::command]
fn list_serial_ports() -> Result<Vec<String>, String> {
    available_serial_ports().map_err(serial_error_message)
}

/// Result of probing a serial port with the NIIMBOT handshake.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct SerialProbe {
    model: Option<u16>,
    serial_number: Option<String>,
}

/// Open `port`, run the NIIMBOT handshake and read model + serial number.
/// Returns `None` when the port cannot be opened or does not answer.
async fn probe_serial_printer(port: &str) -> Option<SerialProbe> {
    let transport = SerialTransport::open(port).ok()?;
    let config = SessionConfig {
        timeout: SERIAL_PROBE_REQUEST_TIMEOUT,
        retries: 0,
        ..SessionConfig::default()
    };
    let mut session = PrinterSession::with_config(transport, config);
    let probe = async {
        session.connect().await.ok()?;
        let (model, serial_number) = query_model_and_serial(&mut session).await;
        (model.is_some() || serial_number.is_some()).then_some(SerialProbe {
            model,
            serial_number,
        })
    };
    let result = tokio::time::timeout(SERIAL_PROBE_TIMEOUT, probe)
        .await
        .ok()
        .flatten();
    let _ = session.transport_mut().close().await;
    result
}

/// List serial ports with their OS description and NIIMBOT handshake result.
///
/// Probing runs concurrently with a short per-port timeout. The port that is
/// already open uses its cached model/serial instead of being reopened.
#[tauri::command]
async fn list_serial_devices(
    state: State<'_, PrinterState>,
) -> Result<Vec<SerialDeviceInfo>, String> {
    list_serial_devices_in(&state).await
}

async fn list_serial_devices_in(state: &PrinterState) -> Result<Vec<SerialDeviceInfo>, String> {
    let details = available_serial_port_details().map_err(serial_error_message)?;
    let live = {
        let guard = state.printer.lock().await;
        match guard.as_ref() {
            Some(Link::Serial(connected)) => Some((
                connected.status.address.clone(),
                SerialProbe {
                    model: connected.status.model,
                    serial_number: connected.status.serial_number.clone(),
                },
            )),
            _ => None,
        }
    };
    let probes = details.into_iter().map(|detail| {
        let live = live.clone();
        async move {
            // Never handshake-probe the USB-CDC debug console: it speaks the
            // `#`/`test` text protocol, so the binary probe would be garbage
            // on its prompt and would hold the port for the probe window (a
            // concurrent `#20001` unlock then fails with "access denied").
            let probe = if is_console_port(detail.vid, detail.pid) {
                None
            } else {
                match live {
                    Some((ref port, ref probe)) if port == &detail.port_name => Some(probe.clone()),
                    _ => probe_serial_printer(&detail.port_name).await,
                }
            };
            let (niimbot_model, niimbot_serial) = match probe {
                Some(probe) => (probe.model, probe.serial_number),
                None => (None, None),
            };
            SerialDeviceInfo {
                port: detail.port_name,
                kind: detail.kind,
                description: detail.description,
                vid: detail.vid,
                pid: detail.pid,
                manufacturer: detail.manufacturer,
                product: detail.product,
                niimbot_model,
                niimbot_serial,
            }
        }
    });
    Ok(futures::future::join_all(probes).await)
}

/// Send a heartbeat over the active link to check that the printer still
/// answers. Errors when nothing is connected or the printer stays silent.
#[tauri::command]
async fn printer_heartbeat(state: State<'_, PrinterState>) -> Result<String, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    connected
        .heartbeat()
        .await
        .map(|cmd| format!("ok (0x{cmd:02x})"))
        .map_err(|err| format!("printer did not answer the heartbeat: {err}"))
}

/// Connect to a printer over a classic serial port, handshake, read its status
/// and cache the connection (replacing any previous one).
#[tauri::command]
async fn connect_serial(
    port: String,
    state: State<'_, PrinterState>,
) -> Result<PrinterStatus, String> {
    connect_serial_in(&state, &port).await
}

/// Core of [`connect_serial`], separate from Tauri state so it is testable.
async fn connect_serial_in(state: &PrinterState, port: &str) -> Result<PrinterStatus, String> {
    let port = port.trim().to_string();
    if port.is_empty() {
        return Err("serial port is empty; choose a port first".to_string());
    }
    let transport = SerialTransport::open(&port).map_err(serial_error_message)?;
    let mut session = PrinterSession::new(transport);

    if let Err(err) = session.connect().await {
        let _ = session.transport_mut().close().await;
        return Err(format!("Printer handshake failed over {port}: {err}"));
    }
    let status = match session.status().await {
        Ok(status) => status,
        Err(err) => {
            let _ = session.transport_mut().close().await;
            return Err(format!("Could not read printer status over {port}: {err}"));
        }
    };

    let _ = session.query_printhead_width().await;
    let gray_supported = session.gray_supported();
    let (model, serial_number) = query_model_and_serial(&mut session).await;

    let snapshot = PrinterStatus {
        address: port.clone(),
        name: Some(format!("Serial {port}")),
        protocol_version: Some(status.protocol_version.major),
        max_send_size: Some(status.max_send_size),
        message: status_message(&status),
        link: "serial".to_string(),
        model,
        serial_number,
        gray_supported,
    };

    store_link(
        state,
        Link::Serial(ConnectedPrinter {
            session,
            status: snapshot.clone(),
        }),
    )
    .await;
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
        Some(mut link) => link.disconnect().await,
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
    match connected.query_status().await {
        Ok(status) => {
            let cached = connected.status_mut();
            cached.protocol_version = Some(status.protocol_version.major);
            cached.max_send_size = Some(status.max_send_size);
            cached.message = status_message(&status);
        }
        Err(err) => {
            connected.status_mut().message = format!(
                "Printer did not answer the status query: {err}. The last known values are shown."
            );
        }
    }
    Ok(Some(connected.status().clone()))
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
    read_rfid_in(&state, tag.as_deref()).await
}

/// Core RFID read shared by the Tauri command and the MCP server.
pub(crate) async fn read_rfid_in(
    state: &PrinterState,
    tag: Option<&str>,
) -> Result<RfidInfo, String> {
    let ribbon = rfid_tag_kind(tag)?;
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    let (cmd, what) = if ribbon {
        (RFID_INFO2, "ribbon")
    } else {
        (RFID_INFO, "paper")
    };
    let data = connected.request(cmd, &[0x01]).await.map_err(|err| {
        match err {
            SessionError::NoResponseMapping(code) => format!(
                "no response opcode is mapped for 0x{code:02x}: the {what} RFID tag cannot be read by this transport build"
            ),
            other => format!("{what} RFID read failed: {other}"),
        }
    })?;
    Ok(parse_rfid(&data))
}

/// Disconnect helper shared by the Tauri command and the MCP server.
pub(crate) async fn disconnect_printer_in(state: &PrinterState) -> String {
    let mut guard = state.printer.lock().await;
    match guard.take() {
        Some(mut link) => link.disconnect().await,
        None => "not connected".to_string(),
    }
}

/// Cached printer snapshot without touching the link (for MCP status).
pub(crate) async fn printer_status_snapshot(state: &PrinterState) -> Option<PrinterStatus> {
    let guard = state.printer.lock().await;
    guard.as_ref().map(|link| link.status().clone())
}

/// Render a label JSON document into the packed 1-bit rows the printer takes.
///
/// The document is in physical label orientation; its `print_rotation`
/// (clockwise) turns it into the printer raster, where rows go along the label
/// and the row width spans the print head. The rotated width must fit the
/// head: narrower rasters are padded with white dots up to `head_width`
/// (the printer expects full-head rows, see `docs/d11pro_print_playbook.md`),
/// wider ones are a clear error.
fn prepare_label(json: &str, head_width: u16) -> Result<(Rendered, u16), String> {
    let document = Document::from_json_str(json).map_err(|err| err.to_string())?;
    let rendered = render(&document).map_err(|err| err.to_string())?;
    let rotated = rendered
        .rotate(document.print_rotation)
        .map_err(|err| format!("print rotation: {err}"))?;
    let width = u16::try_from(rotated.width_px).map_err(|_| {
        format!(
            "label is {} px wide, more than the printer protocol supports",
            rotated.width_px
        )
    })?;
    if width > head_width {
        return Err(format!(
            "the label is {width} dots wide after rotation, but the printhead is only {head_width} dots wide. \
             Rotate the design (the short side must run across the printhead) or lower the print resolution."
        ));
    }
    let padded = rotated
        .padded_to_width(u32::from(head_width))
        .map_err(|err| err.to_string())?;
    Ok((padded, head_width))
}

/// Run one print job with an upper time limit, so a silent link fails the job
/// instead of leaving the UI in "printing" forever.
async fn print_job_with_timeout(
    link: &mut Link,
    rows: &[Vec<u8>],
    width: u16,
    options: &PrintOptions,
) -> Result<(), String> {
    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();
    let outcome = tokio::time::timeout(PRINT_JOB_TIMEOUT, link.print_job(rows, width, options)).await;
    match outcome {
        Ok(Ok(())) => {
            #[cfg(debug_assertions)]
            eprintln!(
                "[niimbot] print job finished in {} ms ({} rows, {} dots wide)",
                started.elapsed().as_millis(),
                rows.len(),
                width
            );
            Ok(())
        }
        Ok(Err(err)) => Err(format!("print failed: {err}")),
        Err(_) => Err(format!(
            "print timed out after {} s; check the printer, then disconnect and reconnect",
            PRINT_JOB_TIMEOUT.as_secs()
        )),
    }
}

/// Run one 16-level grayscale job with the same upper time limit.
async fn print_gray_job_with_timeout(
    link: &mut Link,
    levels: &[u8],
    width: u16,
    options: &PrintOptions,
) -> Result<(), String> {
    let outcome =
        tokio::time::timeout(PRINT_JOB_TIMEOUT, link.print_gray_job(levels, width, options)).await;
    match outcome {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(format!("grayscale print failed: {err}")),
        Err(_) => Err(format!(
            "grayscale print timed out after {} s; check the printer, then disconnect and reconnect",
            PRINT_JOB_TIMEOUT.as_secs()
        )),
    }
}

// ---------------------------------------------------------------------------
// USB-CDC console `#20001` R5 RFID unlock (D11 Pro 4.28)
// ---------------------------------------------------------------------------

/// Identity the `#20001` console unlock line is built from (`PrinterInfo`
/// `0x08` model id, `0x0b` serial number, `0x0c` hardware version).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConsoleUnlockPlan {
    /// Line sent to the USB-CDC console, without CRLF
    /// (`#20001 V04.01,D11_Pro-IB27010469*`).
    pub line: String,
    /// Device name `<model prefix><serial>` (`D11_Pro-IB27010469`).
    pub name: String,
    /// Hardware version (`[4, 1]` → `V04.01`).
    pub hardware_version: [u8; 2],
    /// Model prefix from the console table, when the name carries one.
    pub model_prefix: Option<String>,
}

/// Reply of the USB-CDC console to the `#20001` unlock line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConsoleUnlockResult {
    /// Line sent, without CRLF.
    pub line: String,
    /// Reply line (`#20001:1*38#`).
    pub reply: String,
    /// True when the reply was `#20001:1` with a matching `*NN#` checksum.
    pub accepted: bool,
}

/// Build the `#20001` unlock line from the connected printer's own identity.
///
/// The line only works on the D11 Pro family: the name needs the model prefix
/// (`D11_Pro-...`, `D11_H-`, `Fust_H-`, `D11S_H-`) and 10 trailing `[A-Z0-9]`
/// characters, and the hardware version must be `4.x`. A bare serial is
/// accepted by the firmware but renames the printer, so the prefix is required.
async fn console_unlock_plan<B: Transport, S: Transport>(
    link: &mut Link<B, S>,
) -> Result<ConsoleUnlockPlan, String> {
    let model_frame = link
        .printer_info(0x08)
        .await
        .map_err(|err| format!("PrinterInfo 0x08 (model id): {err}"))?;
    let model = parse_model_id_response(&model_frame.data)
        .ok_or_else(|| format!("unexpected model id reply {:02x?}", model_frame.data))?;
    let serial_frame = link
        .printer_info(0x0b)
        .await
        .map_err(|err| format!("PrinterInfo 0x0b (serial number): {err}"))?;
    let serial = String::from_utf8_lossy(&serial_frame.data)
        .trim_matches(|ch: char| ch == '\0' || ch.is_whitespace())
        .to_string();
    let hw_frame = link
        .printer_info(0x0c)
        .await
        .map_err(|err| format!("PrinterInfo 0x0c (hardware version): {err}"))?;
    let hw = parse_hardware_version_response(&hw_frame.data)
        .ok_or_else(|| format!("unexpected hardware version reply {:02x?}", hw_frame.data))?;
    let name = console::console_name(model, &serial).map_err(|err| err.to_string())?;
    let line = console::unlock_line(hw, &name).map_err(|err| err.to_string())?;
    Ok(ConsoleUnlockPlan {
        line,
        model_prefix: console::name_model_prefix(&name).map(str::to_string),
        name,
        hardware_version: [hw.0, hw.1],
    })
}

/// Interpret one console reply line for a sent `#20001` line.
fn parse_unlock_outcome(
    port: &str,
    line: &str,
    reply: &str,
) -> Result<ConsoleUnlockResult, String> {
    let accepted = console::parse_unlock_reply(reply).ok_or_else(|| {
        format!(
            "unexpected reply from console {port}: {reply:?} \
             (expected #20001:1*NN# or #20001:0*NN#)"
        )
    })?;
    Ok(ConsoleUnlockResult {
        line: line.to_string(),
        reply: reply.to_string(),
        accepted,
    })
}

/// USB VID of the D11 Pro USB-CDC debug console (`USB Serial Device`).
pub const CONSOLE_USB_VID: u16 = 0x3513;
/// USB PID of the D11 Pro USB-CDC debug console.
pub const CONSOLE_USB_PID: u16 = 0x0001;

/// Whether a serial port is the D11 Pro USB-CDC debug console.
///
/// Such a port speaks the `#`/`test` text console, not the NIIMBOT frame
/// protocol, so the serial-port list must never open it for a handshake
/// probe: the probe would write binary to the console and briefly hold the
/// port, making a concurrent `#20001` unlock fail with "access denied".
fn is_console_port(vid: Option<u16>, pid: Option<u16>) -> bool {
    vid == Some(CONSOLE_USB_VID) && pid == Some(CONSOLE_USB_PID)
}

/// Open the USB-CDC console port, retrying briefly: another program (or a
/// stale probe) can hold the port for a moment and Windows then reports
/// "access denied".
async fn open_console_port(port: &str) -> Result<niimbot_transport::UsbConsole, String> {
    let mut last = None;
    for attempt in 0..5 {
        match niimbot_transport::UsbConsole::open(port) {
            Ok(console) => return Ok(console),
            Err(err) => {
                last = Some(err);
                if attempt < 4 {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    }
    let reason = last.map(|err| err.to_string()).unwrap_or_default();
    Err(format!(
        "{reason}. If another program (serial terminal, firmware tool, CLI) is using \
         {port}, close it and retry; the USB-CDC console is a separate port from the \
         printer link (USB VID:PID 3513:0001)"
    ))
}

/// Send one `#20001` line to the USB-CDC console port and parse the reply.
///
/// The console is a separate USB CDC ACM port (D11 Pro: `USB Serial Device`,
/// VID:PID `3513:0001`, 115200 8N1, DTR/RTS on), so it never conflicts with
/// the active SPP/BLE printer link. It sets the R5 RFID bypass flag
/// `[0x207EC+0xB]`, which the firmware clears at PrintEnd and on power-off —
/// the line is therefore re-sent before every print job.
async fn send_console_unlock(port: &str, line: &str) -> Result<ConsoleUnlockResult, String> {
    let port = port.trim();
    if port.is_empty() {
        return Err("the USB-CDC console port is empty".to_string());
    }
    let mut console = open_console_port(port).await?;
    let reply = console
        .send_command(line, niimbot_transport::CONSOLE_COMMAND_TIMEOUT)
        .map_err(|err| err.to_string())?;
    parse_unlock_outcome(port, line, &reply)
}

/// Send the unlock line and fail when the console replied `#20001:0`.
async fn apply_console_unlock(
    port: &str,
    plan: &ConsoleUnlockPlan,
) -> Result<ConsoleUnlockResult, String> {
    let outcome = send_console_unlock(port, &plan.line).await?;
    if !outcome.accepted {
        return Err(format!(
            "the console rejected {:?} with {:?} (#20001:0): the device name needs the model \
             prefix (D11_Pro-) and 10 trailing [A-Z0-9] characters, and the hardware version \
             must be V04.xx",
            outcome.line, outcome.reply
        ));
    }
    Ok(outcome)
}

/// Build the `#20001` line from the connected printer and send it. Used before
/// every print job, because PrintEnd clears the flag.
async fn unlock_before_print(link: &mut Link, port: &str) -> Result<ConsoleUnlockResult, String> {
    let plan = console_unlock_plan(link).await?;
    apply_console_unlock(port, &plan).await
}

/// Dry run: build and return the `#20001` unlock line for the connected
/// printer without opening the console port.
#[tauri::command]
async fn console_unlock_line(state: State<'_, PrinterState>) -> Result<ConsoleUnlockPlan, String> {
    console_unlock_line_in(&state).await
}

/// Core of [`console_unlock_line`].
pub(crate) async fn console_unlock_line_in(
    state: &PrinterState,
) -> Result<ConsoleUnlockPlan, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    console_unlock_plan(connected).await
}

/// Send the `#20001` unlock line to the USB-CDC console port now.
#[tauri::command]
async fn unlock_rfid(
    console_port: String,
    state: State<'_, PrinterState>,
) -> Result<ConsoleUnlockResult, String> {
    unlock_rfid_in(&state, &console_port).await
}

/// Core of [`unlock_rfid`].
pub(crate) async fn unlock_rfid_in(
    state: &PrinterState,
    console_port: &str,
) -> Result<ConsoleUnlockResult, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    unlock_before_print(connected, console_port).await
}

/// Largest preview PNG returned to the frontend; labels above this are still
/// printable but keep the schematic preview instead of moving huge payloads.
const MAX_PREVIEW_BYTES: u32 = 4_000_000;

/// Validated firmware image information returned to the UI / MCP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FirmwareInfo {
    /// Selected file path.
    pub path: String,
    /// Version label (e.g. `4.28`).
    pub version: String,
    /// Raw little-endian header version field (428 for 4.28).
    pub version_raw: u16,
    /// Target major version byte sent in StartFirmwareUpgrade.
    pub major: u8,
    /// Target minor version byte.
    pub minor: u8,
    /// Header device model id (D11 Pro family = 528).
    pub model_id: u16,
    /// Payload bytes.
    pub payload_len: usize,
    /// Total file bytes.
    pub total_len: usize,
    /// Number of 200-byte chunks.
    pub chunks: usize,
    /// CRC32 of the whole file, uppercase hex (`49C96124`).
    pub whole_crc32: String,
    /// Whether this is a recognized shared D11_H/D11_Pro model id.
    pub d11_pro_family: bool,
}

fn read_firmware_input(path: &str) -> Result<(FirmwareInfo, FirmwarePlan, Vec<u8>), String> {
    let data = std::fs::read(path).map_err(|err| format!("reading firmware image {path}: {err}"))?;
    let plan = plan_image(&data).map_err(|err| err.to_string())?;
    let info = FirmwareInfo {
        path: path.to_string(),
        version: format!("{}.{:02}", plan.major, plan.minor),
        version_raw: plan.version_raw,
        major: plan.major,
        minor: plan.minor,
        model_id: plan.model_id,
        payload_len: plan.payload_len,
        total_len: plan.total_len,
        chunks: plan.chunks,
        whole_crc32: format!("{:08X}", plan.whole_crc32),
        d11_pro_family: matches!(plan.model_id, 528 | 531),
    };
    Ok((info, plan, data))
}

/// Validate a local `0x18` firmware file without contacting the printer.
#[tauri::command]
fn validate_firmware(path: String) -> Result<FirmwareInfo, String> {
    read_firmware_input(&path).map(|(info, _plan, _data)| info)
}

/// Flash a validated firmware image over the active printer connection.
///
/// Refuses on model/major-version/download-guard mismatches unless `force`
/// is true. Returns a short human-readable result; the printer normally
/// restarts or powers off after the commit.
#[tauri::command]
async fn flash_firmware(
    path: String,
    force: Option<bool>,
    state: State<'_, PrinterState>,
) -> Result<String, String> {
    flash_firmware_in(&state, &path, force.unwrap_or(false)).await
}

/// Core shared by the Tauri command and the MCP server.
pub(crate) async fn flash_firmware_in(
    state: &PrinterState,
    path: &str,
    force: bool,
) -> Result<String, String> {
    let (info, plan, data) = read_firmware_input(path)?;
    let mut guard = state.printer.lock().await;
    let Some(link) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    let model = link
        .printer_info(0x08)
        .await
        .ok()
        .and_then(|frame| parse_model_id_response(&frame.data));
    let version = link
        .printer_info(0x09)
        .await
        .ok()
        .and_then(|frame| parse_software_version_response(&frame.data));
    let warnings = check_compatibility(&plan, model, version, force)?;
    link.firmware_upgrade(&data, plan.major, plan.minor)
        .await
        .map_err(|err| format!("firmware upgrade failed: {err}"))?;
    let mut message = format!(
        "Firmware {} committed (model {}, {} bytes, {} chunks, CRC32 {}). The printer may restart or power off; power-cycle it and verify the version.",
        info.version, info.model_id, info.total_len, info.chunks, info.whole_crc32
    );
    for warning in warnings {
        message.push_str(" Warning: ");
        message.push_str(&warning);
    }
    Ok(message)
}

/// One PDF page rasterized to a PNG data URL for the editor's image element.
#[derive(Debug, Clone, Serialize)]
pub struct PdfPageImage {
    /// `data:image/png;base64,...` of the rendered page.
    pub data_url: String,
    /// Zero-based index of the rendered page.
    pub page_index: u32,
    /// Total pages in the PDF (0 when unknown on the external fallback).
    pub page_count: u32,
    /// Raster width in pixels.
    pub width_px: u32,
    /// Raster height in pixels.
    pub height_px: u32,
}

/// Default raster width for an imported PDF page.
const PDF_RASTER_WIDTH: u32 = 1400;

/// Parse the dimensions from a PNG IHDR header.
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        Some((w, h))
    } else {
        None
    }
}

/// Rasterize one page of a PDF file (`page` is zero-based) to a PNG data URL.
///
/// On Windows this uses the built-in `Windows.Data.Pdf` renderer; elsewhere it
/// shells out to `pdftoppm` or `mutool` when one is on `PATH`.
#[tauri::command]
async fn rasterize_pdf_page(
    path: String,
    page: Option<u32>,
    width: Option<u32>,
) -> Result<PdfPageImage, String> {
    let path = PathBuf::from(path.trim());
    if !path.is_file() {
        return Err(format!("PDF file not found: {}", path.display()));
    }
    let page_index = page.unwrap_or(0);
    let target_width = width.unwrap_or(PDF_RASTER_WIDTH).clamp(64, 4000);
    tauri::async_runtime::spawn_blocking(move || {
        rasterize_pdf_path(&path, page_index, target_width)
    })
    .await
    .map_err(|err| format!("PDF import task failed: {err}"))?
}

fn rasterize_pdf_path(path: &Path, page_index: u32, width: u32) -> Result<PdfPageImage, String> {
    use base64::Engine as _;

    let (png, page_count) = rasterize_pdf_bytes(path, page_index, width)?;
    let (width_px, height_px) =
        png_dimensions(&png).ok_or_else(|| "PDF renderer returned invalid PNG data".to_string())?;
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    );
    Ok(PdfPageImage {
        data_url,
        page_index,
        page_count,
        width_px,
        height_px,
    })
}

#[cfg(windows)]
fn rasterize_pdf_bytes(path: &Path, page_index: u32, width: u32) -> Result<(Vec<u8>, u32), String> {
    use futures::executor::block_on;
    use std::future::IntoFuture;
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapEncoder;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let win_err =
        |stage: &str, err: windows::core::Error| format!("Windows.Data.Pdf {stage} failed: {err}");
    let path_str = path
        .to_str()
        .ok_or_else(|| "PDF path is not UTF-8".to_string())?;
    let file = block_on(
        StorageFile::GetFileFromPathAsync(&HSTRING::from(path_str))
            .map_err(|e| win_err("open file", e))?
            .into_future(),
    )
    .map_err(|e| win_err("load file", e))?;
    let document = block_on(
        PdfDocument::LoadFromFileAsync(&file)
            .map_err(|e| win_err("load", e))?
            .into_future(),
    )
    .map_err(|e| win_err("load", e))?;
    let page_count = document.PageCount().map_err(|e| win_err("page count", e))?;
    if page_index >= page_count {
        return Err(format!(
            "PDF has {page_count} page(s); page {} was requested",
            page_index + 1
        ));
    }
    let page = document.GetPage(page_index).map_err(|e| win_err("page", e))?;
    let size = page.Size().map_err(|e| win_err("page size", e))?;
    if size.Width <= 0.0 || size.Height <= 0.0 {
        return Err("PDF page has no size".to_string());
    }
    let dest_width = width.max(1);
    let dest_height = ((size.Height / size.Width) * dest_width as f32)
        .round()
        .max(1.0) as u32;
    if dest_height > 16_000 {
        return Err(format!("PDF page raster is too tall ({dest_height} rows)"));
    }
    let options = PdfPageRenderOptions::new().map_err(|e| win_err("options", e))?;
    options
        .SetDestinationWidth(dest_width)
        .map_err(|e| win_err("width", e))?;
    options
        .SetDestinationHeight(dest_height)
        .map_err(|e| win_err("height", e))?;
    options
        .SetBitmapEncoderId(
            BitmapEncoder::PngEncoderId().map_err(|e| win_err("PNG encoder", e))?,
        )
        .map_err(|e| win_err("encoder", e))?;
    let stream = InMemoryRandomAccessStream::new().map_err(|e| win_err("stream", e))?;
    block_on(
        page.RenderWithOptionsToStreamAsync(&stream, &options)
            .map_err(|e| win_err("render", e))?
            .into_future(),
    )
    .map_err(|e| win_err("render", e))?;
    let total = stream.Size().map_err(|e| win_err("size", e))?;
    if total == 0 || total > 32 * 1024 * 1024 {
        return Err(format!(
            "Windows.Data.Pdf produced an invalid PNG size ({total} bytes)"
        ));
    }
    let input = stream
        .GetInputStreamAt(0)
        .map_err(|e| win_err("rewind", e))?;
    let reader = DataReader::CreateDataReader(&input).map_err(|e| win_err("reader", e))?;
    let loaded = block_on(
        reader
            .LoadAsync(total as u32)
            .map_err(|e| win_err("read", e))?
            .into_future(),
    )
    .map_err(|e| win_err("read", e))?;
    let mut bytes = vec![0u8; loaded as usize];
    reader
        .ReadBytes(&mut bytes)
        .map_err(|e| win_err("read bytes", e))?;
    Ok((bytes, page_count))
}

#[cfg(not(windows))]
fn find_program(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect())
        .unwrap_or_default();
    // A Finder-launched macOS app gets a minimal PATH; look in Homebrew's
    // standard prefixes too (pdftoppm/mutool are usually installed there).
    #[cfg(target_os = "macos")]
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        let dir = PathBuf::from(extra);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs.into_iter()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(not(windows))]
fn rasterize_pdf_bytes(path: &Path, page_index: u32, width: u32) -> Result<(Vec<u8>, u32), String> {
    use std::process::Command;

    let dir = std::env::temp_dir().join(format!("niimbot-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let result = (|| {
        let out = dir.join("page");
        let page = (page_index + 1).to_string();
        let status = if let Some(pdftoppm) = find_program("pdftoppm") {
            Command::new(pdftoppm)
                .args(["-png", "-r", "150", "-f", &page, "-l", &page, "-singlefile"])
                .arg(path)
                .arg(&out)
                .status()
        } else if let Some(mutool) = find_program("mutool") {
            Command::new(mutool)
                .arg("draw")
                .arg("-o")
                .arg(out.with_extension("png"))
                .arg("-r")
                .arg("150")
                .arg(path)
                .arg(&page)
                .status()
        } else {
            return Err(
                "PDF import needs Windows.Data.Pdf (Windows) or pdftoppm/mutool on PATH".to_string(),
            );
        }
        .map_err(|e| format!("cannot run PDF rasterizer: {e}"))?;
        if !status.success() {
            return Err(format!("PDF rasterizer failed ({status})"));
        }
        let png = std::fs::read(out.with_extension("png"))
            .map_err(|e| format!("cannot read rasterized page: {e}"))?;
        let _ = width;
        Ok((png, 0u32))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

mod mcp;

/// Render the document in its physical (unrotated landscape) canvas
/// orientation to PNG base64 bytes (no data URL prefix).
pub(crate) fn preview_png_base64(json: &str) -> Result<String, String> {
    use base64::Engine as _;
    let document = Document::from_json_str(json).map_err(|err| err.to_string())?;
    let rendered = render(&document).map_err(|err| err.to_string())?;
    if rendered.width_px.saturating_mul(rendered.height_px) > MAX_PREVIEW_BYTES {
        return Err("label too large for a live preview".to_string());
    }
    let png = rendered.to_png_bytes().map_err(|err| err.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(png))
}

/// Render the document in its physical (unrotated landscape) canvas
/// orientation as a PNG data URL for the Print tab's real preview.
#[tauri::command]
fn render_label_preview(json: String) -> Result<String, String> {
    Ok(format!(
        "data:image/png;base64,{}",
        preview_png_base64(&json)?
    ))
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
///
/// `console_port` is the USB-CDC debug console port (e.g. `COM5`): when set,
/// the `#20001` RFID unlock line is sent before the job so the D11 Pro R5
/// lock is bypassed even without a readable tag or with a used-up counter
/// (the flag is cleared at PrintEnd, so it is sent for every job — this
/// applies to the 16-level grayscale path as well).
#[tauri::command]
async fn print_label(
    json: String,
    gray: Option<bool>,
    console_port: Option<String>,
    state: State<'_, PrinterState>,
) -> Result<String, String> {
    print_label_mode(
        &state,
        json,
        gray.unwrap_or(false),
        console_port.as_deref(),
    )
    .await
}

/// Core single-label 1-bit print shared by the Tauri command default and the MCP server.
pub(crate) async fn print_label_in(
    state: &PrinterState,
    json: String,
) -> Result<String, String> {
    print_label_mode(state, json, false, None).await
}

/// Print one label, optionally through the 16-level grayscale path.
///
/// The grayscale path is only used when the printer advertised it in its
/// capabilities (`0xAF` field `0x20`, cached as `gray_supported`); the PrintStart
/// page color is set to `3` (grayscale) and the raster is rotated by the
/// document's `print_rotation` and padded to the printhead width like the
/// 1-bit path.
///
/// When `console_port` is set, the `#20001` unlock line is sent over the
/// USB-CDC console before the job on **both** paths (the R5 flag is cleared
/// at PrintEnd, so a fresh unlock is needed per job).
async fn print_label_mode(
    state: &PrinterState,
    json: String,
    gray: bool,
    console_port: Option<&str>,
) -> Result<String, String> {
    let options = saved_print_options(state).await;
    // Read the head width first so rendering stays off the printer lock.
    let (head_width, gray_supported) = {
        let guard = state.printer.lock().await;
        let Some(link) = guard.as_ref() else {
            return Err("not connected".to_string());
        };
        (link.printhead_width(), link.gray_supported())
    };

    if gray {
        if gray_supported != Some(true) {
            return Err(
                "the connected printer does not advertise 16-level grayscale support".to_string(),
            );
        }
        let document = Document::from_json_str(&json).map_err(|err| err.to_string())?;
        let rendered = render_gray(&document).map_err(|err| err.to_string())?;
        let rotated = rendered
            .rotate(document.print_rotation)
            .map_err(|err| format!("print rotation: {err}"))?;
        let width = u16::try_from(rotated.width_px).map_err(|_| {
            format!(
                "label is {} px wide, more than the printer protocol supports",
                rotated.width_px
            )
        })?;
        if width > head_width {
            return Err(format!(
                "the label is {width} dots wide after rotation, but the printhead is only {head_width} dots wide. \
                 Rotate the design (the short side must run across the printhead) or lower the print resolution."
            ));
        }
        let padded: GrayRendered = rotated
            .padded_to_width(u32::from(head_width))
            .map_err(|err| err.to_string())?;
        let mut gray_options = options;
        // PrintStart page color 3 selects the 16-level grayscale path.
        gray_options.page_color = 3;
        if !matches!(gray_options.print_start_variant, 7 | 9) {
            gray_options.print_start_variant = 9;
        }

        let mut guard = state.printer.lock().await;
        let Some(connected) = guard.as_mut() else {
            return Err("not connected".to_string());
        };
        if let Some(port) = console_port {
            unlock_before_print(connected, port).await?;
        }
        print_gray_job_with_timeout(connected, &padded.levels, head_width, &gray_options).await?;
        return Ok(format!(
            "printed {} rows at {} px (16-level gray)",
            padded.height_px, padded.width_px
        ));
    }

    let (rendered, width) = prepare_label(&json, head_width)?;

    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    if let Some(port) = console_port {
        unlock_before_print(connected, port).await?;
    }
    print_job_with_timeout(connected, &rendered.rows, width, &options).await?;
    Ok(print_summary(&rendered, 1))
}

/// One paper-roll record from the printer's printing history (`0x52`/`0x62`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrintingHistoryRecord {
    /// Paper RFID UUID as 16 uppercase hex digits.
    pub uuid: String,
    /// Roll capacity (same units as RfidInfo capacity).
    pub capacity: u16,
    /// Consumed labels (same units as RfidInfo used).
    pub used: u16,
}

/// Read the printer's per-roll printing history.
#[tauri::command]
async fn read_printing_history(
    state: State<'_, PrinterState>,
) -> Result<Vec<PrintingHistoryRecord>, String> {
    read_printing_history_in(&state).await
}

/// Core of [`read_printing_history`].
pub(crate) async fn read_printing_history_in(
    state: &PrinterState,
) -> Result<Vec<PrintingHistoryRecord>, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    let records = connected
        .printing_history()
        .await
        .map_err(|err| format!("printing history failed: {err}"))?;
    Ok(records
        .into_iter()
        .map(|record| PrintingHistoryRecord {
            uuid: record
                .uuid
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect(),
            capacity: record.capacity,
            used: record.used,
        })
        .collect())
}

/// Key-function readout from the printer (`0x09` -> `0x0A`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyFunctionInfo {
    /// Raw response payload as lowercase hex (D11 Pro: `0100`).
    pub raw: String,
    /// First payload byte: key id (1 on the D11 Pro).
    pub key: u8,
    /// Second payload byte: function value (0 on the D11 Pro).
    pub function: u8,
}

/// Read the printer's key-function setting (read-only; no setter exists in 4.28).
#[tauri::command]
async fn read_key_function(state: State<'_, PrinterState>) -> Result<KeyFunctionInfo, String> {
    read_key_function_in(&state).await
}

/// Core of [`read_key_function`].
pub(crate) async fn read_key_function_in(state: &PrinterState) -> Result<KeyFunctionInfo, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    let data = connected
        .key_function()
        .await
        .map_err(|err| format!("key function query failed: {err}"))?;
    Ok(KeyFunctionInfo {
        raw: data.iter().map(|byte| format!("{byte:02x}")).collect(),
        key: data.first().copied().unwrap_or(0),
        function: data.get(1).copied().unwrap_or(0),
    })
}

/// Print several label documents in order, `copies` times each (default 1).
///
/// Returns one message per label. A label that fails to parse or render is
/// reported in place and does not stop the batch; the first printer failure
/// stops it and the error keeps the partial results.
///
/// When `console_port` is set, the `#20001` RFID unlock line is re-sent over
/// the USB-CDC console before every printed copy (the flag is cleared at
/// PrintEnd, so one unlock covers exactly one print job).
#[tauri::command]
async fn print_batch(
    labels: Vec<String>,
    copies: Option<u8>,
    console_port: Option<String>,
    state: State<'_, PrinterState>,
) -> Result<Vec<String>, String> {
    if labels.is_empty() {
        return Ok(Vec::new());
    }
    let copies = copies.unwrap_or(1).max(1);
    let options = saved_print_options(&state).await;
    // Read the head width first so rendering stays off the printer lock.
    let head_width = {
        let guard = state.printer.lock().await;
        let Some(link) = guard.as_ref() else {
            return Err("not connected".to_string());
        };
        link.printhead_width()
    };
    // Rendering does not touch the printer: do it before taking the lock.
    let prepared: Vec<Result<(Rendered, u16), String>> = labels
        .iter()
        .map(|json| prepare_label(json, head_width))
        .collect();

    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };

    // The unlock line only depends on the printer identity: build it once and
    // re-send it before each print job (PrintEnd clears the flag).
    let unlock_plan = match console_port.as_deref() {
        Some(_) if prepared.iter().any(Result::is_ok) => {
            Some(console_unlock_plan(connected).await?)
        }
        _ => None,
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
            if let (Some(port), Some(plan)) = (console_port.as_deref(), unlock_plan.as_ref()) {
                if let Err(err) = apply_console_unlock(port, plan).await {
                    return Err(format!(
                        "label {} (copy {}/{}): {err}. Partial results: {}",
                        index + 1,
                        copy + 1,
                        copies,
                        partial_results(&messages)
                    ));
                }
            }
            if let Err(err) =
                print_job_with_timeout(connected, &rendered.rows, *width, &options).await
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
async fn send_printer_command<B: Transport, S: Transport>(
    connected: &mut Link<B, S>,
    command: &PrinterCommand,
) -> Result<(), String> {
    let opcode = command.opcode;
    // One attempt only: a silent/unsupported setting must not block the rest.
    match connected.request_once(opcode, &command.payload).await {
        Ok(()) => Ok(()),
        Err(SessionError::NoResponseMapping(_)) => connected
            .send(opcode, &command.payload)
            .await
            .map_err(|err| format!("0x{opcode:02x}: {err}")),
        Err(err) => Err(format!("0x{opcode:02x}: {err}")),
    }
}

/// Unsupported optional settings (the printer silently ignores them) are
/// reported but do not fail the whole configuration.
fn is_unsupported_setting(err: &str) -> bool {
    err.contains("no response")
}

/// Apply print settings on the connected printer and optionally print a test page.
///
/// Errors with `not connected` when no printer is connected. Settings the
/// model does not answer (e.g. SetPrintSpeed `0x22` on the D11 Pro) are
/// skipped; the result string lists them.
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
    let mut sent = 0usize;
    let mut skipped: Vec<String> = Vec::new();
    for command in &plan {
        match send_printer_command(connected, command).await {
            Ok(()) => sent += 1,
            Err(err) if is_unsupported_setting(&err) => {
                skipped.push(format!("0x{:02x}", command.opcode));
            }
            Err(err) => return Err(err),
        }
    }
    drop(guard);
    {
        let mut saved = state.settings.lock().await;
        if let Some(v) = settings.density {
            saved.density = Some(v);
        }
        if let Some(v) = settings.speed {
            saved.speed = Some(v);
        }
        if let Some(v) = settings.label_type {
            saved.label_type = Some(v);
        }
        if let Some(v) = settings.print_mode {
            saved.print_mode = Some(v);
        }
    }
    if skipped.is_empty() {
        Ok(format!("sent {sent} setting command(s)"))
    } else {
        Ok(format!(
            "sent {sent} setting command(s); not supported by this printer: {}",
            skipped.join(", ")
        ))
    }
}

// ---------------------------------------------------------------------------
// Device settings (calibration, paper info, usage, shutdown, volume)
// ---------------------------------------------------------------------------

/// SetAutoShutdownTime request.
const SET_AUTO_SHUTDOWN: u8 = 0x27;
/// SetVolumeLevel request.
const SET_VOLUME: u8 = 0x2E;
/// LabelPositioningCalibration request.
const CALIBRATION: u8 = 0x8E;
/// GetPaperInfo request.
const GET_PAPER_INFO: u8 = 0x59;
/// PrinterUsage request.
const PRINTER_USAGE: u8 = 0x19;
/// PrinterInfo request; the response opcode is `0x40 + type`.
const PRINTER_INFO: u8 = 0x40;
/// GetPrintTimes request (RFID success counters, `0x64` reply).
const GET_PRINT_TIMES: u8 = 0x54;
/// SoundSettings request (`0x68` reply; mode 1 set / mode 2 get, target 1/2).
const SOUND_SETTINGS: u8 = 0x58;
/// PrinterReset request (`0x38` reply; settings reset + persist, no reboot on 4.28).
const PRINTER_RESET: u8 = 0x28;

/// A maintenance action requested by the Device dialog.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeviceAction {
    /// Feed and measure a label (`0x8e`).
    Calibrate,
    /// Current paper geometry from the RFID tag (`0x59`).
    PaperInfo,
    /// Lifetime label counters (`0x19`).
    Usage,
    /// RFID success counters (`0x54` → `0x64`; two u16 counters).
    Times,
    /// Auto power-off timer, 1-4 (`0x27`).
    AutoShutdown { value: u8 },
    /// Speaker volume (`0x2e`).
    Volume { value: u8 },
    /// Sound settings (`0x58` → `0x68`): target `1` Bluetooth / `2` power-on;
    /// `value` `Some` sets on/off, `None` reads the current flag.
    Sound { target: u8, value: Option<bool> },
    /// Print the printer's self-test page (`0x5a`).
    TestPage,
    /// Printer settings reset + persist (`0x28` → `0x38`; no reboot on 4.28).
    Reset,
    /// Firmware version (`0x40` type `0x09`).
    Firmware,
    /// Serial number (`0x40` type `0x0b`).
    Serial,
}

impl DeviceAction {
    /// Stable id used in the result and by the UI.
    fn id(&self) -> &'static str {
        match self {
            Self::Calibrate => "calibrate",
            Self::PaperInfo => "paper_info",
            Self::Usage => "usage",
            Self::Times => "times",
            Self::AutoShutdown { .. } => "auto_shutdown",
            Self::Volume { .. } => "volume",
            Self::Sound { .. } => "sound",
            Self::TestPage => "test_page",
            Self::Reset => "reset",
            Self::Firmware => "firmware",
            Self::Serial => "serial",
        }
    }
}

/// Request opcode, payload and the response opcode to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DeviceCommand {
    opcode: u8,
    payload: Vec<u8>,
    expected: u8,
}

/// Map a device action to its protocol command (payloads per the community wiki).
fn device_command(action: &DeviceAction) -> Result<DeviceCommand, String> {
    let command = |opcode: u8, payload: Vec<u8>, expected: u8| DeviceCommand {
        opcode,
        payload,
        expected,
    };
    match action {
        DeviceAction::Calibrate => Ok(command(CALIBRATION, vec![0x01], CALIBRATION + 1)),
        DeviceAction::PaperInfo => Ok(command(GET_PAPER_INFO, vec![0x01], GET_PAPER_INFO + 0x10)),
        DeviceAction::Usage => Ok(command(PRINTER_USAGE, vec![0x01], PRINTER_USAGE)),
        DeviceAction::Times => Ok(command(GET_PRINT_TIMES, vec![0x01], GET_PRINT_TIMES + 0x10)),
        DeviceAction::AutoShutdown { value } => {
            if !(1..=4).contains(value) {
                return Err(format!("auto-shutdown value {value} is outside 1-4"));
            }
            Ok(command(SET_AUTO_SHUTDOWN, vec![*value], SET_AUTO_SHUTDOWN + 0x10))
        }
        DeviceAction::Volume { value } => Ok(command(SET_VOLUME, vec![*value], SET_VOLUME + 0x10)),
        DeviceAction::Sound { target, value } => {
            if !(1..=2).contains(target) {
                return Err(format!(
                    "sound target {target} is outside 1-2 (1 = Bluetooth, 2 = power-on)"
                ));
            }
            let payload = match value {
                Some(on) => vec![0x01, *target, u8::from(*on)],
                None => vec![0x02, *target, 0x00],
            };
            Ok(command(SOUND_SETTINGS, payload, SOUND_SETTINGS + 0x10))
        }
        DeviceAction::TestPage => Ok(command(PRINT_TEST_PAGE, vec![0x01], PRINT_TEST_PAGE + 0x10)),
        DeviceAction::Reset => Ok(command(PRINTER_RESET, vec![0x01], PRINTER_RESET + 0x10)),
        DeviceAction::Firmware => Ok(command(PRINTER_INFO, vec![0x09], PRINTER_INFO + 0x09)),
        DeviceAction::Serial => Ok(command(PRINTER_INFO, vec![0x0b], PRINTER_INFO + 0x0b)),
    }
}

/// Reply from one device action, parsed for the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceResult {
    /// Action id (see [`DeviceAction::id`]).
    pub action: String,
    /// Request opcode that was sent.
    pub opcode: u8,
    /// Whether the printer answered at all.
    pub responded: bool,
    /// Response payload as spaced lowercase hex; empty when unanswered.
    pub raw: String,
    /// Parsed fields by stable name (`firmware`, `serial`, `width_mm`, ...).
    pub values: BTreeMap<String, String>,
}

fn be_u16_at(data: &[u8], index: usize) -> Option<u16> {
    let pair = data.get(index..index + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

fn be_u32_at(data: &[u8], index: usize) -> Option<u32> {
    let bytes = data.get(index..index + 4)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Millimetres with one decimal from a tenth-of-a-millimetre value.
fn mm_from_tenths(tenths: u16) -> String {
    format!("{:.1}", f64::from(tenths) / 10.0)
}

/// Parse a GetPaperInfo response (`0x69`), layout from the community wiki:
/// `gap_px:u16 total_px:u16 type:u8 gap:u16 total:u16 width_px:u16 width:u16
/// direction:u8 tail_px:u16 tail:u16` (lengths in 0.1 mm where noted).
fn paper_info_values(data: &[u8]) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    if let Some(px) = be_u16_at(data, 0) {
        values.insert("gap_px".into(), px.to_string());
    }
    if let Some(px) = be_u16_at(data, 2) {
        values.insert("height_px".into(), px.to_string());
    }
    if let Some(&paper_type) = data.get(4) {
        values.insert("paper_type".into(), paper_type.to_string());
    }
    if let Some(tenths) = be_u16_at(data, 5) {
        values.insert("gap_mm".into(), mm_from_tenths(tenths));
    }
    if let Some(tenths) = be_u16_at(data, 7) {
        values.insert("height_mm".into(), mm_from_tenths(tenths));
    }
    if let Some(px) = be_u16_at(data, 9) {
        values.insert("width_px".into(), px.to_string());
    }
    if let Some(tenths) = be_u16_at(data, 11) {
        values.insert("width_mm".into(), mm_from_tenths(tenths));
    }
    if let Some(&direction) = data.get(13) {
        values.insert("direction".into(), direction.to_string());
    }
    if let Some(px) = be_u16_at(data, 14) {
        values.insert("tail_px".into(), px.to_string());
    }
    if let Some(tenths) = be_u16_at(data, 16) {
        values.insert("tail_mm".into(), mm_from_tenths(tenths));
    }
    values
}

/// Serial number per the wiki: ASCII when at least 8 bytes, else hex of the
/// first 4 bytes.
fn serial_value(data: &[u8]) -> String {
    if data.len() >= 8 {
        let text: String = data
            .iter()
            .map(|&byte| if byte.is_ascii_graphic() { byte as char } else { ' ' })
            .collect();
        let text = text.trim();
        if !text.is_empty() {
            return text.to_string();
        }
    }
    hex_upper(&data[..data.len().min(4)])
}

/// Firmware version bytes joined with dots ("4.1"); the format is model-specific.
fn firmware_value(data: &[u8]) -> String {
    data.iter()
        .map(|byte| byte.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn device_values(action: &DeviceAction, data: &[u8]) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    match action {
        DeviceAction::Calibrate
        | DeviceAction::AutoShutdown { .. }
        | DeviceAction::Volume { .. }
        | DeviceAction::TestPage
        | DeviceAction::Reset => {
            // Simple response: empty or 0x01 is success.
            let accepted = matches!(data.first(), None | Some(0x01));
            values.insert("accepted".into(), accepted.to_string());
        }
        DeviceAction::PaperInfo => values = paper_info_values(data),
        DeviceAction::Usage => {
            if let (Some(inner), Some(outer)) = (be_u32_at(data, 0), be_u32_at(data, 4)) {
                values.insert("inner".into(), inner.to_string());
                values.insert("outer".into(), outer.to_string());
            }
        }
        DeviceAction::Times => {
            // `0x64` reply: two big-endian u16 counters (`00 2a 00 2a`).
            if let (Some(first), Some(second)) = (be_u16_at(data, 0), be_u16_at(data, 2)) {
                values.insert("first".into(), first.to_string());
                values.insert("second".into(), second.to_string());
            }
        }
        DeviceAction::Sound { target, .. } => {
            // `0x68` reply: [mode, target, value]; value 0/1 is the flag.
            if let Some(&value) = data.get(2) {
                values.insert(
                    "target".into(),
                    data.get(1).copied().unwrap_or(*target).to_string(),
                );
                values.insert("value".into(), value.to_string());
                values.insert("enabled".into(), (value != 0).to_string());
            }
        }
        DeviceAction::Firmware => {
            values.insert("firmware".into(), firmware_value(data));
            values.insert("firmware_hex".into(), hex_spaced(data));
        }
        DeviceAction::Serial => {
            values.insert("serial".into(), serial_value(data));
        }
    }
    values
}

/// Send one device command and collect its response.
///
/// [`PrinterSession::request`] only knows the response opcodes mapped in the
/// protocol crate, and these maintenance commands are not among them. The
/// request is sent one-way and a status query then pumps the link, so the
/// printer's answer is read and queued as an unsolicited event.
async fn run_device_command<T: Transport>(
    connected: &mut ConnectedPrinter<T>,
    action: &DeviceAction,
) -> Result<DeviceResult, String> {
    let command = device_command(action)?;
    // Drop stale frames so a late answer cannot be taken for this one.
    connected.session.drain_events();
    connected
        .session
        .send(command.opcode, &command.payload)
        .await
        .map_err(|err| format!("0x{:02x}: {err}", command.opcode))?;
    let pump = connected.session.status().await;
    let response = connected
        .session
        .drain_events()
        .into_iter()
        .find(|frame| frame.cmd == command.expected);
    let Some(frame) = response else {
        pump.map_err(|err| format!("the printer did not answer: {err}"))?;
        return Ok(DeviceResult {
            action: action.id().to_string(),
            opcode: command.opcode,
            responded: false,
            raw: String::new(),
            values: BTreeMap::new(),
        });
    };
    Ok(DeviceResult {
        action: action.id().to_string(),
        opcode: command.opcode,
        responded: true,
        raw: hex_spaced(&frame.data),
        values: device_values(action, &frame.data),
    })
}

/// Core of [`device_settings`], separate from Tauri state so it is testable.
async fn device_settings_in(
    state: &PrinterState,
    action: DeviceAction,
) -> Result<DeviceResult, String> {
    let mut guard = state.printer.lock().await;
    let Some(connected) = guard.as_mut() else {
        return Err("not connected".to_string());
    };
    connected.run_device_command(&action).await
}

/// Query or change a device setting on the connected printer.
#[tauri::command]
async fn device_settings(
    action: DeviceAction,
    state: State<'_, PrinterState>,
) -> Result<DeviceResult, String> {
    device_settings_in(&state, action).await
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
// Local fonts
// ---------------------------------------------------------------------------

/// Font file extensions the local font manager accepts.
const FONT_EXTENSIONS: [&str; 3] = ["ttf", "otf", "ttc"];
/// Upper bound on the entries returned by [`list_fonts`].
const MAX_FONTS: usize = 500;
/// Cap for the `name` table read: real tables are small, corrupt ones should not allocate.
const MAX_NAME_TABLE: usize = 1 << 20;

/// Where a font file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSource {
    /// The Windows font directory (`%WINDIR%\Fonts`).
    System,
    /// The app's own font directory under `%APPDATA%`.
    User,
}

/// A font file found on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FontEntry {
    /// Family from the file's `name` table (file stem as fallback).
    pub family: String,
    /// Full path of the font file.
    pub path: String,
    /// System or user font directory.
    pub source: FontSource,
}

fn is_font_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| FONT_EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// The Windows font directory, when running on Windows.
fn system_font_dir() -> Option<PathBuf> {
    std::env::var_os("WINDIR")
        .filter(|value| !value.is_empty())
        .map(|windir| PathBuf::from(windir).join("Fonts"))
}

/// The app's own font directory (`%APPDATA%\niimbot-label-studio\fonts`).
fn user_font_dir() -> Result<PathBuf, String> {
    Ok(app_data_dir()?.join("fonts"))
}

fn font_entry(path: &Path, source: FontSource) -> FontEntry {
    FontEntry {
        family: font_family(path),
        path: path.to_string_lossy().into_owned(),
        source,
    }
}

/// Scan one directory for font files (non-recursive; missing dirs are skipped).
fn collect_fonts(dir: &Path, source: FontSource, out: &mut Vec<FontEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_font_file(&path) {
            out.push(font_entry(&path, source));
        }
    }
}

/// De-duplicate by family (user fonts win), sort by family and cap the list.
fn merge_fonts(mut fonts: Vec<FontEntry>) -> Vec<FontEntry> {
    // User fonts first so they win the family de-duplication, then path order
    // so the result is deterministic.
    fonts.sort_by(|a, b| {
        (a.source == FontSource::System)
            .cmp(&(b.source == FontSource::System))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut seen = std::collections::BTreeSet::new();
    let mut merged: Vec<FontEntry> = fonts
        .into_iter()
        .filter(|font| seen.insert(font.family.to_lowercase()))
        .collect();
    merged.sort_by(|a, b| {
        a.family
            .to_lowercase()
            .cmp(&b.family.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    merged.truncate(MAX_FONTS);
    merged
}

/// Core of [`list_fonts`]: scan both directories, de-duplicated and sorted.
fn list_fonts_in(system: Option<&Path>, user: &Path) -> Result<Vec<FontEntry>, String> {
    std::fs::create_dir_all(user).map_err(|err| format!("{}: {err}", user.display()))?;
    let mut fonts = Vec::new();
    if let Some(system) = system {
        collect_fonts(system, FontSource::System, &mut fonts);
    }
    collect_fonts(user, FontSource::User, &mut fonts);
    Ok(merge_fonts(fonts))
}

/// List the fonts installed on this machine plus the ones imported into the app.
#[tauri::command]
fn list_fonts() -> Result<Vec<FontEntry>, String> {
    list_fonts_in(system_font_dir().as_deref(), &user_font_dir()?)
}

/// Validate a font file name for the user font directory.
///
/// The name must be a single path component with a font extension; separators,
/// drive prefixes and traversal are rejected before anything touches the disk.
fn sanitize_font_file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return Err("font file name is empty".to_string());
    }
    if name.contains(['/', '\\', ':']) {
        return Err(format!("{name:?}: font file name must not contain a path"));
    }
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                ch
            }
        })
        .collect();
    // Windows silently drops trailing dots and spaces.
    let cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    let extension = cleaned.rsplit('.').next().unwrap_or_default();
    if !FONT_EXTENSIONS
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
    {
        return Err(format!("{cleaned:?}: expected a .ttf, .otf or .ttc file"));
    }
    if cleaned.starts_with('.') {
        return Err(format!("{cleaned:?}: font file name must not start with a dot"));
    }
    Ok(cleaned)
}

/// Next free file name in `dir`: `name.ext`, then `name-1.ext`, ...
fn free_font_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("font");
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("ttf");
    for index in 1..1000 {
        let candidate = dir.join(format!("{stem}-{index}.{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.{extension}", std::process::id()))
}

/// Core of [`import_font`]: copy a font into the user font directory.
fn import_font_into(user_dir: &Path, source: &Path) -> Result<FontEntry, String> {
    if !is_font_file(source) {
        return Err(format!(
            "{}: not a .ttf, .otf or .ttc font file",
            source.display()
        ));
    }
    std::fs::create_dir_all(user_dir).map_err(|err| format!("{}: {err}", user_dir.display()))?;
    let dir = user_dir
        .canonicalize()
        .map_err(|err| format!("{}: {err}", user_dir.display()))?;
    let source = source
        .canonicalize()
        .map_err(|err| format!("{}: {err}", source.display()))?;
    if source.starts_with(&dir) {
        // Already managed by the app.
        return Ok(font_entry(&source, FontSource::User));
    }
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let file_name = sanitize_font_file_name(file_name)?;
    let target = free_font_path(&dir, &file_name);
    std::fs::copy(&source, &target)
        .map_err(|err| format!("{} -> {}: {err}", source.display(), target.display()))?;
    Ok(font_entry(&target, FontSource::User))
}

/// Import a dialog-picked font file into the app's font directory.
#[tauri::command]
fn import_font(path: String) -> Result<FontEntry, String> {
    import_font_into(&user_font_dir()?, Path::new(path.trim()))
}

/// Canonicalize a font path and require it to stay inside `user_dir`.
fn user_font_file(user_dir: &Path, path: &Path) -> Result<PathBuf, String> {
    let dir = user_dir
        .canonicalize()
        .map_err(|err| format!("{}: {err}", user_dir.display()))?;
    let file = path
        .canonicalize()
        .map_err(|err| format!("{}: {err}", path.display()))?;
    if !file.starts_with(&dir) {
        return Err(format!(
            "{} is outside the user font directory",
            path.display()
        ));
    }
    if !is_font_file(&file) {
        return Err(format!(
            "{}: not a .ttf, .otf or .ttc font file",
            file.display()
        ));
    }
    Ok(file)
}

/// Core of [`delete_font`]: remove a font from the user font directory.
fn delete_font_in(user_dir: &Path, path: &Path) -> Result<(), String> {
    let file = user_font_file(user_dir, path)?;
    std::fs::remove_file(&file).map_err(|err| format!("{}: {err}", file.display()))
}

/// Delete an imported font. Only files inside the app's font directory are accepted.
#[tauri::command]
fn delete_font(path: String) -> Result<(), String> {
    delete_font_in(&user_font_dir()?, Path::new(path.trim()))
}

/// Font file extensions the editor can register with the CSS Font Loading API.
const PREVIEW_FONT_EXTENSIONS: [(&str, &str); 5] = [
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("ttc", "font/collection"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
];
/// Upper bound for a font file sent to the webview (imported fonts are small;
/// this stops a stray huge file from being base64-encoded).
const MAX_PREVIEW_FONT_BYTES: u64 = 32 * 1024 * 1024;

/// Whether `path` is a font installed in an OS font directory. The webview
/// resolves those by `font-family` already, so only other fonts (imported into
/// the app's font directory, or a custom per-element path) need a FontFace.
fn is_system_font_path(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = system_font_dir() {
            if path.starts_with(&dir) {
                return true;
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            if path.starts_with(
                PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            ) {
                return true;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if ["/System/Library/Fonts", "/Library/Fonts", "/Network/Library/Fonts"]
            .iter()
            .any(|dir| path.starts_with(dir))
        {
            return true;
        }
        if let Some(home) = std::env::var_os("HOME") {
            if path.starts_with(PathBuf::from(home).join("Library").join("Fonts")) {
                return true;
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if [
            "/usr/share/fonts",
            "/usr/local/share/fonts",
            "/usr/share/X11/fonts",
        ]
        .iter()
        .any(|dir| path.starts_with(dir))
        {
            return true;
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            if path.starts_with(home.join(".fonts"))
                || path.starts_with(home.join(".local").join("share").join("fonts"))
            {
                return true;
            }
        }
    }
    false
}

/// A `data:` URL for a font file the webview cannot look up by family name.
///
/// Imported fonts live in the app's font directory, which is not installed in
/// the OS: the editor's canvas would silently fall back to another family while
/// the printer renderer reads the file from `font_path`. The frontend registers
/// the returned URL with `new FontFace(family, url)` so preview == print.
/// Returns `None` for system font paths (nothing to load).
#[tauri::command]
fn font_preview_url(path: String) -> Result<Option<String>, String> {
    font_preview_url_in(&path)
}

/// Core of [`font_preview_url`].
pub(crate) fn font_preview_url_in(path: &str) -> Result<Option<String>, String> {
    use base64::Engine as _;

    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path = Path::new(trimmed);
    if is_system_font_path(path) {
        return Ok(None);
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    let mime = PREVIEW_FONT_EXTENSIONS
        .iter()
        .find(|(ext, _)| *ext == extension)
        .map(|(_, mime)| *mime)
        .ok_or_else(|| {
            format!(
                "{}: not a .ttf, .otf, .ttc, .woff or .woff2 font file",
                path.display()
            )
        })?;
    let meta =
        std::fs::metadata(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if meta.len() > MAX_PREVIEW_FONT_BYTES {
        return Err(format!(
            "{}: font file is too large for the editor preview ({} bytes)",
            path.display(),
            meta.len()
        ));
    }
    let bytes =
        std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    Ok(Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )))
}

/// Family name from a font file, falling back to the file stem.
fn font_family(path: &Path) -> String {
    family_name_from_file(path).unwrap_or_else(|| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("font")
            .to_string()
    })
}

/// Read the `name` table of an sfnt (TTF/OTF) or the first font of a TTC.
fn family_name_from_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header).ok()?;
    let start = if &header[0..4] == b"ttcf" {
        let mut rest = [0u8; 8]; // numFonts, first font offset
        file.read_exact(&mut rest).ok()?;
        u64::from(u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]))
    } else if matches!(&header[0..4], b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"typ1") {
        0
    } else {
        return None;
    };
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut offset_table = [0u8; 12];
    file.read_exact(&mut offset_table).ok()?;
    let num_tables = u16::from_be_bytes([offset_table[4], offset_table[5]]) as usize;
    let mut records = vec![0u8; num_tables.checked_mul(16)?];
    file.read_exact(&mut records).ok()?;
    for record in records.chunks_exact(16) {
        if &record[0..4] != b"name" {
            continue;
        }
        let offset = u32::from_be_bytes([record[8], record[9], record[10], record[11]]) as u64;
        let length = u32::from_be_bytes([record[12], record[13], record[14], record[15]]) as usize;
        let length = length.min(MAX_NAME_TABLE);
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut table = vec![0u8; length];
        file.read_exact(&mut table).ok()?;
        return family_from_name_table(&table);
    }
    None
}

/// UTF-16BE string used by Windows and Unicode name records.
fn decode_utf16_be(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units).ok()
}

/// Family name from an sfnt `name` table.
///
/// Prefers the typographic family (name ID 16) over the legacy family (1),
/// Windows Unicode records over Macintosh Roman ones, and English names over
/// other languages.
fn family_from_name_table(table: &[u8]) -> Option<String> {
    let count = u16::from_be_bytes([*table.get(2)?, *table.get(3)?]) as usize;
    let string_offset = u16::from_be_bytes([*table.get(4)?, *table.get(5)?]) as usize;
    let mut best: Option<(u8, String)> = None;
    for index in 0..count {
        let start = 6 + index * 12;
        let Some(record) = table.get(start..start + 12) else {
            continue;
        };
        let platform = u16::from_be_bytes([record[0], record[1]]);
        let language = u16::from_be_bytes([record[4], record[5]]);
        let name_id = u16::from_be_bytes([record[6], record[7]]);
        if name_id != 1 && name_id != 16 {
            continue;
        }
        let length = u16::from_be_bytes([record[8], record[9]]) as usize;
        let offset = u16::from_be_bytes([record[10], record[11]]) as usize;
        let Some(bytes) = table.get(string_offset + offset..string_offset + offset + length) else {
            continue;
        };
        let decoded = match platform {
            0 | 3 => decode_utf16_be(bytes),
            1 => Some(bytes.iter().map(|&byte| byte as char).collect()),
            _ => None,
        };
        let Some(decoded) = decoded else {
            continue;
        };
        let decoded = decoded.trim_matches('\0').trim();
        if decoded.is_empty() {
            continue;
        }
        let mut score = 0u8;
        if name_id == 16 {
            score += 4;
        }
        match platform {
            3 => score += 2,
            0 => score += 1,
            _ => {}
        }
        if language == 0x0409 {
            score += 1;
        }
        if best.as_ref().map_or(true, |(best_score, _)| score > *best_score) {
            best = Some((score, decoded.to_string()));
        }
    }
    best.map(|(_, name)| name)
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

/// First `paperType` code in a JSON tree (1 gap, 2 black mark, 3 continuous,
/// 5 transparent), if the endpoint reports one.
fn find_paper_type(value: &serde_json::Value) -> Option<u8> {
    let mut queue = std::collections::VecDeque::from([value]);
    while let Some(node) = queue.pop_front() {
        match node {
            serde_json::Value::Object(map) => {
                if let Some(code) = map.get("paperType").and_then(|v| v.as_u64()) {
                    if (1..=255).contains(&code) {
                        return Some(code as u8);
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
    let label_type = find_paper_type(&body)
        .map(|code| code.to_string())
        .unwrap_or_default();
    Ok(LabelSizeEntry {
        width_mm,
        height_mm,
        label_type,
        material: String::new(),
        note: "official".to_string(),
        updated: iso_now(),
    })
}

#[cfg(test)]
mod official_tests {
    use super::{find_label_size, find_paper_type};

    #[test]
    fn finds_the_first_label_size_pair_and_paper_type() {
        let v = serde_json::json!({
            "data": {
                "width": 40.0, "height": 14.0, "paperType": 5,
                "template": {
                    "width": 12.0, "height": 22.0,
                    "elements": [{ "width": 3, "height": 3 }]
                }
            }
        });
        assert_eq!(find_label_size(&v), Some((40.0, 14.0)));
        assert_eq!(find_paper_type(&v), Some(5));
        assert_eq!(find_label_size(&serde_json::json!({ "x": 1 })), None);
        assert_eq!(find_paper_type(&serde_json::json!({ "paperType": 0 })), None);
        assert_eq!(find_paper_type(&serde_json::json!({ "paperType": "gap" })), None);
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
        let (rendered, width) = prepare_label(json, 144).unwrap();
        // 142 dots of content, padded to the 144-dot print head.
        assert_eq!((rendered.width_px, rendered.height_px), (144, 118));
        assert_eq!(width, 144);
        assert_eq!(rendered.rows.len(), 118);
        assert_eq!(rendered.row_stride(), 18);
        assert!(rendered.ink_count() > 0);
    }

    #[test]
    fn prepare_label_rotates_landscape_documents_to_the_printhead() {
        // A 40 x 12 mm landscape label: 40 mm runs along the label, 12 mm across
        // the head. The 4 mm filled square marks the top-left corner.
        let json = r#"{
            "version": 1, "width_mm": 40.0, "height_mm": 12.0, "dpi": 300,
            "print_rotation": 90,
            "elements": [
                {"type": "material", "x_mm": 0, "y_mm": 0, "w_mm": 4, "h_mm": 4,
                 "material": "", "fill": true, "radius_mm": 0}
            ]
        }"#;
        let (rendered, width) = prepare_label(json, 144).unwrap();
        assert_eq!((rendered.width_px, rendered.height_px), (144, 472));
        assert_eq!(width, 144);
        assert_eq!(rendered.rows.len(), 472);
        // A clockwise turn sends the top-left mark to the top-right corner.
        assert!(rendered.pixel(141, 0), "marker missing from the top-right");
        assert!(
            !rendered.pixel(0, 0),
            "a counter-clockwise turn would land here"
        );
        assert!(!rendered.pixel(100, 300));
    }

    #[test]
    fn prepare_label_rejects_a_raster_wider_than_the_printhead() {
        let json = r#"{
            "version": 1, "width_mm": 30.0, "height_mm": 20.0, "dpi": 300,
            "elements": []
        }"#;
        let err = prepare_label(json, 144).unwrap_err();
        assert!(err.contains("printhead"), "{err}");
        // The same label turned 90 degrees fits: 10 mm across the head.
        let fits = r#"{
            "version": 1, "width_mm": 30.0, "height_mm": 10.0, "dpi": 300,
            "print_rotation": 90,
            "elements": []
        }"#;
        let (rendered, width) = prepare_label(fits, 144).unwrap();
        assert_eq!((rendered.width_px, width), (144, 144));
        assert_eq!(rendered.height_px, 354);
    }

    #[test]
    fn prepare_label_reports_malformed_json() {
        let err = prepare_label("{ not json", 144).unwrap_err();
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
    fn png_dimensions_reads_ihdr() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&123u32.to_be_bytes());
        png.extend_from_slice(&45u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((123, 45)));
        assert_eq!(png_dimensions(b"nope"), None);
    }

    /// Minimal one-page PDF (200 x 100 pt) with a valid xref table.
    fn minimal_pdf() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n");
        let o1 = out.len();
        out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let o2 = out.len();
        out.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        let o3 = out.len();
        out.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>\nendobj\n",
        );
        let xref = out.len();
        out.extend_from_slice(
            format!(
                "xref\n0 4\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \n{o3:010} 00000 n \n"
            )
            .as_bytes(),
        );
        out.extend_from_slice(
            format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        out
    }

    #[cfg(windows)]
    #[test]
    fn rasterizes_a_minimal_pdf_page() {
        let dir = std::env::temp_dir().join(format!("niimbot-pdf-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.pdf");
        std::fs::write(&path, minimal_pdf()).unwrap();
        let page = rasterize_pdf_path(&path, 0, 200).unwrap();
        assert_eq!(page.page_index, 0);
        assert_eq!(page.page_count, 1);
        // Windows.Data.Pdf may scale by the system DPI, but the 2:1 aspect
        // ratio of the 200 x 100 pt page is preserved and the raster is at
        // least as wide as requested.
        assert!(page.width_px >= 200, "width {}", page.width_px);
        assert!(
            (page.width_px as i64 - 2 * page.height_px as i64).abs() <= 2,
            "aspect {}x{}",
            page.width_px,
            page.height_px
        );
        assert!(page.data_url.starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_label_preview_returns_a_png_data_url() {
        let json = r#"{"version":1,"width_mm":40,"height_mm":12,"dpi":300,"values":{},"elements":[]}"#;
        let url = render_label_preview(json.to_string()).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert!(render_label_preview("{ broken".to_string()).is_err());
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

    // ---------------------------------------------------------------- fonts

    fn font(family: &str, path: &str, source: FontSource) -> FontEntry {
        FontEntry {
            family: family.to_string(),
            path: path.to_string(),
            source,
        }
    }

    #[test]
    fn merge_fonts_prefers_user_fonts_and_sorts_by_family() {
        let merged = merge_fonts(vec![
            font("Zeta", "C:\\Windows\\Fonts\\zeta.ttf", FontSource::System),
            font("alpha", "C:\\Windows\\Fonts\\alpha.ttf", FontSource::System),
            font("Alpha", "C:\\Users\\me\\fonts\\alpha-1.ttf", FontSource::User),
            font("Beta", "C:\\Windows\\Fonts\\beta.ttf", FontSource::System),
        ]);
        let families: Vec<&str> = merged.iter().map(|entry| entry.family.as_str()).collect();
        assert_eq!(families, ["Alpha", "Beta", "Zeta"]);
        assert_eq!(merged[0].source, FontSource::User, "user fonts shadow system ones");
    }

    #[test]
    fn merge_fonts_caps_the_list() {
        let fonts: Vec<FontEntry> = (0..MAX_FONTS + 20)
            .map(|index| {
                font(
                    &format!("f{index:04}"),
                    &format!("p{index}"),
                    FontSource::System,
                )
            })
            .collect();
        assert_eq!(merge_fonts(fonts).len(), MAX_FONTS);
    }

    #[test]
    fn font_file_names_are_sanitized() {
        assert_eq!(sanitize_font_file_name("Arial.ttf").unwrap(), "Arial.ttf");
        assert_eq!(sanitize_font_file_name(" Noto Sans.OTF ").unwrap(), "Noto Sans.OTF");
        assert_eq!(sanitize_font_file_name("bad?name.ttc").unwrap(), "bad_name.ttc");
        assert_eq!(sanitize_font_file_name("trailing.ttf. ").unwrap(), "trailing.ttf");
        for rejected in [
            "",
            ".",
            "..",
            "font.exe",
            "dir/font.ttf",
            "..\\font.ttf",
            "C:\\font.ttf",
            ".hidden.ttf",
        ] {
            assert!(
                sanitize_font_file_name(rejected).is_err(),
                "{rejected:?} must be rejected"
            );
        }
    }

    #[test]
    fn list_fonts_scans_both_dirs_and_creates_the_user_dir() {
        let root = temp_dir("font-list");
        let system = root.join("system");
        let user = root.join("user");
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("Zeta.ttf"), b"x").unwrap();
        std::fs::write(system.join("Dup.ttf"), b"x").unwrap();
        std::fs::write(system.join("readme.txt"), b"x").unwrap();

        // The user dir does not exist yet: listing creates it.
        let fonts = list_fonts_in(Some(&system), &user).unwrap();
        assert!(user.is_dir());
        assert_eq!(fonts.len(), 2, "only font files are listed");
        assert_eq!(fonts[0].family, "Dup");
        assert_eq!(fonts[1].family, "Zeta");

        // A user font with the same family shadows the system one.
        std::fs::write(user.join("dup.otf"), b"x").unwrap();
        let fonts = list_fonts_in(Some(&system), &user).unwrap();
        let dups: Vec<&FontEntry> = fonts
            .iter()
            .filter(|entry| entry.family.eq_ignore_ascii_case("dup"))
            .collect();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].source, FontSource::User);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_and_delete_confine_fonts_to_the_user_dir() {
        let root = temp_dir("fonts");
        let user = root.join("user");
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let source = outside.join("My Font.ttf");
        std::fs::write(&source, b"fake font bytes").unwrap();

        let imported = import_font_into(&user, &source).unwrap();
        assert_eq!(imported.source, FontSource::User);
        assert_eq!(imported.family, "My Font");
        assert!(Path::new(&imported.path).starts_with(user.canonicalize().unwrap()));

        // A second import with the same name gets a suffixed file.
        let again = import_font_into(&user, &source).unwrap();
        assert_ne!(again.path, imported.path);

        // Deleting anything outside the user dir is refused.
        let err = delete_font_in(&user, &source).unwrap_err();
        assert!(err.contains("outside"), "{err}");
        // Non-font files inside the dir are refused too.
        let stray = user.join("notes.txt");
        std::fs::write(&stray, b"x").unwrap();
        assert!(delete_font_in(&user, &stray).is_err());
        // The imported font can be deleted.
        delete_font_in(&user, &PathBuf::from(&imported.path)).unwrap();
        assert!(!Path::new(&imported.path).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn font_preview_url_encodes_user_fonts_and_skips_system_fonts() {
        let root = temp_dir("font-preview");
        let font = root.join("sample.ttf");
        std::fs::write(&font, b"dummy-font-bytes").unwrap();
        let url = font_preview_url_in(&font.to_string_lossy()).unwrap().unwrap();
        assert!(url.starts_with("data:font/ttf;base64,"), "{url}");
        assert!(url.ends_with("ZHVtbXktZm9udC1ieXRlcw=="), "{url}"); // "dummy-font-bytes"

        // Collections get the collection MIME type.
        let ttc = root.join("sample.TTC");
        std::fs::write(&ttc, b"ttcf").unwrap();
        assert!(font_preview_url_in(&ttc.to_string_lossy())
            .unwrap()
            .unwrap()
            .starts_with("data:font/collection;base64,"));

        // Unsupported extension and missing file are errors; empty and system
        // font paths need no data URL.
        let other = root.join("note.txt");
        std::fs::write(&other, b"x").unwrap();
        assert!(font_preview_url_in(&other.to_string_lossy()).is_err());
        assert!(font_preview_url_in(&root.join("missing.ttf").to_string_lossy()).is_err());
        assert_eq!(font_preview_url_in("  ").unwrap(), None);
        if let Some(system) = system_font_dir()
            .map(|dir| dir.join("arial.ttf"))
            .filter(|path| path.is_file())
        {
            assert_eq!(font_preview_url_in(&system.to_string_lossy()).unwrap(), None);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn utf16be(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .flat_map(|unit| unit.to_be_bytes())
            .collect()
    }

    /// `name` table from (platform, language, name ID, encoding, string) records.
    fn name_table(records: &[(u16, u16, u16, u16, &[u8])]) -> Vec<u8> {
        let count = records.len() as u16;
        let mut table = Vec::new();
        table.extend_from_slice(&0u16.to_be_bytes()); // format
        table.extend_from_slice(&count.to_be_bytes());
        table.extend_from_slice(&(6 + 12 * count).to_be_bytes()); // string offset
        let mut strings = Vec::new();
        for (platform, language, name_id, encoding, text) in records {
            table.extend_from_slice(&platform.to_be_bytes());
            table.extend_from_slice(&encoding.to_be_bytes());
            table.extend_from_slice(&language.to_be_bytes());
            table.extend_from_slice(&name_id.to_be_bytes());
            table.extend_from_slice(&(text.len() as u16).to_be_bytes());
            table.extend_from_slice(&(strings.len() as u16).to_be_bytes());
            strings.extend_from_slice(text);
        }
        table.extend_from_slice(&strings);
        table
    }

    #[test]
    fn family_name_prefers_the_typographic_windows_record() {
        let mac = b"MacFamily".as_slice();
        let legacy = utf16be("Legacy Family");
        let typographic = utf16be("Typographic");
        let table = name_table(&[
            (1, 0, 1, 0, mac),
            (3, 0x0409, 1, 1, &legacy),
            (3, 0x0409, 16, 1, &typographic),
        ]);
        assert_eq!(family_from_name_table(&table).as_deref(), Some("Typographic"));

        // Without the typographic record the Windows legacy family wins over Mac.
        let table = name_table(&[(1, 0, 1, 0, mac), (3, 0x0409, 1, 1, &legacy)]);
        assert_eq!(family_from_name_table(&table).as_deref(), Some("Legacy Family"));

        // Malformed tables are ignored.
        assert_eq!(family_from_name_table(&[]), None);
        assert_eq!(family_from_name_table(&[0, 0]), None);
    }

    // --------------------------------------------------- device settings

    #[test]
    fn device_commands_match_the_protocol_table() {
        let plan = |action: DeviceAction| device_command(&action).unwrap();
        assert_eq!(
            plan(DeviceAction::Calibrate),
            DeviceCommand {
                opcode: 0x8e,
                payload: vec![1],
                expected: 0x8f,
            }
        );
        assert_eq!(plan(DeviceAction::PaperInfo).expected, 0x69);
        assert_eq!(plan(DeviceAction::Usage).expected, 0x19);
        assert_eq!(
            plan(DeviceAction::AutoShutdown { value: 3 }),
            DeviceCommand {
                opcode: 0x27,
                payload: vec![3],
                expected: 0x37,
            }
        );
        assert_eq!(
            plan(DeviceAction::Volume { value: 2 }),
            DeviceCommand {
                opcode: 0x2e,
                payload: vec![2],
                expected: 0x3e,
            }
        );
        assert_eq!(plan(DeviceAction::TestPage).expected, 0x6a);
        assert_eq!(
            plan(DeviceAction::Firmware),
            DeviceCommand {
                opcode: 0x40,
                payload: vec![0x09],
                expected: 0x49,
            }
        );
        assert_eq!(
            plan(DeviceAction::Serial),
            DeviceCommand {
                opcode: 0x40,
                payload: vec![0x0b],
                expected: 0x4b,
            }
        );
        // Auto-shutdown only accepts the documented 1-4 range.
        assert!(device_command(&DeviceAction::AutoShutdown { value: 0 }).is_err());
        assert!(device_command(&DeviceAction::AutoShutdown { value: 5 }).is_err());
    }

    #[test]
    fn paper_info_parses_geometry() {
        let mut data = Vec::new();
        data.extend_from_slice(&20u16.to_be_bytes()); // gap px
        data.extend_from_slice(&160u16.to_be_bytes()); // height px
        data.push(1); // paper type
        data.extend_from_slice(&20u16.to_be_bytes()); // gap 2.0 mm
        data.extend_from_slice(&220u16.to_be_bytes()); // height 22.0 mm
        data.extend_from_slice(&120u16.to_be_bytes()); // width px
        data.extend_from_slice(&120u16.to_be_bytes()); // width 12.0 mm
        data.push(0); // direction
        data.extend_from_slice(&4u16.to_be_bytes()); // tail px
        data.extend_from_slice(&4u16.to_be_bytes()); // tail 0.4 mm
        let values = paper_info_values(&data);
        assert_eq!(values.get("gap_mm").map(String::as_str), Some("2.0"));
        assert_eq!(values.get("height_mm").map(String::as_str), Some("22.0"));
        assert_eq!(values.get("width_mm").map(String::as_str), Some("12.0"));
        assert_eq!(values.get("paper_type").map(String::as_str), Some("1"));
        assert_eq!(values.get("direction").map(String::as_str), Some("0"));

        // Short payloads expose only the fields that are present.
        let short = paper_info_values(&[0, 1, 0, 2]);
        assert_eq!(short.get("height_px").map(String::as_str), Some("2"));
        assert_eq!(short.get("width_mm"), None);
    }

    #[test]
    fn device_values_parse_usage_firmware_serial_and_ack() {
        let usage = device_values(&DeviceAction::Usage, &[0, 0, 0, 5, 0, 0, 1, 2]);
        assert_eq!(usage.get("inner").map(String::as_str), Some("5"));
        assert_eq!(usage.get("outer").map(String::as_str), Some("258"));

        let firmware = device_values(&DeviceAction::Firmware, &[4, 1]);
        assert_eq!(firmware.get("firmware").map(String::as_str), Some("4.1"));
        assert_eq!(firmware.get("firmware_hex").map(String::as_str), Some("04 01"));

        let serial = device_values(&DeviceAction::Serial, b"AB12CD34EF");
        assert_eq!(serial.get("serial").map(String::as_str), Some("AB12CD34EF"));
        // Fewer than 8 bytes are shown as hex of the first 4.
        let short = device_values(&DeviceAction::Serial, &[0x41, 0x42, 0x00, 0xff, 0x01]);
        assert_eq!(short.get("serial").map(String::as_str), Some("414200FF"));

        let accepted = device_values(&DeviceAction::Calibrate, &[0x01]);
        assert_eq!(accepted.get("accepted").map(String::as_str), Some("true"));
        let rejected = device_values(&DeviceAction::Calibrate, &[0x00]);
        assert_eq!(rejected.get("accepted").map(String::as_str), Some("false"));
        // An empty simple response counts as success.
        let empty = device_values(&DeviceAction::TestPage, &[]);
        assert_eq!(empty.get("accepted").map(String::as_str), Some("true"));
    }

    #[tokio::test]
    async fn device_settings_requires_a_connection() {
        let state = PrinterState::default();
        let err = device_settings_in(&state, DeviceAction::Firmware)
            .await
            .unwrap_err();
        assert_eq!(err, "not connected");
    }

    #[tokio::test]
    async fn device_info_reads_the_printer_info_response() {
        use niimbot_transport::MockTransport;
        let mut session = PrinterSession::new(MockTransport::default_printer());
        session.connect().await.unwrap();
        let mut connected = ConnectedPrinter {
            session,
            status: PrinterStatus {
                address: "mock".to_string(),
                name: None,
                protocol_version: None,
                max_send_size: None,
                message: String::new(),
                link: "ble".to_string(),
                model: None,
                serial_number: None,
                gray_supported: None,
            },
        };
        let result = run_device_command(&mut connected, &DeviceAction::Firmware)
            .await
            .unwrap();
        assert!(result.responded);
        assert_eq!(result.action, "firmware");
        // The mock answers PrinterInfo with [type, 0].
        assert_eq!(result.values.get("firmware").map(String::as_str), Some("9.0"));
    }

    #[test]
    fn console_unlock_outcome_uses_the_live_reply_checksums() {
        let accepted = parse_unlock_outcome("COM5", "#20001 V04.01,D11_Pro-IB27010469*", "#20001:1*38#")
            .unwrap();
        assert!(accepted.accepted);
        assert_eq!(accepted.reply, "#20001:1*38#");
        let rejected = parse_unlock_outcome("COM5", "#20001 V04.01,X*", "#20001:0*39#").unwrap();
        assert!(!rejected.accepted);
        // Wrong checksum or unrelated text is an error, not a rejection.
        let bad = parse_unlock_outcome("COM5", "#20001 V04.01,X*", "#20001:1*00#").unwrap_err();
        assert!(bad.contains("unexpected reply"), "{bad}");
        let garbage = parse_unlock_outcome("COM5", "#20001 V04.01,X*", "rfid read success").unwrap_err();
        assert!(garbage.contains("unexpected reply"), "{garbage}");
    }

    #[test]
    fn console_port_is_recognised_by_usb_ids() {
        // USB Serial Device 3513:0001 = D11 Pro USB-CDC debug console.
        assert!(is_console_port(Some(0x3513), Some(0x0001)));
        assert!(!is_console_port(Some(0x3513), Some(0x0002)));
        assert!(!is_console_port(Some(0x0403), Some(0x6001)));
        assert!(!is_console_port(None, Some(0x0001)));
        assert!(!is_console_port(None, None));
    }

    #[tokio::test]
    async fn console_unlock_plan_reads_the_printer_identity() {
        use niimbot_transport::MockTransport;
        // The virtual printer with a D11 Pro identity (model 531, serial, hw 4.1).
        let printer = MockTransport::default_printer()
            .into_printer()
            .with_console_identity(0x0213, "IB27010469", (4, 1));
        let mut session = PrinterSession::new(MockTransport::new(printer));
        session.connect().await.unwrap();
        let mut link: Link<niimbot_transport::MockTransport, niimbot_transport::MockTransport> =
            Link::Serial(ConnectedPrinter {
                session,
                status: PrinterStatus {
                    address: "mock".to_string(),
                    name: None,
                    protocol_version: None,
                    max_send_size: None,
                    message: String::new(),
                    link: "serial".to_string(),
                    model: None,
                    serial_number: None,
                    gray_supported: None,
                },
            });
        let plan = console_unlock_plan(&mut link).await.unwrap();
        assert_eq!(plan.line, "#20001 V04.01,D11_Pro-IB27010469*");
        assert_eq!(plan.name, "D11_Pro-IB27010469");
        assert_eq!(plan.hardware_version, [4, 1]);
        assert_eq!(plan.model_prefix.as_deref(), Some("D11_Pro-"));
    }

    #[tokio::test]
    async fn console_unlock_line_command_requires_a_connection() {
        let state = PrinterState::default();
        let err = console_unlock_line_in(&state).await.unwrap_err();
        assert_eq!(err, "not connected");
        let err = unlock_rfid_in(&state, "COM5").await.unwrap_err();
        assert_eq!(err, "not connected");
    }

    #[test]
    fn device_commands_cover_rfid_times_sound_and_reset() {
        let times = device_command(&DeviceAction::Times).unwrap();
        assert_eq!(times.opcode, 0x54);
        assert_eq!(times.payload, vec![0x01]);
        assert_eq!(times.expected, 0x64);

        let get = device_command(&DeviceAction::Sound {
            target: 1,
            value: None,
        })
        .unwrap();
        assert_eq!(get.opcode, 0x58);
        assert_eq!(get.payload, vec![0x02, 0x01, 0x00]);
        assert_eq!(get.expected, 0x68);

        let set = device_command(&DeviceAction::Sound {
            target: 2,
            value: Some(true),
        })
        .unwrap();
        assert_eq!(set.payload, vec![0x01, 0x02, 0x01]);

        let off = device_command(&DeviceAction::Sound {
            target: 1,
            value: Some(false),
        })
        .unwrap();
        assert_eq!(off.payload, vec![0x01, 0x01, 0x00]);
        assert!(device_command(&DeviceAction::Sound {
            target: 3,
            value: Some(true),
        })
        .is_err());

        let reset = device_command(&DeviceAction::Reset).unwrap();
        assert_eq!(reset.opcode, 0x28);
        assert_eq!(reset.payload, vec![0x01]);
        assert_eq!(reset.expected, 0x38);
    }

    #[test]
    fn device_values_parse_the_new_replies() {
        let action = DeviceAction::Sound {
            target: 1,
            value: None,
        };
        let values = device_values(&action, &[0x02, 0x01, 0x01]);
        assert_eq!(values.get("target").map(String::as_str), Some("1"));
        assert_eq!(values.get("enabled").map(String::as_str), Some("true"));
        let values = device_values(&action, &[0x02, 0x01, 0x00]);
        assert_eq!(values.get("enabled").map(String::as_str), Some("false"));
        // A rejected mode (0x00 01) carries no sound flag.
        let rejected = device_values(&action, &[0x00, 0x01]);
        assert!(rejected.is_empty());

        let times = device_values(&DeviceAction::Times, &[0x00, 0x2a, 0x00, 0x2a]);
        assert_eq!(times.get("first").map(String::as_str), Some("42"));
        assert_eq!(times.get("second").map(String::as_str), Some("42"));

        let reset = device_values(&DeviceAction::Reset, &[0x01]);
        assert_eq!(reset.get("accepted").map(String::as_str), Some("true"));
        let reset = device_values(&DeviceAction::Reset, &[0x00]);
        assert_eq!(reset.get("accepted").map(String::as_str), Some("false"));
    }

    #[tokio::test]
    async fn device_settings_reach_the_mock_for_times_sound_and_reset() {
        let mut connected = mock_connected("serial").await;
        let times = run_device_command(&mut connected, &DeviceAction::Times)
            .await
            .unwrap();
        assert!(times.responded, "mock answers 0x54 with 0x64");
        assert_eq!(times.action, "times");

        let set = run_device_command(
            &mut connected,
            &DeviceAction::Sound {
                target: 1,
                value: Some(false),
            },
        )
        .await
        .unwrap();
        assert!(set.responded);
        assert_eq!(set.action, "sound");
        let get = run_device_command(
            &mut connected,
            &DeviceAction::Sound {
                target: 1,
                value: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(get.values.get("enabled").map(String::as_str), Some("false"));

        let reset = run_device_command(&mut connected, &DeviceAction::Reset)
            .await
            .unwrap();
        assert_eq!(reset.action, "reset");
        assert_eq!(reset.values.get("accepted").map(String::as_str), Some("true"));
    }

    // ------------------------------------------------- link enum dispatch

    /// A connected mock printer wrapped in a status snapshot.
    async fn mock_connected(tag: &str) -> ConnectedPrinter<niimbot_transport::MockTransport> {
        use niimbot_transport::MockTransport;
        let mut session = PrinterSession::new(MockTransport::default_printer());
        session.connect().await.unwrap();
        ConnectedPrinter {
            session,
            status: PrinterStatus {
                address: format!("mock-{tag}"),
                name: None,
                protocol_version: None,
                max_send_size: None,
                message: String::new(),
                link: tag.to_string(),
                model: None,
                serial_number: None,
                gray_supported: None,
            },
        }
    }

    #[tokio::test]
    async fn link_dispatch_queries_status_and_runs_device_commands() {
        let mut link: Link<niimbot_transport::MockTransport, niimbot_transport::MockTransport> =
            Link::Serial(mock_connected("serial").await);
        let status = link.query_status().await.unwrap();
        assert_eq!(status.protocol_version.raw(), 302);
        assert_eq!(link.status().address, "mock-serial");
        let heartbeat = link.heartbeat().await.unwrap();
        assert!(matches!(heartbeat, 0xdd | 0xde | 0xdf | 0xd9));

        let result = link
            .run_device_command(&DeviceAction::Firmware)
            .await
            .unwrap();
        assert!(result.responded);
        assert_eq!(
            result.values.get("firmware").map(String::as_str),
            Some("9.0")
        );

        let mut link: Link<niimbot_transport::MockTransport, niimbot_transport::MockTransport> =
            Link::Ble(mock_connected("ble").await);
        let result = link
            .run_device_command(&DeviceAction::Serial)
            .await
            .unwrap();
        assert!(result.responded);
        assert_eq!(link.status().link, "ble");
    }

    #[tokio::test]
    async fn link_dispatch_prints_over_either_variant() {
        let rows = vec![vec![0xffu8; 8]; 4];
        let mut link: Link<niimbot_transport::MockTransport, niimbot_transport::MockTransport> =
            Link::Ble(mock_connected("ble").await);
        link.print_job(&rows, 64, &PrintOptions::default())
            .await
            .unwrap();
        let mut link: Link<niimbot_transport::MockTransport, niimbot_transport::MockTransport> =
            Link::Serial(mock_connected("serial").await);
        link.print_job(&rows, 64, &PrintOptions::default())
            .await
            .unwrap();
    }

    #[test]
    fn serial_port_listing_never_panics() {
        match list_serial_ports() {
            Ok(ports) => assert!(ports.iter().all(|port| !port.is_empty())),
            Err(err) => assert!(!err.is_empty()),
        }
    }

    #[tokio::test]
    async fn serial_device_listing_never_panics() {
        let state = PrinterState::default();
        match list_serial_devices_in(&state).await {
            Ok(devices) => {
                for device in devices {
                    assert!(!device.port.is_empty());
                    assert!(!device.kind.is_empty());
                }
            }
            Err(err) => assert!(!err.is_empty()),
        }
    }

    /// Hardware check against a real D11 Pro on COM11 (run with
    /// `cargo test hardware_serial_probe -- --ignored --nocapture`).
    #[tokio::test]
    #[ignore]
    async fn hardware_serial_probe_and_heartbeat() {
        let probe = probe_serial_printer("COM11").await;
        println!("probe: {probe:?}");
        assert!(probe.is_some(), "no NIIMBOT printer answered on COM11");
        let state = PrinterState::default();
        let snapshot = connect_serial_in(&state, "COM11").await.unwrap();
        println!("connected: {snapshot:?}");
        assert!(snapshot.model.is_some());
        assert!(snapshot.serial_number.is_some());
        let mut guard = state.printer.lock().await;
        let cmd = guard.as_mut().unwrap().heartbeat().await.unwrap();
        println!("heartbeat response: 0x{cmd:02x}");
        drop(guard);
        let devices = list_serial_devices_in(&state).await.unwrap();
        let com11 = devices.iter().find(|device| device.port == "COM11").unwrap();
        println!("live listing: {com11:?}");
        assert_eq!(com11.niimbot_model, snapshot.model);
        let mut guard = state.printer.lock().await;
        if let Some(mut link) = guard.take() {
            println!("disconnect: {}", link.disconnect().await);
        }
    }

    /// Hardware check: print one 40 x 12 mm label (with Chinese text) on
    /// COM11 and report timings. Run with
    /// `cargo test hardware_serial_print -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn hardware_serial_print_40x12_timed() {
        let state = PrinterState::default();
        let snapshot = connect_serial_in(&state, "COM11").await.unwrap();
        println!("connected: {:?}", snapshot.message);
        let json = r#"{
            "version": 1, "width_mm": 40, "height_mm": 12, "dpi": 300,
            "print_rotation": 90,
            "values": {"title": "無線吸塵器", "value": "NIIM-001"},
            "elements": [
                {"type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 4,
                 "text": "{title}", "font_size_mm": 2.6, "align": "left",
                 "font_family": "Microsoft JhengHei"},
                {"type": "text", "x_mm": 1, "y_mm": 5.5, "w_mm": 20, "h_mm": 4,
                 "text": "NIIMBOT {value}", "font_size_mm": 2.2, "align": "left"},
                {"type": "barcode", "x_mm": 21, "y_mm": 3, "w_mm": 17, "h_mm": 6,
                 "sym": "code128", "data": "{value}"}
            ]
        }"#;
        let head_width = {
            let guard = state.printer.lock().await;
            guard.as_ref().unwrap().printhead_width()
        };
        let render_started = std::time::Instant::now();
        let (rendered, width) = prepare_label(json, head_width).unwrap();
        let render_ms = render_started.elapsed().as_millis();
        let print_started = std::time::Instant::now();
        {
            let mut guard = state.printer.lock().await;
            let link = guard.as_mut().unwrap();
            print_job_with_timeout(link, &rendered.rows, width, &PrintOptions::default())
                .await
                .unwrap();
        }
        let print_ms = print_started.elapsed().as_millis();
        println!(
            "render {render_ms} ms, print {print_ms} ms, {} rows, {} dots wide",
            rendered.rows.len(),
            rendered.width_px
        );
        assert!(print_ms < 30_000, "print took {print_ms} ms");
        let mut guard = state.printer.lock().await;
        if let Some(mut link) = guard.take() {
            println!("disconnect: {}", link.disconnect().await);
        }
    }

    /// Print the same 40 x 12 mm label twice on one connection, to reproduce
    /// any "one ok, one not ok" alternation between consecutive jobs.
    #[tokio::test]
    #[ignore]
    async fn hardware_serial_print_twice_40x12_timed() {
        let state = PrinterState::default();
        let snapshot = connect_serial_in(&state, "COM11").await.unwrap();
        println!("connected: {:?}", snapshot.message);
        let json = r#"{
            "version": 1, "width_mm": 40, "height_mm": 12, "dpi": 300,
            "print_rotation": 90,
            "values": {"title": "無線吸塵器", "value": "NIIM-001"},
            "elements": [
                {"type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 4,
                 "text": "{title}", "font_size_mm": 2.6, "align": "left",
                 "font_family": "Microsoft JhengHei"},
                {"type": "text", "x_mm": 1, "y_mm": 5.5, "w_mm": 20, "h_mm": 4,
                 "text": "NIIMBOT {value}", "font_size_mm": 2.2, "align": "left"},
                {"type": "barcode", "x_mm": 21, "y_mm": 3, "w_mm": 17, "h_mm": 6,
                 "sym": "code128", "data": "{value}"}
            ]
        }"#;
        let head_width = {
            let guard = state.printer.lock().await;
            guard.as_ref().unwrap().printhead_width()
        };
        let (rendered, width) = prepare_label(json, head_width).unwrap();
        for job in 1..=2 {
            let started = std::time::Instant::now();
            {
                let mut guard = state.printer.lock().await;
                let link = guard.as_mut().unwrap();
                print_job_with_timeout(link, &rendered.rows, width, &PrintOptions::default())
                    .await
                    .unwrap();
            }
            println!("job {job} took {} ms", started.elapsed().as_millis());
        }
        let mut guard = state.printer.lock().await;
        if let Some(mut link) = guard.take() {
            println!("disconnect: {}", link.disconnect().await);
        }
    }

    /// Hardware check: apply the automatic roll printer settings (no 0x22) on
    /// COM11 and verify the commands are accepted/skipped cleanly.
    #[tokio::test]
    #[ignore]
    async fn hardware_serial_configure_auto_settings() {
        let state = PrinterState::default();
        let _snapshot = connect_serial_in(&state, "COM11").await.unwrap();
        let settings = ConfigureSettings {
            density: Some(3),
            label_type: Some(1),
            print_mode: Some(1),
            ..ConfigureSettings::default()
        };
        let plan = configure_plan(&settings);
        let mut guard = state.printer.lock().await;
        let connected = guard.as_mut().unwrap();
        let mut sent = 0;
        let mut skipped = Vec::new();
        for command in &plan {
            match send_printer_command(connected, command).await {
                Ok(()) => sent += 1,
                Err(err) if is_unsupported_setting(&err) => {
                    skipped.push(format!("0x{:02x}", command.opcode));
                }
                Err(err) => panic!("configure command failed: {err}"),
            }
        }
        println!("auto settings: sent {sent}, skipped {skipped:?}");
        assert!(sent >= 2, "expected density/label type commands to be accepted");
        if let Some(mut link) = guard.take() {
            println!("disconnect: {}", link.disconnect().await);
        }
    }

    #[tokio::test]
    async fn serial_connect_rejects_an_empty_port() {
        let state = PrinterState::default();
        // The command body guards the empty name before touching the OS.
        let err = connect_serial_in(&state, "   ").await.unwrap_err();
        assert!(err.contains("empty"), "{err}");
    }

    #[tokio::test]
    async fn serial_connect_reports_an_unopenable_port() {
        let state = PrinterState::default();
        let err = connect_serial_in(&state, "NIIMBOT-TEST-NO-SUCH-PORT")
            .await
            .unwrap_err();
        assert!(err.contains("NIIMBOT-TEST-NO-SUCH-PORT"), "{err}");
        assert!(err.contains("Could not open serial port"), "{err}");
    }

    /// Opt-in hardware check (connect + status, never prints):
    ///
    /// ```powershell
    /// $env:NIIMBOT_SERIAL_PORT = 'COM11'
    /// cargo test serial_connect_reads_the_status -- --ignored
    /// ```
    #[tokio::test]
    #[ignore = "needs a printer: set NIIMBOT_SERIAL_PORT and run with --ignored"]
    async fn serial_connect_reads_the_status() {
        let port = std::env::var("NIIMBOT_SERIAL_PORT")
            .expect("set NIIMBOT_SERIAL_PORT to the printer's COM port");
        let state = PrinterState::default();
        let status = connect_serial_in(&state, &port).await.unwrap();
        assert_eq!(status.link, "serial");
        assert_eq!(status.address, port);
        assert!(
            status.protocol_version.is_some(),
            "printer reported no protocol"
        );
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let printer_state = PrinterState::default();
    mcp::start(printer_state.clone());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(printer_state)
        .invoke_handler(tauri::generate_handler![
            print_label,
            print_batch,
            configure_printer,
            device_settings,
            validate_firmware,
            flash_firmware,
            read_table,
            rasterize_pdf_page,
            scan_printers,
            connect_printer,
            list_serial_ports,
            list_serial_devices,
            connect_serial,
            disconnect_printer,
            printer_status,
            read_printing_history,
            read_key_function,
            printer_heartbeat,
            render_label_preview,
            read_rfid,
            console_unlock_line,
            unlock_rfid,
            get_label_size,
            save_label_size,
            list_label_sizes,
            delete_label_size,
            query_official_label_size,
            list_templates,
            read_template,
            list_fonts,
            import_font,
            font_preview_url,
            delete_font
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
