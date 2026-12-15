//! Serial transport (Bluetooth SPP / USB CDC) via `serialport`.
//!
//! NIIMBOT printers that expose the Bluetooth Classic SPP profile appear as a
//! virtual COM port on Windows (`COM11`, ...), a `/dev/tty.*` device on macOS
//! or `/dev/rfcomm*` on Linux. The link is a plain 115200 8N1 byte stream, so
//! the transport is simple: a background reader thread pumps received bytes
//! into a channel and the async side implements [`Transport`] on top.
//!
//! Enable with the `serial` feature.

use std::fmt;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use async_trait::async_trait;
use serialport::SerialPort;
use tokio::sync::mpsc;

use crate::transport::{Transport, TransportError};

/// Baud rate used by NIIMBOT serial links.
pub const DEFAULT_BAUD_RATE: u32 = 115_200;
/// Blocking read timeout; also bounds how long shutdown waits for the reader.
pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_millis(100);
/// Buffer of the reader thread.
const READ_BUFFER: usize = 1024;

/// Serial link tuning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialConfig {
    /// Baud rate (8 data bits, no parity, 1 stop bit, no flow control).
    pub baud_rate: u32,
    /// How long a blocking read waits before checking the stop flag again.
    pub read_timeout: Duration,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            baud_rate: DEFAULT_BAUD_RATE,
            read_timeout: DEFAULT_READ_TIMEOUT,
        }
    }
}

/// Errors from serial port discovery and opening.
#[derive(Debug)]
pub enum SerialError {
    /// The port could not be opened (missing, busy, permission denied).
    Open {
        port: String,
        source: serialport::Error,
    },
    /// Port enumeration failed.
    List(serialport::Error),
    /// The background reader thread could not be started.
    Reader { port: String, source: io::Error },
}

impl fmt::Display for SerialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SerialError::Open { port, source } => {
                write!(f, "could not open serial port {port}: {source}")
            }
            SerialError::List(source) => write!(f, "could not list serial ports: {source}"),
            SerialError::Reader { port, source } => {
                write!(f, "could not start the reader for {port}: {source}")
            }
        }
    }
}

impl std::error::Error for SerialError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SerialError::Open { source, .. } | SerialError::List(source) => Some(source),
            SerialError::Reader { source, .. } => Some(source),
        }
    }
}

/// One serial port with the OS description, when the platform reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPortDetails {
    /// OS port name (`COM11`, `/dev/tty.*`, `/dev/rfcomm0`, ...).
    pub port_name: String,
    /// Link kind: `usb`, `bluetooth`, `pci` or `unknown`.
    pub kind: String,
    /// Human-readable OS description (Windows PnP friendly name, USB product,
    /// macOS IOKit / Linux sysfs product), without the port suffix.
    pub description: Option<String>,
    /// USB vendor id, when the port is a USB device.
    pub vid: Option<u16>,
    /// USB product id, when the port is a USB device.
    pub pid: Option<u16>,
    /// USB manufacturer string, when reported.
    pub manufacturer: Option<String>,
    /// USB product string, when reported.
    pub product: Option<String>,
}

/// Clean an OS port description: trim it and drop a trailing `(COM11)` suffix
/// so callers can append the port once.
fn clean_description(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let without_suffix = match trimmed.rfind('(') {
        Some(index)
            if trimmed.ends_with(')')
                && trimmed[index + 1..trimmed.len() - 1].starts_with(|c: char| c.is_ascii_alphabetic()) =>
        {
            trimmed[..index].trim_end()
        }
        _ => trimmed,
    };
    (!without_suffix.is_empty()).then(|| without_suffix.to_string())
}

