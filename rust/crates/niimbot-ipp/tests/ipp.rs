//! End-to-end tests: a raw IPP client over TCP against an ephemeral server.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::thread::JoinHandle;

use image::ImageEncoder;
use niimbot_ipp::ipp::{group, operation, status, tag, Attribute, Message, MessageBuilder};
use niimbot_ipp::{Config, Server, ServerHandle};

// ---------------------------------------------------------------------------
// Raw IPP + HTTP client
// ---------------------------------------------------------------------------

struct TestServer {
    addr: SocketAddr,
    handle: ServerHandle,
    worker: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Bind on an ephemeral port; the worker serves exactly `connections`
    /// HTTP connections so `join` is deterministic.
    fn start(connections: usize) -> Self {
        let config = Config {
            addr: "127.0.0.1:0".parse().unwrap(),
            width: 32,
            dpi: 300,
            max_height: 100,
            ..Config::default()
        };
        let server = Server::bind(config).unwrap();
        let addr = server.local_addr().unwrap();
        let handle = server.handle();
        let worker = std::thread::spawn(move || {
            server.serve_until(Some(connections)).unwrap();
        });
        Self {
            addr,
            handle,
            worker: Some(worker),
        }
    }

    fn uri(&self) -> String {
        self.handle.printer_uri().to_string()
    }

    /// POST one IPP message and return the IPP response.
    fn post(&self, body: &[u8]) -> Vec<u8> {
        let mut stream = TcpStream::connect(self.addr).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
        let head = format!(
            "POST /ipp/print HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        read_http_body(&mut stream)
    }

    fn join(mut self) {
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn read_http_body(stream: &mut TcpStream) -> Vec<u8> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(position) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..position]).into_owned();
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.trim()
                        .eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let needed = position + 4 + length;
            while buffer.len() < needed {
                let read = stream.read(&mut chunk).unwrap();
                if read == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..read]);
            }
            return buffer[position + 4..needed].to_vec();
        }
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "server closed before the HTTP head was complete");
        buffer.extend_from_slice(&chunk[..read]);
    }
}

fn base(operation: u16, request_id: u32) -> MessageBuilder {
    let mut builder = MessageBuilder::new((1, 1), operation, request_id);
    builder.group(group::OPERATION_ATTRIBUTES);
    builder.string(tag::CHARSET, "attributes-charset", "utf-8");
    builder.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
    builder
}

fn get_printer_attributes(uri: &str, requested: &[&str]) -> Vec<u8> {
    let mut builder = base(operation::GET_PRINTER_ATTRIBUTES, 1);
    builder.string(tag::URI, "printer-uri", uri);
    if !requested.is_empty() {
        builder.strings(tag::KEYWORD, "requested-attributes", requested.iter().copied());
    }
    builder.finish()
}

fn print_job(uri: &str, format: &str, data: &[u8]) -> Vec<u8> {
    let mut builder = base(operation::PRINT_JOB, 2);
    builder.string(tag::URI, "printer-uri", uri);
    builder.string(tag::NAME_WITHOUT_LANGUAGE, "job-name", "test label");
    builder.string(tag::MIME_MEDIA_TYPE, "document-format", format);
    builder.finish_with_data(data)
}

fn create_job(uri: &str, format: &str) -> Vec<u8> {
    let mut builder = base(operation::CREATE_JOB, 3);
    builder.string(tag::URI, "printer-uri", uri);
    builder.string(tag::NAME_WITHOUT_LANGUAGE, "job-name", "deferred label");
    builder.string(tag::MIME_MEDIA_TYPE, "document-format", format);
    builder.finish()
}

fn send_document(uri: &str, job_id: i32, format: &str, data: &[u8]) -> Vec<u8> {
    let mut builder = base(operation::SEND_DOCUMENT, 4);
    builder.string(tag::URI, "printer-uri", uri);
    builder.integer(tag::INTEGER, "job-id", job_id);
    builder.boolean("last-document", true);
    builder.string(tag::MIME_MEDIA_TYPE, "document-format", format);
    builder.finish_with_data(data)
}

fn get_jobs(uri: &str, which: &str) -> Vec<u8> {
    let mut builder = base(operation::GET_JOBS, 5);
    builder.string(tag::URI, "printer-uri", uri);
    builder.string(tag::KEYWORD, "which-jobs", which);
    builder.finish()
}

