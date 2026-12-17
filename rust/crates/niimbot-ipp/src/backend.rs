//! Print backends: the virtual printer (default) and Bluetooth LE.

use std::fmt;
use std::sync::Mutex;

use niimbot_transport::{MockTransport, PrintOptions, PrinterSession};
#[cfg(feature = "serial")]
use niimbot_transport::Transport;

/// One label handed to a backend.
#[derive(Debug, Clone, Copy)]
pub struct PrintJobData<'a> {
    /// Job id assigned by the server.
    pub job_id: i32,
    /// Printhead width in dots.
    pub width: u16,
    /// Printer resolution.
    pub dpi: u32,
    /// Packed 1-bit rows, `ceil(width / 8)` bytes each.
    pub rows: &'a [Vec<u8>],
}

/// A destination for decoded labels.
pub trait Backend: fmt::Debug + Send + Sync {
    /// Short backend name for logs and the status page.
    fn name(&self) -> &str;

    /// Print one label, blocking until the printer accepted it.
    fn print(&self, job: PrintJobData<'_>) -> Result<(), String>;
}

/// A label recorded by [`MockBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockJob {
    pub job_id: i32,
    pub width: u16,
    pub dpi: u32,
    pub rows: Vec<Vec<u8>>,
}

/// In-memory backend that still runs the real print sequence against the
/// virtual printer from `niimbot-mock`, then records the rows.
#[derive(Debug, Default)]
pub struct MockBackend {
    jobs: Mutex<Vec<MockJob>>,
}

impl MockBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Labels printed so far, in order.
    pub fn jobs(&self) -> Vec<MockJob> {
        self.jobs.lock().expect("mock job list poisoned").clone()
    }

    /// Drop the recorded labels.
    pub fn clear(&self) {
        self.jobs.lock().expect("mock job list poisoned").clear();
    }

    fn record(&self, job: &MockJob) {
        self.jobs
            .lock()
            .expect("mock job list poisoned")
            .push(job.clone());
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start the async runtime: {e}"))
}

impl Backend for MockBackend {
    fn name(&self) -> &str {
        "mock"
    }

    fn print(&self, job: PrintJobData<'_>) -> Result<(), String> {
        let runtime = runtime()?;
        runtime.block_on(async {
            let mut session = PrinterSession::new(MockTransport::default_printer());
            session
                .connect()
                .await
                .map_err(|e| format!("virtual printer connect failed: {e}"))?;
            session
                .print_job(job.rows, job.width, &PrintOptions::default())
                .await
                .map_err(|e| format!("virtual printer rejected the job: {e}"))
        })?;
        self.record(&MockJob {
            job_id: job.job_id,
            width: job.width,
            dpi: job.dpi,
            rows: job.rows.to_vec(),
        });
        Ok(())
    }
}

/// Serial backend: open the SPP / USB CDC port, handshake, print, close.
///
/// A mutex serializes jobs because one COM port can only serve one print at
/// a time.
#[cfg(feature = "serial")]
#[derive(Debug)]
pub struct SerialBackend {
    /// OS port name (`COM11`, `/dev/ttyACM0`, ...).
    pub port: String,
    lock: Mutex<()>,
}

#[cfg(feature = "serial")]
impl SerialBackend {
    pub fn new(port: impl Into<String>) -> Self {
        Self {
            port: port.into(),
            lock: Mutex::new(()),
        }
    }
}

#[cfg(feature = "serial")]
impl Backend for SerialBackend {
    fn name(&self) -> &str {
        "serial"
    }

    fn print(&self, job: PrintJobData<'_>) -> Result<(), String> {
        let _guard = self.lock.lock().map_err(|_| "serial backend lock poisoned".to_string())?;
        let runtime = runtime()?;
        runtime.block_on(async {
            let transport = niimbot_transport::serial::SerialTransport::open(&self.port)
                .map_err(|e| format!("cannot open serial port {}: {e}", self.port))?;
            let mut session = PrinterSession::new(transport);
            session
                .connect()
                .await
                .map_err(|e| format!("printer handshake failed on {}: {e}", self.port))?;
            // Status both verifies the link and tells the session its limits.
            let _status = session
                .status()
                .await
                .map_err(|e| format!("printer status failed on {}: {e}", self.port))?;
            session
                .print_job(job.rows, job.width, &PrintOptions::default())
                .await
                .map_err(|e| format!("print failed: {e}"))?;
            let _ = session.transport_mut().close().await;
            Ok(())
        })
    }
}

#[cfg(all(test, feature = "serial"))]
mod tests {
    use super::*;

    #[test]
    fn serial_backend_reports_an_unopenable_port() {
        let backend = SerialBackend::new("NIIMBOT_NO_SUCH_PORT_999");
        let rows = vec![vec![0u8; 8]; 2];
        let err = backend
            .print(PrintJobData {
                job_id: 1,
                width: 64,
                dpi: 300,
                rows: &rows,
            })
            .unwrap_err();
        assert!(err.contains("cannot open serial port"), "unexpected: {err}");
    }
}

/// Bluetooth LE backend: scan, connect to the configured printer, print.
#[cfg(feature = "ble")]
#[derive(Debug)]
pub struct BleBackend {
    /// Address / peripheral id, or a substring of the advertised name.
    pub address: String,
    /// Scan duration before giving up.
    pub scan_timeout: std::time::Duration,
}

#[cfg(feature = "ble")]
impl BleBackend {
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
            scan_timeout: std::time::Duration::from_secs(5),
        }
    }
}

#[cfg(feature = "ble")]
impl Backend for BleBackend {
    fn name(&self) -> &str {
        "ble"
    }

    fn print(&self, job: PrintJobData<'_>) -> Result<(), String> {
        let runtime = runtime()?;
        runtime.block_on(async {
            let printers = niimbot_transport::ble::scan(self.scan_timeout)
                .await
                .map_err(|e| format!("BLE scan failed: {e}"))?;
            let printer = printers
                .into_iter()
                .find(|p| {
                    p.address.eq_ignore_ascii_case(&self.address)
                        || p.id.eq_ignore_ascii_case(&self.address)
                        || p.name.contains(&self.address)
                })
                .ok_or_else(|| format!("no NIIMBOT printer matching {:?}", self.address))?;
            let transport = printer
                .connect(niimbot_transport::BtleConfig::default())
                .await
                .map_err(|e| format!("BLE connect failed: {e}"))?;
            let mut session = PrinterSession::new(transport);
            session
                .connect()
                .await
                .map_err(|e| format!("printer handshake failed: {e}"))?;
            session
                .print_job(job.rows, job.width, &PrintOptions::default())
                .await
                .map_err(|e| format!("print failed: {e}"))
        })
    }
}