/// Every serial port with its OS description, sorted by port name.
///
/// `description` comes from the platform enumeration (Windows PnP friendly
/// names, macOS IOKit, Linux sysfs). Only what the OS reports is included;
/// NIIMBOT identification happens separately via the protocol handshake.
pub fn list_serial_port_details() -> Result<Vec<SerialPortDetails>, SerialError> {
    let mut ports: Vec<SerialPortDetails> = serialport::available_ports()
        .map_err(SerialError::List)?
        .into_iter()
        .map(|info| {
            let name = info.port_name.trim().to_string();
            let (kind, description, vid, pid, manufacturer, product) = match info.port_type {
                serialport::SerialPortType::UsbPort(usb) => {
                    let product = usb
                        .product
                        .as_deref()
                        .and_then(clean_description)
                        .filter(|text| !text.eq_ignore_ascii_case(&name));
                    let manufacturer = usb
                        .manufacturer
                        .as_deref()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .map(str::to_string);
                    let description = product
                        .clone()
                        .or_else(|| manufacturer.clone())
                        .or_else(|| {
                            Some(format!(
                                "USB serial {:04x}:{:04x}",
                                usb.vid, usb.pid
                            ))
                        });
                    (
                        "usb".to_string(),
                        description,
                        Some(usb.vid),
                        Some(usb.pid),
                        manufacturer,
                        product,
                    )
                }
                serialport::SerialPortType::BluetoothPort => {
                    ("bluetooth".to_string(), None, None, None, None, None)
                }
                serialport::SerialPortType::PciPort => {
                    ("pci".to_string(), None, None, None, None, None)
                }
                serialport::SerialPortType::Unknown => {
                    ("unknown".to_string(), None, None, None, None, None)
                }
            };
            SerialPortDetails {
                port_name: name,
                kind,
                description,
                vid,
                pid,
                manufacturer,
                product,
            }
        })
        .collect();
    ports.sort_by(|a, b| a.port_name.cmp(&b.port_name));
    Ok(ports)
}

/// Names of the serial ports available on this machine, sorted.
///
/// Returns an empty list when no port exists; an error only when the OS
/// enumeration itself fails.
pub fn list_serial_ports() -> Result<Vec<String>, SerialError> {
    let mut ports: Vec<String> = serialport::available_ports()
        .map_err(SerialError::List)?
        .into_iter()
        .map(|info| info.port_name)
        .collect();
    ports.sort();
    Ok(ports)
}

/// A [`Transport`] over one serial port.
///
/// Writes go straight to the port; reads come from the background reader
/// thread, so a cancelled `read` future loses no bytes.
pub struct SerialTransport {
    port_name: String,
    baud_rate: u32,
    /// Write side; `None` after [`Self::disconnect`].
    port: Option<Box<dyn SerialPort>>,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl fmt::Debug for SerialTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SerialTransport")
            .field("port_name", &self.port_name)
            .field("baud_rate", &self.baud_rate)
            .field("open", &self.port.is_some())
            .finish_non_exhaustive()
    }
}

impl SerialTransport {
    /// Open `port` at the default 115200 8N1 and start the reader thread.
    pub fn open(port: &str) -> Result<Self, SerialError> {
        Self::open_with_config(port, SerialConfig::default())
    }