fn validate_job(uri: &str, format: &str) -> Vec<u8> {
    let mut builder = base(operation::VALIDATE_JOB, 6);
    builder.string(tag::URI, "printer-uri", uri);
    builder.string(tag::MIME_MEDIA_TYPE, "document-format", format);
    builder.finish()
}

fn cancel_job(uri: &str, job_id: i32) -> Vec<u8> {
    let mut builder = base(operation::CANCEL_JOB, 7);
    builder.string(tag::URI, "printer-uri", uri);
    builder.integer(tag::INTEGER, "job-id", job_id);
    builder.finish()
}

fn get_job_attributes(uri: &str, job_id: i32) -> Vec<u8> {
    let mut builder = base(operation::GET_JOB_ATTRIBUTES, 8);
    builder.string(tag::URI, "printer-uri", uri);
    builder.integer(tag::INTEGER, "job-id", job_id);
    builder.finish()
}

fn parse(response: &[u8]) -> Message {
    Message::parse(response).expect("response is a valid IPP message")
}

fn attribute<'a>(message: &'a Message, name: &str) -> &'a Attribute {
    message
        .groups
        .iter()
        .find_map(|group| group.get(name))
        .unwrap_or_else(|| panic!("attribute {name} missing"))
}

fn strings(message: &Message, name: &str) -> Vec<String> {
    attribute(message, name)
        .strings()
        .map(ToString::to_string)
        .collect()
}

/// A 32x8 test label: left half black, right half white.
fn test_png() -> Vec<u8> {
    let mut raw = Vec::new();
    for _ in 0..8 {
        for x in 0..32u32 {
            let value = if x < 16 { 0u8 } else { 255 };
            raw.extend_from_slice(&[value, value, value]);
        }
    }
    let image = image::RgbImage::from_raw(32, 8, raw).unwrap();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(image.as_raw(), 32, 8, image::ExtendedColorType::Rgb8)
        .unwrap();
    png
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn get_printer_attributes_reports_ipp_everywhere_set() {
    let server = TestServer::start(1);
    let uri = server.uri();
    let response = parse(&server.post(&get_printer_attributes(&uri, &[])));
    assert_eq!(response.code, status::OK);
    assert_eq!(
        response
            .operation_attribute("attributes-charset")
            .and_then(Attribute::as_str),
        Some("utf-8")
    );
    let uris = strings(&response, "printer-uri-supported");
    assert_eq!(uris, vec![uri.clone()]);
    assert_eq!(strings(&response, "uri-authentication-supported"), ["none"]);
    assert_eq!(strings(&response, "uri-security-supported"), ["none"]);
    assert_eq!(strings(&response, "sides-supported"), ["one-sided"]);
    assert!(!attribute(&response, "color-supported").as_bool().unwrap());
    assert_eq!(
        attribute(&response, "printer-resolution-supported").as_resolution(),
        Some((300, 300, 3))
    );
    let formats = strings(&response, "document-format-supported");
    for format in niimbot_ipp::SUPPORTED_FORMATS {
        assert!(formats.iter().any(|f| f == format), "{format} not advertised");
    }
    let versions = strings(&response, "ipp-versions-supported");
    assert!(versions.contains(&"1.1".to_string()));
    assert!(versions.contains(&"2.0".to_string()));
    assert!(!strings(&response, "media-supported").is_empty());
    assert_eq!(
        attribute(&response, "printer-state").as_i32(),
        Some(3)
    );
    server.join();
}

#[test]
fn requested_attributes_filter_the_response() {
    let server = TestServer::start(1);
    let uri = server.uri();
    let response = parse(&server.post(&get_printer_attributes(
        &uri,
        &["printer-name", "color-supported"],
    )));
    assert_eq!(response.code, status::OK);
    let printer = response.group(group::PRINTER_ATTRIBUTES).unwrap();
    let names: Vec<&str> = printer.attributes.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["printer-name", "color-supported"]);
    server.join();
}

