//! Print backends: the virtual printer (default) and Bluetooth LE.

use std::fmt;
use std::sync::Mutex;

use niimbot_transport::{MockTransport, PrintOptions, PrinterSession};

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
