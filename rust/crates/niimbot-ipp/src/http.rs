//! Minimal HTTP/1.1 request parsing and response writing for IPP.
//!
//! IPP is carried in a single HTTP POST; this module understands
//! `Content-Length`, chunked bodies and `Expect: 100-continue`, which is all
//! the IPP clients of macOS, Windows and CUPS send.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::TcpStream;

/// Largest accepted request head (request line + headers).
const MAX_HEAD: usize = 64 * 1024;

/// One HTTP request.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub version: String,
    /// Header names are lowercased.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// First header with this (lowercase) name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Why an HTTP request could not be read.
#[derive(Debug)]
pub enum HttpError {
    Io(String),
    BadRequest(String),
    TooLarge,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::Io(message) => write!(f, "I/O error: {message}"),
            HttpError::BadRequest(message) => write!(f, "bad request: {message}"),
            HttpError::TooLarge => write!(f, "request body is too large"),
        }
    }
}

impl std::error::Error for HttpError {}

impl From<io::Error> for HttpError {
    fn from(err: io::Error) -> Self {
        HttpError::Io(err.to_string())
    }
}

/// Read one request from `stream`, answering `100 Continue` when asked.
///
/// Returns `Ok(None)` when the peer closed the connection before sending
/// anything.
pub fn read_request(stream: &mut TcpStream, max_body: usize) -> Result<Option<Request>, HttpError> {
    let mut buffer = Vec::new();
    let head_end = loop {
        if let Some(index) = find_head_end(&buffer) {
            break index;
        }
        if buffer.len() > MAX_HEAD {
            return Err(HttpError::BadRequest("request head is too long".into()));
        }
        let mut chunk = [0u8; 4096];
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err(HttpError::BadRequest("connection closed mid-head".into()));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut rest = buffer[head_end + 4..].to_vec();

    let mut lines = head.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| HttpError::BadRequest("missing request line".into()))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| HttpError::BadRequest("missing method".into()))?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| HttpError::BadRequest("missing request target".into()))?
        .to_string();
    let version = parts.next().unwrap_or("HTTP/1.1").to_string();

    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpError::BadRequest(format!("malformed header: {line}")))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
    }

    let request = Request {
        method,
        target,
        version,
        headers,
        body: Vec::new(),
    };

    if request
        .header("expect")
        .is_some_and(|value| value.eq_ignore_ascii_case("100-continue"))
    {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        stream.flush()?;
    }

    let body = if request
        .header("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked(stream, rest, max_body)?
    } else {
        let length = request
            .header("content-length")
            .map(|value| {
                value
                    .parse::<usize>()
                    .map_err(|_| HttpError::BadRequest(format!("bad content-length: {value}")))
            })
            .transpose()?
            .unwrap_or(0);
        if length > max_body {
            return Err(HttpError::TooLarge);
        }
        read_exactly(stream, &mut rest, length)?;
        rest.truncate(length);
        rest
    };

    Ok(Some(Request { body, ..request }))
}

fn find_head_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Grow `buffer` until it holds at least `needed` bytes.
fn read_exactly(stream: &mut TcpStream, buffer: &mut Vec<u8>, needed: usize) -> io::Result<()> {
    while buffer.len() < needed {
        let mut chunk = [0u8; 8192];
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "connection closed mid-body",
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    Ok(())
}

/// Read one CRLF-terminated line (without the CRLF) from buffered input.
fn read_line(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Result<String, HttpError> {
    loop {
        if let Some(index) = buffer.windows(2).position(|window| window == b"\r\n") {
            let line = String::from_utf8_lossy(&buffer[..index])
                .trim_end()
                .to_string();
            buffer.drain(..index + 2);
            return Ok(line);
        }
        let before = buffer.len();
        read_exactly(stream, buffer, before + 1)?;
        if buffer.len() > MAX_HEAD {
            return Err(HttpError::BadRequest("chunk line is too long".into()));
        }
    }
}

fn read_chunked(
    stream: &mut TcpStream,
    mut buffer: Vec<u8>,
    max_body: usize,
) -> Result<Vec<u8>, HttpError> {
    let mut body = Vec::new();
    loop {
        let line = read_line(stream, &mut buffer)?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| HttpError::BadRequest(format!("bad chunk size: {size_text}")))?;
        if size == 0 {
            // Consume trailers up to the terminating empty line.
            loop {
                if read_line(stream, &mut buffer)?.is_empty() {
                    return Ok(body);
                }
            }
        }
        if body.len() + size > max_body {
            return Err(HttpError::TooLarge);
        }
        read_exactly(stream, &mut buffer, size + 2)?;
        body.extend_from_slice(&buffer[..size]);
        if &buffer[size..size + 2] != b"\r\n" {
            return Err(HttpError::BadRequest("chunk is not CRLF terminated".into()));
        }
        buffer.drain(..size + 2);
    }
}

/// Write a complete HTTP response.
pub fn write_response(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    let reason = match code {
        100 => "Continue",
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "Status",
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