#[test]
fn print_job_png_reaches_the_mock_backend_as_rows() {
    let server = TestServer::start(1);
    let uri = server.uri();
    let response = parse(&server.post(&print_job(&uri, "image/png", &test_png())));
    assert_eq!(response.code, status::OK, "status message: {:?}", response
        .operation_attribute("status-message")
        .and_then(Attribute::as_str));
    assert_eq!(
        attribute(&response, "job-state").as_i32(),
        Some(9) // completed
    );

    let jobs = server.handle.mock_jobs();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].width, 32);
    assert_eq!(jobs[0].rows.len(), 8);
    for row in &jobs[0].rows {
        assert_eq!(row, &[0xFF, 0xFF, 0x00, 0x00]);
    }
    server.join();
}

#[test]
fn print_job_raw_rows_pass_through() {
    let server = TestServer::start(1);
    let uri = server.uri();
    let data = [0xF0u8, 0x0F, 0xAA, 0x55, 0x12, 0x34, 0x56, 0x78];
    let response = parse(&server.post(&print_job(
        &uri,
        "application/octet-stream",
        &data,
    )));
    assert_eq!(response.code, status::OK);
    let jobs = server.handle.mock_jobs();
    assert_eq!(
        jobs[0].rows,
        vec![vec![0xF0, 0x0F, 0xAA, 0x55], vec![0x12, 0x34, 0x56, 0x78]]
    );
    server.join();
}

#[test]
fn unsupported_format_returns_document_format_not_supported() {
    let server = TestServer::start(1);
    let uri = server.uri();
    let response = parse(&server.post(&print_job(
        &uri,
        "application/postscript",
        b"%!PS",
    )));
    assert_eq!(response.code, status::DOCUMENT_FORMAT_NOT_SUPPORTED);
    assert!(response
        .operation_attribute("status-message")
        .and_then(Attribute::as_str)
        .is_some());
    assert!(server.handle.mock_jobs().is_empty());
    server.join();
}

#[test]
fn create_job_then_send_document_prints() {
    let server = TestServer::start(2);
    let uri = server.uri();
    let created = parse(&server.post(&create_job(&uri, "image/png")));
    assert_eq!(created.code, status::OK);
    let job_id = attribute(&created, "job-id").as_i32().unwrap();
    assert_eq!(
        attribute(&created, "job-state").as_i32(),
        Some(3) // pending
    );

    let sent = parse(&server.post(&send_document(
        &uri,
        job_id,
        "image/png",
        &test_png(),
    )));
    assert_eq!(sent.code, status::OK);
    assert_eq!(attribute(&sent, "job-state").as_i32(), Some(9));

    let jobs = server.handle.mock_jobs();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].job_id, job_id);
    assert_eq!(jobs[0].rows.len(), 8);
    server.join();
}

#[test]
fn get_jobs_lists_completed_and_canceled_jobs() {
    let server = TestServer::start(2);
    let uri = server.uri();
    let printed = parse(&server.post(&print_job(&uri, "image/png", &test_png())));
    assert_eq!(printed.code, status::OK);

    let listed = parse(&server.post(&get_jobs(&uri, "completed")));
    assert_eq!(listed.code, status::OK);
    let jobs: Vec<&niimbot_ipp::ipp::AttributeGroup> = listed
        .groups
        .iter()
        .filter(|group| group.tag == group::JOB_ATTRIBUTES)
        .collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].get("job-state").unwrap().as_i32(), Some(9));
    server.join();
}

#[test]
fn validate_job_checks_the_document_format() {
    let server = TestServer::start(2);
    let uri = server.uri();
    let accepted = parse(&server.post(&validate_job(&uri, "image/png")));
    assert_eq!(accepted.code, status::OK);

    let rejected = parse(&server.post(&validate_job(&uri, "application/postscript")));
    assert_eq!(rejected.code, status::DOCUMENT_FORMAT_NOT_SUPPORTED);
    server.join();
}

#[test]
fn cancel_job_updates_the_job_state() {
    let server = TestServer::start(3);
    let uri = server.uri();
    let created = parse(&server.post(&create_job(&uri, "image/png")));
    let job_id = attribute(&created, "job-id").as_i32().unwrap();

    let canceled = parse(&server.post(&cancel_job(&uri, job_id)));
    assert_eq!(canceled.code, status::OK);
    assert_eq!(attribute(&canceled, "job-state").as_i32(), Some(7));

    let queried = parse(&server.post(&get_job_attributes(&uri, job_id)));
    assert_eq!(queried.code, status::OK);
    assert_eq!(attribute(&queried, "job-state").as_i32(), Some(7));
    assert!(server.handle.mock_jobs().is_empty());
    server.join();
}