    /// Open `port` with explicit tuning.
    pub fn open_with_config(port: &str, config: SerialConfig) -> Result<Self, SerialError> {
        let port_name = port.trim().to_string();
        let open_error = |source| SerialError::Open {
            port: port_name.clone(),
            source,
        };
        let port = serialport::new(&port_name, config.baud_rate)
            .timeout(config.read_timeout)
            .open()
            .map_err(open_error)?;
        let mut reader_port = port.try_clone().map_err(open_error)?;

        let (tx, rx) = mpsc::unbounded_channel();
        let stop = Arc::new(AtomicBool::new(false));
        let reader_stop = Arc::clone(&stop);
        let thread_name = format!("niimbot-serial-{port_name}");
        let reader = std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                let mut buffer = [0u8; READ_BUFFER];
                while !reader_stop.load(Ordering::Relaxed) {
                    match reader_port.read(&mut buffer) {
                        // A timeout can surface as Ok(0) or TimedOut.
                        Ok(0) => {}
                        Ok(n) => {
                            if tx.send(buffer[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(err)
                            if matches!(
                                err.kind(),
                                io::ErrorKind::TimedOut
                                    | io::ErrorKind::WouldBlock
                                    | io::ErrorKind::Interrupted
                            ) => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|source| SerialError::Reader {
                port: port_name.clone(),
                source,
            })?;

        Ok(Self {
            port_name,
            baud_rate: config.baud_rate,
            port: Some(port),
            rx,
            stop,
            reader: Some(reader),
        })
    }

    /// The port this transport was opened on, e.g. `COM11`.
    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    /// Baud rate the port was opened with.
    pub fn baud_rate(&self) -> u32 {
        self.baud_rate
    }

    /// Whether the port is still open.
    pub fn is_open(&self) -> bool {
        self.port.is_some()
    }

    /// Close the port and wait for the reader thread to exit.
    ///
    /// Waits at most one read timeout; safe to call more than once.
    pub fn disconnect(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Dropping the write handle closes the OS port.
        self.port = None;
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Drop for SerialTransport {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[async_trait]
impl Transport for SerialTransport {
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let Some(port) = self.port.as_mut() else {
            return Err(TransportError::Closed);
        };
        port.write_all(data).map_err(TransportError::io)?;
        // Do not call flush()/FlushFileBuffers here: on Windows Bluetooth SPP
        // every flush waits for the radio round-trip (~250 ms), which turned a
        // 472-row label into a four-minute job. WriteFile already hands the
        // bytes to the driver; the reader thread drains responses.
        Ok(())
    }

    async fn read(&mut self) -> Result<Vec<u8>, TransportError> {
        match self.rx.recv().await {
            Some(chunk) => Ok(chunk),
            // The reader thread exited: the link is gone.
            None => Err(TransportError::Closed),
        }
    }

    async fn close(&mut self) -> Result<(), TransportError> {
        self.disconnect();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_serial_ports_never_panics() {
        match list_serial_ports() {
            Ok(ports) => {
                for port in ports {
                    assert!(!port.is_empty(), "port names are never empty");
                }
            }
            // Enumeration may be unavailable (sandbox, no OS backend): the
            // error must still be a readable message, not a panic.
            Err(err) => assert!(!err.to_string().is_empty()),
        }
    }

    #[test]
    fn os_descriptions_drop_the_port_suffix_and_blanks() {
        assert_eq!(
            clean_description("Standard Serial over Bluetooth link (COM11)"),
            Some("Standard Serial over Bluetooth link".to_string())
        );
        assert_eq!(
            clean_description("  USB Serial Port (COM3)  "),
            Some("USB Serial Port".to_string())
        );
        assert_eq!(clean_description("Plain label"), Some("Plain label".to_string()));
        assert_eq!(clean_description("(COM4)"), None);
        assert_eq!(clean_description("   "), None);
    }

    #[test]
    fn detailed_serial_listing_matches_the_port_list() {
        match (list_serial_ports(), list_serial_port_details()) {
            (Ok(names), Ok(details)) => {
                let detail_names: Vec<String> =
                    details.iter().map(|d| d.port_name.clone()).collect();
                assert_eq!(names, detail_names);
                for detail in details {
                    assert!(!detail.kind.is_empty());
                    if let Some(description) = detail.description {
                        assert!(!description.is_empty());
                        assert!(!description.ends_with(')'));
                    }
                }
            }
            (Err(_), Err(_)) => {}
            other => panic!("port listings disagree: {other:?}"),
        }
    }

    #[test]
    fn opening_an_unknown_port_reports_its_name() {
        let err = SerialTransport::open("NIIMBOT-TEST-NO-SUCH-PORT").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("NIIMBOT-TEST-NO-SUCH-PORT"), "{message}");
        assert!(matches!(err, SerialError::Open { .. }));
    }
}
