//! NIIMBOT transports and the printer session state machine.
//!
//! The crate is split so only the BLE link needs real hardware:
//!
//! * [`Transport`] - async byte pipe (`write` / `read`),
//! * [`MockTransport`] - the virtual printer from `niimbot-mock` behind that
//!   trait, with knobs for fragmentation and dropped responses,
//! * [`PrinterSession`] - streaming reassembly, request/response correlation,
//!   timeouts and retries, status parsing and the full print job,
//! * `BtleTransport` (feature `ble`) - `btleplug` GATT transport for Windows
//!   (WinRT) and macOS (CoreBluetooth),
//! * `SerialTransport` (feature `serial`) - classic serial / Bluetooth SPP
//!   over a COM port on Windows, `/dev/tty.*` on macOS, `/dev/rfcomm*` on Linux.
//!
//! ```no_run
//! use niimbot_transport::{MockTransport, PrinterSession};
//!
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! let mut session = PrinterSession::new(MockTransport::default_printer());
//! session.connect().await?;
//! let status = session.status().await?;
//! println!("protocol {} max write {}", status.protocol_version, status.max_send_size);
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

pub mod console;
pub mod mock;
pub mod session;
pub mod transport;

#[cfg(feature = "ble")]
pub mod ble;
#[cfg(feature = "serial")]
pub mod serial;

pub use mock::MockTransport;
pub use session::{
    ConnectResult, PrintOptions, PrintStatus, PrinterSession, PrinterStatus, ProtocolVersion,
    SessionConfig, SessionError, DEFAULT_PRINTHEAD_WIDTH, FIRMWARE_CHUNK_SIZE, FIRMWARE_TIMEOUT,
};
pub use transport::{Transport, TransportError};

#[cfg(feature = "ble")]
pub use ble::{BleError, BtleConfig, BtleTransport, DiscoveredPrinter};

#[cfg(feature = "serial")]
pub use serial::{list_serial_ports, SerialConfig, SerialError, SerialTransport};

pub use console::{ConsoleError, ConsoleLink, CONSOLE_BAUD_RATE, CONSOLE_COMMAND_TIMEOUT};

#[cfg(feature = "serial")]
pub use console::UsbConsole;
