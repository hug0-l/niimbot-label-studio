//! The IPP server: HTTP listener, operation dispatch, job table and the
//! document -> rows -> printer pipeline.

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backend::{Backend, MockBackend, MockJob, PrintJobData};
use crate::config::{BackendKind, Config};
use crate::http;
use crate::ipp::{group, operation, status, tag, Attribute, Message, MessageBuilder};
use crate::pipeline::{self, DecodeError, Target};

/// Job states from RFC 8011 section 5.3.7.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Pending,
    Processing,
    Canceled,
    Aborted,
    Completed,
}

impl JobState {
    fn code(self) -> i32 {
        match self {
            JobState::Pending => 3,
            JobState::Processing => 5,
            JobState::Canceled => 7,
            JobState::Aborted => 8,
            JobState::Completed => 9,
        }
    }

    fn reasons(self) -> &'static str {
        match self {
            JobState::Pending => "none",
            JobState::Processing => "none",
            JobState::Canceled => "job-canceled-by-user",
            JobState::Aborted => "aborted-by-system",
            JobState::Completed => "job-completed-successfully",
        }
    }

    fn is_terminal(self) -> bool {
        matches!(
            self,
            JobState::Canceled | JobState::Aborted | JobState::Completed
        )
    }
}

/// A job tracked by the server.
#[derive(Debug, Clone)]
pub struct JobInfo {
    pub id: i32,
    pub uri: String,
    pub printer_uri: String,
    pub name: String,
    pub user: String,
    pub document_format: String,
    pub state: JobState,
    pub state_message: Option<String>,
    pub created: SystemTime,
    pub width: u16,
    pub height: u32,
    pub octets: usize,
}

impl JobInfo {
    fn is_terminal(&self) -> bool {
        self.state.is_terminal()
    }
}

struct Shared {
    config: Config,
    backend: Arc<dyn Backend>,
    mock: Option<Arc<MockBackend>>,
    printer_uri: String,
    jobs: Mutex<Vec<JobInfo>>,
    pending_docs: Mutex<HashMap<i32, Vec<u8>>>,
    next_job_id: AtomicI32,
    shutdown: AtomicBool,
    started: Instant,
}

/// Cloneable control handle for a running [`Server`].
#[derive(Clone)]
pub struct ServerHandle {
    shared: Arc<Shared>,
}

impl ServerHandle {
    /// Ask the accept loop to stop after the next connection.
    pub fn shutdown(&self) {
        self.shared.shutdown.store(true, Ordering::Relaxed);
    }

    /// Whether shutdown was requested.
    pub fn is_shutdown(&self) -> bool {
        self.shared.shutdown.load(Ordering::Relaxed)
    }

    /// Snapshot of the job table.
    pub fn jobs(&self) -> Vec<JobInfo> {
        self.shared
            .jobs
            .lock()
            .expect("job table poisoned")
            .clone()
    }

    /// Labels recorded by the mock backend (empty for other backends).
    pub fn mock_jobs(&self) -> Vec<MockJob> {
        self.shared
            .mock
            .as_ref()
            .map(|mock| mock.jobs())
            .unwrap_or_default()
    }

    /// URI clients should print to.
    pub fn printer_uri(&self) -> &str {
        &self.shared.printer_uri
    }
}

/// A bound IPP server.
pub struct Server {
    listener: TcpListener,
    shared: Arc<Shared>,
}

impl Server {
    /// Bind the listener and prepare the backend.
    pub fn bind(config: Config) -> io::Result<Self> {
        let listener = TcpListener::bind(config.addr)?;
        // With port 0 the OS picked the port; keep the URI in sync with it.
        let mut config = config;
        config.addr = listener.local_addr()?;
        let (backend, mock): (Arc<dyn Backend>, Option<Arc<MockBackend>>) = match &config.backend {
            BackendKind::Mock => {
                let mock = Arc::new(MockBackend::new());
                (mock.clone(), Some(mock))
            }
            #[cfg(feature = "ble")]
            BackendKind::Ble { address } => (
                Arc::new(crate::backend::BleBackend::new(address.clone())),
                None,
            ),
            #[cfg(feature = "serial")]
            BackendKind::Serial { port } => (
                Arc::new(crate::backend::SerialBackend::new(port.clone())),
                None,
            ),
        };
        let printer_uri = config.printer_uri();
        Ok(Self {
            listener,
            shared: Arc::new(Shared {
                config,
                backend,
                mock,
                printer_uri,
                jobs: Mutex::new(Vec::new()),
                pending_docs: Mutex::new(HashMap::new()),
                next_job_id: AtomicI32::new(1),
                shutdown: AtomicBool::new(false),
                started: Instant::now(),
            }),
        })
    }

