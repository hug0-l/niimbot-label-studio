//! USB-CDC debug console link (D11 Pro: `USB Serial Device (COM5)`,
//! USB VID:PID `3513:0001`).
//!
//! The console is a raw text line service on a separate USB CDC ACM port:
//! 115200 8N1, DTR/RTS on, CRLF-terminated lines. It is independent of the
//! SPP/BLE frame protocol (both can be open at the same time; the console
//! answers while the printer is on). See [`niimbot_protocol::console`] for
//! the `#20001` command builder and reply parser.
//!
//! [`ConsoleLink`] is the small interface the CLI uses, so offline tests can
//! substitute a fake link; [`UsbConsole`] is the real serial implementation
//! (feature `serial`).

use std::time::Duration;

pub use niimbot_protocol::console::LineBuffer;

/// Baud rate of the console port (the CDC link ignores it, but 115200 is what
/// the host enumeration expects).
pub const CONSOLE_BAUD_RATE: u32 = 115_200;
/// How long to wait for one command reply line.
pub const CONSOLE_COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

/// Errors from the console link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleError {
    /// The port could not be opened.
    Open {
        /// Port name.
        port: String,
        /// OS error text.
        message: String,
    },
    /// A read/write failed after the port was open.
    Io {
        /// Port name.
        port: String,
        /// OS error text.
        message: String,
    },
    /// No complete reply line arrived within the timeout.
    Timeout {
        /// Port name.
        port: String,
        /// How long the caller waited.
        waited: Duration,
    },
    /// This build has no serial support (`serial` feature off).
    NoSerialSupport,
}

impl std::fmt::Display for ConsoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConsoleError::Open { port, message } => {
                write!(
                    f,
                    "could not open the USB-CDC console port {port}: {message}"
                )
            }
            ConsoleError::Io { port, message } => {
                write!(f, "console port {port} failed: {message}")
            }
            ConsoleError::Timeout { port, waited } => write!(
                f,
                "no reply from the console port {port} within {:.1} s",
                waited.as_secs_f32()
            ),
            ConsoleError::NoSerialSupport => {
                f.write_str("this build has no serial support; rebuild with --features serial")
            }
        }
    }
}

impl std::error::Error for ConsoleError {}

/// A line-oriented console link: send one command, return one reply line.
pub trait ConsoleLink {
    /// Send `line` (the link appends CRLF) and return the next non-empty
    /// reply line (without the CRLF).
    fn send_command(&mut self, line: &str, timeout: Duration) -> Result<String, ConsoleError>;

    /// Human-readable description of the link for log lines.
    fn describe(&self) -> String {
        "console".to_string()
    }
}

#[cfg(feature = "serial")]
pub use serial_link::UsbConsole;

#[cfg(feature = "serial")]
mod serial_link {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    use serialport::{DataBits, FlowControl, Parity, SerialPort, StopBits};

    use super::{ConsoleError, ConsoleLink, LineBuffer, CONSOLE_BAUD_RATE};

    /// Open USB-CDC console port (real serial port).
    #[derive(Debug)]
    pub struct UsbConsole {
        port_name: String,
        port: Box<dyn SerialPort>,
        lines: LineBuffer,
    }

    impl UsbConsole {
        /// Open `port` at 115200 8N1, no flow control, DTR and RTS raised.
        pub fn open(port: &str) -> Result<Self, ConsoleError> {
            let name = port.trim().to_string();
            let open_error = |err: serialport::Error| ConsoleError::Open {
                port: name.clone(),
                message: err.to_string(),
            };
            let mut port = serialport::new(&name, CONSOLE_BAUD_RATE)
                .data_bits(DataBits::Eight)
                .parity(Parity::None)
                .stop_bits(StopBits::One)
                .flow_control(FlowControl::None)
                .timeout(Duration::from_millis(50))
                .open()
                .map_err(open_error)?;
            // The D11 Pro console answered with DTR/RTS raised (pyserial
            // default); keep both asserted like the Python lab helper.
            port.write_data_terminal_ready(true).map_err(open_error)?;
            port.write_request_to_send(true).map_err(open_error)?;
            Ok(Self {
                port_name: name,
                port,
                lines: LineBuffer::new(),
            })
        }

        /// Port name this link was opened on.
        pub fn port_name(&self) -> &str {
            &self.port_name
        }

        /// Write one CRLF-terminated line.
        pub fn write_line(&mut self, line: &str) -> Result<(), ConsoleError> {
            let mut data = Vec::with_capacity(line.len() + 2);
            data.extend_from_slice(line.as_bytes());
            data.extend_from_slice(b"\r\n");
            let io_error = |err: std::io::Error| ConsoleError::Io {
                port: self.port_name.clone(),
                message: err.to_string(),
            };
            self.port.write_all(&data).map_err(io_error)?;
            self.port.flush().map_err(io_error)?;
            Ok(())
        }

        /// Read the next non-empty reply line, waiting at most `timeout`.
        pub fn read_line(&mut self, timeout: Duration) -> Result<String, ConsoleError> {
            let deadline = Instant::now() + timeout;
            loop {
                if let Some(line) = self.lines.next_line() {
                    if line.is_empty() {
                        continue;
                    }
                    return Ok(line);
                }
                if Instant::now() >= deadline {
                    return Err(ConsoleError::Timeout {
                        port: self.port_name.clone(),
                        waited: timeout,
                    });
                }
                let mut buf = [0u8; 128];
                match self.port.read(&mut buf) {
                    Ok(0) => {}
                    Ok(n) => self.lines.push(&buf[..n]),
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted
                        ) => {}
                    Err(err) => {
                        return Err(ConsoleError::Io {
                            port: self.port_name.clone(),
                            message: err.to_string(),
                        })
                    }
                }
            }
        }
    }

    impl ConsoleLink for UsbConsole {
        fn send_command(&mut self, line: &str, timeout: Duration) -> Result<String, ConsoleError> {
            self.write_line(line)?;
            self.read_line(timeout)
        }

        fn describe(&self) -> String {
            format!("USB-CDC console {}", self.port_name)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn opening_an_unknown_console_port_reports_its_name() {
            let err = UsbConsole::open("NIIMBOT-TEST-NO-SUCH-CONSOLE").unwrap_err();
            assert!(matches!(err, ConsoleError::Open { .. }), "{err:?}");
            assert!(err.to_string().contains("NIIMBOT-TEST-NO-SUCH-CONSOLE"));
        }
    }
}