    /// Actual listener address (useful with port 0).
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Control handle.
    pub fn handle(&self) -> ServerHandle {
        ServerHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Serve until a shutdown is requested.
    pub fn serve(self) -> io::Result<()> {
        self.serve_until(None)
    }

    /// Serve exactly one connection, then return (used by `--once` and tests).
    pub fn serve_once(self) -> io::Result<()> {
        self.serve_until(Some(1))
    }

    /// Serve at most `max_connections` connections (`None` = forever).
    ///
    /// With a limit, connections are handled inline so the function only
    /// returns once every job they produced is recorded.
    pub fn serve_until(self, max_connections: Option<usize>) -> io::Result<()> {
        let mut handled = 0usize;
        let mut workers: Vec<JoinHandle<()>> = Vec::new();
        while !self.shared.shutdown.load(Ordering::Relaxed) {
            if max_connections.is_some_and(|max| handled >= max) {
                break;
            }
            let (stream, _) = match self.listener.accept() {
                Ok(pair) => pair,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            handled += 1;
            let shared = Arc::clone(&self.shared);
            if max_connections.is_some() {
                handle_connection(&shared, stream);
            } else {
                workers.push(thread::spawn(move || handle_connection(&shared, stream)));
            }
        }
        for worker in workers {
            let _ = worker.join();
        }
        Ok(())
    }
}

fn handle_connection(shared: &Shared, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    match http::read_request(&mut stream, shared.config.max_body) {
        Ok(Some(request)) => {
            let (code, content_type, body) = route(shared, &request);
            let _ = http::write_response(&mut stream, code, content_type, &body);
        }
        Ok(None) => {}
        Err(http::HttpError::TooLarge) => {
            let _ = http::write_response(
                &mut stream,
                413,
                "text/plain; charset=utf-8",
                b"request body too large",
            );
        }
        Err(err) => {
            let _ = http::write_response(
                &mut stream,
                400,
                "text/plain; charset=utf-8",
                err.to_string().as_bytes(),
            );
        }
    }
}

fn route(shared: &Shared, request: &http::Request) -> (u16, &'static str, Vec<u8>) {
    match request.method.as_str() {
        "POST" => {
            let content_type = request.header("content-type").unwrap_or("application/ipp");
            if !content_type
                .to_ascii_lowercase()
                .starts_with("application/ipp")
            {
                return (
                    400,
                    "text/plain; charset=utf-8",
                    b"IPP requests must use Content-Type: application/ipp".to_vec(),
                );
            }
            let response = handle_ipp(shared, &request.body);
            (200, "application/ipp", response)
        }
        "GET" => (
            200,
            "text/plain; charset=utf-8",
            status_page(shared).into_bytes(),
        ),
        "HEAD" => (200, "text/plain; charset=utf-8", Vec::new()),
        _ => (
            405,
            "text/plain; charset=utf-8",
            b"only GET, HEAD and POST are supported".to_vec(),
        ),
    }
}

fn status_page(shared: &Shared) -> String {
    let jobs = shared.jobs.lock().expect("job table poisoned").len();
    format!(
        "NIIMBOT IPP bridge\nprinter: {}\nbackend: {}\njobs: {jobs}\n",
        shared.printer_uri,
        shared.backend.name()
    )
}

// ---------------------------------------------------------------------------
// IPP operation dispatch
// ---------------------------------------------------------------------------

fn handle_ipp(shared: &Shared, body: &[u8]) -> Vec<u8> {
    let message = match Message::parse(body) {
        Ok(message) => message,
        Err(err) => {
            return error_response(
                (1, 1),
                0,
                status::BAD_REQUEST,
                &format!("malformed IPP message: {err}"),
            )
        }
    };
    let version = message.version();
    if message.version_major == 0 || message.version_major > 2 {
        return error_response(
            version,
            message.request_id,
            status::VERSION_NOT_SUPPORTED,
            "only IPP 1.1 and 2.0 are supported",
        );
    }
    match message
        .operation_attribute("attributes-charset")
        .and_then(Attribute::as_str)
    {
        Some(charset) if charset.eq_ignore_ascii_case("utf-8") => {}
        Some(charset) => {
            return error_response(
                version,
                message.request_id,
                status::CHARSET_NOT_SUPPORTED,
                &format!("charset {charset} is not supported"),
            )
        }
        None => {
            return error_response(
                version,
                message.request_id,
                status::BAD_REQUEST,
                "attributes-charset is required",
            )
        }
    }

    match message.code {
        operation::GET_PRINTER_ATTRIBUTES => get_printer_attributes(shared, &message),
        operation::VALIDATE_JOB => validate_job(&message),
        operation::PRINT_JOB => print_job(shared, &message),
        operation::CREATE_JOB => create_job(shared, &message),
        operation::SEND_DOCUMENT => send_document(shared, &message),
        operation::CANCEL_JOB => cancel_job(shared, &message),
        operation::GET_JOBS => get_jobs(shared, &message),
        operation::GET_JOB_ATTRIBUTES => get_job_attributes(shared, &message),
        other => error_response(
            version,
            message.request_id,
            status::OPERATION_NOT_SUPPORTED,
            &format!("operation 0x{other:04x} is not supported"),
        ),
    }
}

fn error_response(version: (u8, u8), request_id: u32, code: u16, message: &str) -> Vec<u8> {
    let mut builder = MessageBuilder::new(version, code, request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    builder.string(tag::TEXT_WITHOUT_LANGUAGE, "status-message", message);
    builder.finish()
}

fn ok_response(message: &Message) -> Vec<u8> {
    let mut builder = MessageBuilder::new(message.version(), status::OK, message.request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    builder.finish()
}

fn requested_format(message: &Message) -> String {
    message
        .operation_attribute("document-format")
        .and_then(Attribute::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| "application/pdf".to_string())
}

// ---------------------------------------------------------------------------
// Get-Printer-Attributes
// ---------------------------------------------------------------------------

fn get_printer_attributes(shared: &Shared, message: &Message) -> Vec<u8> {
    let requested: Vec<String> = message
        .operation_attribute("requested-attributes")
        .map(|attr| attr.strings().map(ToString::to_string).collect())
        .unwrap_or_default();
    let everything = requested.is_empty()
        || requested
            .iter()
            .any(|name| matches!(name.as_str(), "all" | "printer-description" | "job-template"));

    let mut builder = MessageBuilder::new(message.version(), status::OK, message.request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    builder.group(group::PRINTER_ATTRIBUTES);
    for attribute in printer_attributes(shared) {
        if everything || requested.contains(&attribute.name) {
            write_attribute(&mut builder, &attribute);
        }
    }
    builder.finish()
}

fn write_attribute(builder: &mut MessageBuilder, attribute: &Attribute) {
    for (index, value) in attribute.values.iter().enumerate() {
        if index == 0 {
            builder.attribute(attribute.tag, &attribute.name, value);
        } else {
            builder.additional_value(attribute.tag, value);
        }
    }
}

fn string_attribute(tag: u8, name: &str, value: impl Into<String>) -> Attribute {
    Attribute::new(tag, name, value.into().into_bytes())
}

fn integer_attribute(tag: u8, name: &str, value: i32) -> Attribute {
    Attribute::new(tag, name, value.to_be_bytes().to_vec())
}

fn boolean_attribute(name: &str, value: bool) -> Attribute {
    Attribute::new(tag::BOOLEAN, name, vec![u8::from(value)])
}

fn resolution_attribute(name: &str, dpi: u32) -> Attribute {
    let dpi = dpi as i32;
    let mut value = Vec::with_capacity(9);
    value.extend_from_slice(&dpi.to_be_bytes());
    value.extend_from_slice(&dpi.to_be_bytes());
    value.push(3);
    Attribute::new(tag::RESOLUTION, name, value)
}

fn set_attribute(tag: u8, name: &str, values: impl IntoIterator<Item = String>) -> Attribute {
    Attribute {
        tag,
        name: name.to_string(),
        values: values.into_iter().map(String::into_bytes).collect(),
    }
}

/// Stable UUID derived from the printer URI (FNV-1a, formatted as a v4 UUID).
fn printer_uuid(shared: &Shared) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in shared.printer_uri.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&hash.to_be_bytes());
    bytes[8..].copy_from_slice(&(hash.rotate_left(17) ^ 0x9e37_79b9_7f4a_7c15).to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "urn:uuid:{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn http_base(shared: &Shared) -> String {
    let base = shared
        .printer_uri
        .strip_suffix("/ipp/print")
        .unwrap_or(&shared.printer_uri);
    base.replacen("ipp://", "http://", 1)
}

fn printer_attributes(shared: &Shared) -> Vec<Attribute> {
    let config = &shared.config;
    let width_mm = config.width_mm().round() as i64;
    let max_mm = config.max_height_mm().round() as i64;
    let label_media = format!("custom_{width_mm}x{}mm", config.label_height_mm.max(1));
    let media_max = format!("custom_{width_mm}x{max_mm}mm");
    let queued = shared
        .jobs
        .lock()
        .expect("job table poisoned")
        .iter()
        .filter(|job| !job.is_terminal())
        .count() as i32;

    let mut attributes = vec![
        string_attribute(tag::URI, "printer-uri-supported", &shared.printer_uri),
        string_attribute(tag::KEYWORD, "uri-authentication-supported", "none"),
        string_attribute(tag::KEYWORD, "uri-security-supported", "none"),
        string_attribute(tag::NAME_WITHOUT_LANGUAGE, "printer-name", &config.printer_name),
        string_attribute(
            tag::TEXT_WITHOUT_LANGUAGE,
            "printer-info",
            format!("{} IPP bridge", config.printer_name),
        ),
        string_attribute(
            tag::TEXT_WITHOUT_LANGUAGE,
            "printer-make-and-model",
            format!("{} (niimbot-ipp)", config.printer_name),
        ),
        string_attribute(
            tag::TEXT_WITHOUT_LANGUAGE,
            "printer-device-id",
            format!("MFG:NIIMBOT;MDL:{};CMD:IPP;", config.printer_name),
        ),
        string_attribute(tag::URI, "printer-uuid", printer_uuid(shared)),
        string_attribute(tag::URI, "printer-more-info", http_base(shared)),
        integer_attribute(tag::ENUM, "printer-state", 3),
        string_attribute(tag::KEYWORD, "printer-state-reasons", "none"),
        boolean_attribute("printer-is-accepting-jobs", true),
        set_attribute(
            tag::KEYWORD,
            "ipp-versions-supported",
            ["1.1".to_string(), "2.0".to_string()],
        ),
        set_attribute(
            tag::KEYWORD,
            "ipp-features-supported",
            ["ipp-everywhere".to_string()],
        ),
        boolean_attribute("job-ids-supported", true),
        set_attribute(
            tag::CHARSET,
            "charset-supported",
            ["utf-8".to_string()],
        ),
        set_attribute(
            tag::NATURAL_LANGUAGE,
            "natural-language-supported",
            ["en".to_string()],
        ),
        set_attribute(
            tag::MIME_MEDIA_TYPE,
            "document-format-supported",
            pipeline::SUPPORTED_FORMATS
                .iter()
                .map(|format| (*format).to_string()),
        ),
        string_attribute(
            tag::MIME_MEDIA_TYPE,
            "document-format-default",
            "application/pdf",
        ),
        resolution_attribute("printer-resolution-supported", config.dpi),
        resolution_attribute("printer-resolution-default", config.dpi),
        set_attribute(tag::KEYWORD, "sides-supported", ["one-sided".to_string()]),
        string_attribute(tag::KEYWORD, "sides-default", "one-sided"),
        set_attribute(
            tag::KEYWORD,
            "media-supported",
            [label_media.clone(), media_max],
        ),
        string_attribute(tag::KEYWORD, "media-default", label_media),
        boolean_attribute("color-supported", false),
        set_attribute(tag::KEYWORD, "compression-supported", ["none".to_string()]),
        string_attribute(tag::KEYWORD, "pdl-override-supported", "not-attempted"),
        boolean_attribute("multiple-document-jobs-supported", false),
        integer_attribute(tag::INTEGER, "queued-job-count", queued),
        integer_attribute(
            tag::INTEGER,
            "printer-up-time",
            shared.started.elapsed().as_secs().max(1) as i32,
        ),
        set_attribute(
            tag::KEYWORD,
            "job-creation-attributes-supported",
            [
                "copies",
                "media",
                "sides",
                "document-format",
                "job-name",
                "requesting-user-name",
            ]
            .map(ToString::to_string),
        ),
    ];

    let mut operations = Attribute::new(
        tag::ENUM,
        "operations-supported",
        (operation::PRINT_JOB as i32).to_be_bytes().to_vec(),
    );
    for op in [
        operation::VALIDATE_JOB,
        operation::CREATE_JOB,
        operation::SEND_DOCUMENT,
        operation::CANCEL_JOB,
        operation::GET_JOB_ATTRIBUTES,
        operation::GET_JOBS,
        operation::GET_PRINTER_ATTRIBUTES,
    ] {
        operations.values.push((op as i32).to_be_bytes().to_vec());
    }
    attributes.push(operations);
    attributes
}

// ---------------------------------------------------------------------------
// Validate-Job
// ---------------------------------------------------------------------------

fn validate_job(message: &Message) -> Vec<u8> {
    let format = requested_format(message);
    if !pipeline::is_supported(&format) {
        return error_response(
            message.version(),
            message.request_id,
            status::DOCUMENT_FORMAT_NOT_SUPPORTED,
            &format!("{format} is not supported"),
        );
    }
    if let Some(sides) = message
        .operation_attribute("sides")
        .and_then(Attribute::as_str)
    {
        if sides != "one-sided" {
            return error_response(
                message.version(),
                message.request_id,
                status::ATTRIBUTES_OR_VALUES_NOT_SUPPORTED,
                "only one-sided printing is supported",
            );
        }
    }
    if let Some(copies) = message
        .operation_attribute("copies")
        .and_then(Attribute::as_i32)
    {
        if copies < 1 {
            return error_response(
                message.version(),
                message.request_id,
                status::BAD_REQUEST,
                "copies must be at least 1",
            );
        }
    }
    ok_response(message)
}

// ---------------------------------------------------------------------------
// Job creation / processing
// ---------------------------------------------------------------------------

struct JobFailure {
    code: u16,
    message: String,
}

fn job_uri(shared: &Shared, id: i32) -> String {
    let base = shared
        .printer_uri
        .strip_suffix("/ipp/print")
        .unwrap_or(&shared.printer_uri);
    format!("{base}/jobs/{id}")
}

fn make_job(shared: &Shared, message: &Message, format: &str) -> JobInfo {
    let id = shared.next_job_id.fetch_add(1, Ordering::Relaxed);
    JobInfo {
        id,
        uri: job_uri(shared, id),
        printer_uri: shared.printer_uri.clone(),
        name: message
            .operation_attribute("job-name")
            .and_then(Attribute::as_str)
            .unwrap_or("Untitled")
            .to_string(),
        user: message
            .operation_attribute("requesting-user-name")
            .and_then(Attribute::as_str)
            .unwrap_or("")
            .to_string(),
        document_format: format.to_string(),
        state: JobState::Pending,
        state_message: None,
        created: SystemTime::now(),
        width: shared.config.width,
        height: 0,
        octets: 0,
    }
}

fn job_snapshot(shared: &Shared, id: i32) -> Option<JobInfo> {
    shared
        .jobs
        .lock()
        .expect("job table poisoned")
        .iter()
        .find(|job| job.id == id)
        .cloned()
}

fn update_job(shared: &Shared, id: i32, update: impl FnOnce(&mut JobInfo)) {
    if let Some(job) = shared
        .jobs
        .lock()
        .expect("job table poisoned")
        .iter_mut()
        .find(|job| job.id == id)
    {
        update(job);
    }
}

fn process_job(shared: &Shared, id: i32, data: &[u8], format: &str) -> Result<(), JobFailure> {
    eprintln!(
        "[niimbot-ippd] job {id}: format {format}, {} bytes, backend {}",
        data.len(),
        shared.backend.name()
    );
    update_job(shared, id, |job| {
        job.state = JobState::Processing;
        job.state_message = None;
        job.octets = data.len();
    });
    let target = Target {
        width: shared.config.width,
        dpi: shared.config.dpi,
        max_height: shared.config.max_height,
    };
    let decoded = match pipeline::decode(data, format, target) {
        Ok(decoded) => decoded,
        Err(err) => {
            eprintln!("[niimbot-ippd] job {id}: decode failed: {err}");
            let code = match &err {
                DecodeError::Unsupported(_) => status::DOCUMENT_FORMAT_NOT_SUPPORTED,
                DecodeError::TooLarge { .. } => status::ATTRIBUTES_OR_VALUES_NOT_SUPPORTED,
                DecodeError::Invalid(_) => status::DOCUMENT_FORMAT_ERROR,
                DecodeError::Io(_) => status::INTERNAL_ERROR,
            };
            let message = err.to_string();
            update_job(shared, id, |job| {
                job.state = JobState::Aborted;
                job.state_message = Some(message.clone());
            });
            return Err(JobFailure { code, message });
        }
    };
    if let Err(message) = shared.backend.print(PrintJobData {
        job_id: id,
        width: decoded.width,
        dpi: shared.config.dpi,
        rows: &decoded.rows,
    }) {
        eprintln!("[niimbot-ippd] job {id}: printer failed: {message}");
        update_job(shared, id, |job| {
            job.state = JobState::Aborted;
            job.state_message = Some(message.clone());
        });
        return Err(JobFailure {
            code: status::INTERNAL_ERROR,
            message,
        });
    }
    let decoded_height = decoded.height();
    update_job(shared, id, |job| {
        job.state = JobState::Completed;
        job.width = decoded.width;
        job.height = decoded_height;
    });
    eprintln!(
        "[niimbot-ippd] job {id}: printed {}x{} dots",
        decoded.width, decoded_height
    );
    Ok(())
}

fn job_group(builder: &mut MessageBuilder, job: &JobInfo, requested: &[String], everything: bool) {
    builder.group(group::JOB_ATTRIBUTES);
    // job-uri, job-id and job-state are always returned: they identify the job.
    write_attribute(builder, &string_attribute(tag::URI, "job-uri", &job.uri));
    write_attribute(builder, &integer_attribute(tag::INTEGER, "job-id", job.id));
    write_attribute(
        builder,
        &integer_attribute(tag::ENUM, "job-state", job.state.code()),
    );
    let mut write = |attribute: Attribute| {
        if everything || requested.contains(&attribute.name) {
            write_attribute(builder, &attribute);
        }
    };
    write(string_attribute(
        tag::KEYWORD,
        "job-state-reasons",
        job.state.reasons(),
    ));
    if let Some(message) = &job.state_message {
        write(string_attribute(
            tag::TEXT_WITHOUT_LANGUAGE,
            "job-state-message",
            message,
        ));
    }
    write(string_attribute(
        tag::NAME_WITHOUT_LANGUAGE,
        "job-name",
        &job.name,
    ));
    write(string_attribute(
        tag::NAME_WITHOUT_LANGUAGE,
        "job-originating-user-name",
        &job.user,
    ));
    write(string_attribute(
        tag::MIME_MEDIA_TYPE,
        "document-format",
        &job.document_format,
    ));
    write(string_attribute(tag::URI, "job-printer-uri", &job.printer_uri));
    write(integer_attribute(
        tag::INTEGER,
        "time-at-creation",
        job.created
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i32)
            .unwrap_or(0),
    ));
    write(integer_attribute(
        tag::INTEGER,
        "job-k-octets",
        (job.octets / 1024) as i32,
    ));
    write(integer_attribute(
        tag::INTEGER,
        "job-impressions-completed",
        job.height as i32,
    ));
}

fn job_response(
    message: &Message,
    code: u16,
    job: Option<&JobInfo>,
    status_message: Option<&str>,
) -> Vec<u8> {
    let mut builder = MessageBuilder::new(message.version(), code, message.request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    if let Some(text) = status_message {
        builder.string(tag::TEXT_WITHOUT_LANGUAGE, "status-message", text);
    }
    if let Some(job) = job {
        job_group(&mut builder, job, &[], true);
    }
    builder.finish()
}

fn print_job(shared: &Shared, message: &Message) -> Vec<u8> {
    let format = requested_format(message);
    if !pipeline::is_supported(&format) {
        return error_response(
            message.version(),
            message.request_id,
            status::DOCUMENT_FORMAT_NOT_SUPPORTED,
            &format!("{format} is not supported"),
        );
    }
    if message.data.is_empty() {
        return error_response(
            message.version(),
            message.request_id,
            status::BAD_REQUEST,
            "Print-Job carries no document data",
        );
    }
    let job = make_job(shared, message, &format);
    shared
        .jobs
        .lock()
        .expect("job table poisoned")
        .push(job.clone());
    let result = process_job(shared, job.id, &message.data, &format);
    let snapshot = job_snapshot(shared, job.id);
    match result {
        Ok(()) => job_response(message, status::OK, snapshot.as_ref(), None),
        Err(failure) => job_response(
            message,
            failure.code,
            snapshot.as_ref(),
            Some(&failure.message),
        ),
    }
}

fn create_job(shared: &Shared, message: &Message) -> Vec<u8> {
    let format = requested_format(message);
    if !pipeline::is_supported(&format) {
        return error_response(
            message.version(),
            message.request_id,
            status::DOCUMENT_FORMAT_NOT_SUPPORTED,
            &format!("{format} is not supported"),
        );
    }
    let job = make_job(shared, message, &format);
    shared
        .jobs
        .lock()
        .expect("job table poisoned")
        .push(job.clone());
    job_response(message, status::OK, Some(&job), None)
}

fn job_id(message: &Message) -> Option<i32> {
    message
        .operation_attribute("job-id")
        .and_then(Attribute::as_i32)
}

fn send_document(shared: &Shared, message: &Message) -> Vec<u8> {
    let Some(id) = job_id(message) else {
        return error_response(
            message.version(),
            message.request_id,
            status::BAD_REQUEST,
            "job-id is required",
        );
    };
    let Some(job) = job_snapshot(shared, id) else {
        return error_response(
            message.version(),
            message.request_id,
            status::NOT_FOUND,
            &format!("job {id} does not exist"),
        );
    };
    if job.is_terminal() {
        return error_response(
            message.version(),
            message.request_id,
            status::NOT_POSSIBLE,
            &format!("job {id} is already {:?}", job.state),
        );
    }
    let last = message
        .operation_attribute("last-document")
        .and_then(Attribute::as_bool)
        .unwrap_or(true);
    let format = message
        .operation_attribute("document-format")
        .and_then(Attribute::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| job.document_format.clone());
    if !pipeline::is_supported(&format) {
        return error_response(
            message.version(),
            message.request_id,
            status::DOCUMENT_FORMAT_NOT_SUPPORTED,
            &format!("{format} is not supported"),
        );
    }

    {
        let mut documents = shared.pending_docs.lock().expect("pending documents poisoned");
        let document = documents.entry(id).or_default();
        document.extend_from_slice(&message.data);
        if document.len() > shared.config.max_body {
            documents.remove(&id);
            return error_response(
                message.version(),
                message.request_id,
                status::REQUEST_ENTITY_TOO_LARGE,
                "the document is too large",
            );
        }
    }

    if !last {
        return job_response(message, status::OK, Some(&job), None);
    }
    let data = shared
        .pending_docs
        .lock()
        .expect("pending documents poisoned")
        .remove(&id)
        .unwrap_or_default();
    if data.is_empty() {
        update_job(shared, id, |job| {
            job.state = JobState::Aborted;
            job.state_message = Some("Send-Document carried no data".into());
        });
        return error_response(
            message.version(),
            message.request_id,
            status::DOCUMENT_FORMAT_ERROR,
            "Send-Document carried no document data",
        );
    }
    let result = process_job(shared, id, &data, &format);
    let snapshot = job_snapshot(shared, id);
    match result {
        Ok(()) => job_response(message, status::OK, snapshot.as_ref(), None),
        Err(failure) => job_response(
            message,
            failure.code,
            snapshot.as_ref(),
            Some(&failure.message),
        ),
    }
}

fn cancel_job(shared: &Shared, message: &Message) -> Vec<u8> {
    let Some(id) = job_id(message) else {
        return error_response(
            message.version(),
            message.request_id,
            status::BAD_REQUEST,
            "job-id is required",
        );
    };
    let Some(job) = job_snapshot(shared, id) else {
        return error_response(
            message.version(),
            message.request_id,
            status::NOT_FOUND,
            &format!("job {id} does not exist"),
        );
    };
    if job.is_terminal() {
        return error_response(
            message.version(),
            message.request_id,
            status::NOT_POSSIBLE,
            &format!("job {id} has already finished"),
        );
    }
    update_job(shared, id, |job| {
        job.state = JobState::Canceled;
        job.state_message = Some("canceled by the client".into());
    });
    shared
        .pending_docs
        .lock()
        .expect("pending documents poisoned")
        .remove(&id);
    let snapshot = job_snapshot(shared, id);
    job_response(message, status::OK, snapshot.as_ref(), None)
}

fn get_jobs(shared: &Shared, message: &Message) -> Vec<u8> {
    let which = message
        .operation_attribute("which-jobs")
        .and_then(Attribute::as_str)
        .unwrap_or("not-completed");
    let limit = message
        .operation_attribute("limit")
        .and_then(Attribute::as_i32)
        .unwrap_or(0)
        .max(0) as usize;
    let requested: Vec<String> = message
        .operation_attribute("requested-attributes")
        .map(|attr| attr.strings().map(ToString::to_string).collect())
        .unwrap_or_default();
    let everything = requested.is_empty()
        || requested
            .iter()
            .any(|name| matches!(name.as_str(), "all" | "job-description"));

    let jobs = shared.jobs.lock().expect("job table poisoned").clone();
    let selected: Vec<JobInfo> = jobs
        .into_iter()
        .filter(|job| match which {
            "completed" => job.is_terminal(),
            "not-completed" => !job.is_terminal(),
            _ => true,
        })
        .take(if limit == 0 { usize::MAX } else { limit })
        .collect();

    let mut builder = MessageBuilder::new(message.version(), status::OK, message.request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    for job in &selected {
        job_group(&mut builder, job, &requested, everything);
    }
    builder.finish()
}

fn get_job_attributes(shared: &Shared, message: &Message) -> Vec<u8> {
    let Some(id) = job_id(message) else {
        return error_response(
            message.version(),
            message.request_id,
            status::BAD_REQUEST,
            "job-id is required",
        );
    };
    let Some(job) = job_snapshot(shared, id) else {
        return error_response(
            message.version(),
            message.request_id,
            status::NOT_FOUND,
            &format!("job {id} does not exist"),
        );
    };
    let requested: Vec<String> = message
        .operation_attribute("requested-attributes")
        .map(|attr| attr.strings().map(ToString::to_string).collect())
        .unwrap_or_default();
    let everything = requested.is_empty()
        || requested
            .iter()
            .any(|name| matches!(name.as_str(), "all" | "job-description"));
    let mut builder = MessageBuilder::new(message.version(), status::OK, message.request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    job_group(&mut builder, &job, &requested, everything);
    builder.finish()
}
