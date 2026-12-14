//! Frame codec for the NIIMBOT printer protocol.
//!
//! Mirrors `analysis/niimbot_frame.py` byte for byte, including the parser's
//! preference for the 8-bit length interpretation when both interpretations
//! would validate.

use std::fmt;

/// Frame header.
pub const HEAD: [u8; 2] = [0x55, 0x55];
/// Frame tail.
pub const TAIL: [u8; 2] = [0xAA, 0xAA];

/// One decoded protocol frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Command / opcode byte.
    pub cmd: u8,
    /// Payload bytes.
    pub data: Vec<u8>,
    /// XOR checksum carried by the frame (informational for built frames).
    pub bcc: u8,
    /// Whether the payload length was encoded as a 16-bit big-endian field.
    pub len16: bool,
    /// Bytes that preceded the `55 55` header in the source buffer, e.g. the
    /// `03` marker of a Connect request.
    pub prefix: Vec<u8>,
}

impl Frame {
    /// Build a frame with an empty prefix and 8-bit length encoding.
    pub fn new(cmd: u8, data: impl Into<Vec<u8>>) -> Self {
        Self {
            cmd,
            data: data.into(),
            bcc: 0,
            len16: false,
            prefix: Vec::new(),
        }
    }

    /// Select the 16-bit length encoding.
    pub fn with_len16(mut self, len16: bool) -> Self {
        self.len16 = len16;
        self
    }

    /// Prepend raw bytes before the header (used by Connect: `03 55 55 ...`).
    pub fn with_prefix(mut self, prefix: impl Into<Vec<u8>>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Encode the frame. The `bcc` field is recomputed from the body.
    ///
    /// # Panics
    ///
    /// Panics if the payload does not fit the selected length encoding
    /// (255 bytes for the 8-bit form, 65535 for the 16-bit form).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(self.data.len() + 3);
        body.push(self.cmd);
        if self.len16 {
            assert!(
                self.data.len() <= u16::MAX as usize,
                "16-bit length frame cannot carry {} bytes",
                self.data.len()
            );
            body.extend_from_slice(&(self.data.len() as u16).to_be_bytes());
        } else {
            assert!(
                self.data.len() <= u8::MAX as usize,
                "8-bit length frame cannot carry {} bytes; use with_len16(true)",
                self.data.len()
            );
            body.push(self.data.len() as u8);
        }
        body.extend_from_slice(&self.data);

        let mut out = Vec::with_capacity(self.prefix.len() + body.len() + 4);
        out.extend_from_slice(&self.prefix);
        out.extend_from_slice(&HEAD);
        out.extend_from_slice(&body);
        out.push(bcc(&body));
        out.extend_from_slice(&TAIL);
        out
    }
}

/// XOR checksum over `body` (cmd, length bytes and payload).
pub fn bcc(body: &[u8]) -> u8 {
    body.iter().fold(0, |acc, b| acc ^ b)
}

/// Position of the first `55 55` header in `buf`.
pub fn find_head(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| w == HEAD.as_slice())
}

/// Errors produced while decoding frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// No `55 55` header was found in the buffer.
    NoHeader,
    /// The buffer ends before the frame does.
    ShortFrame,
    /// Tail marker or XOR checksum does not match.
    ChecksumMismatch,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::NoHeader => f.write_str("no 0x55 0x55 header"),
            ParseError::ShortFrame => f.write_str("short frame"),
            ParseError::ChecksumMismatch => f.write_str("checksum/tail mismatch"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse the first frame in `buf`, returning it and the remaining bytes.
///
/// The 8-bit length interpretation is tried first (matching the Python
/// reference); the 16-bit interpretation is used when the 8-bit one does not
/// validate.
pub fn parse_one(buf: &[u8]) -> Result<(Frame, &[u8]), ParseError> {
    let i = find_head(buf).ok_or(ParseError::NoHeader)?;
    let prefix = &buf[..i];
    let buf = &buf[i..];
    if buf.len() < 5 {
        return Err(ParseError::ShortFrame);
    }
    let cmd = buf[2];
    let n8 = buf[3] as usize;
    if buf.len() >= n8 + 7
        && buf[n8 + 5..n8 + 7] == TAIL
        && buf[n8 + 4] == bcc(&buf[2..n8 + 4])
    {
        let frame = Frame {
            cmd,
            data: buf[4..4 + n8].to_vec(),
            bcc: buf[n8 + 4],
            len16: false,
            prefix: prefix.to_vec(),
        };
        return Ok((frame, &buf[n8 + 7..]));
    }
    let n16 = ((buf[3] as usize) << 8) | buf[4] as usize;
    if buf.len() >= n16 + 8
        && buf[n16 + 6..n16 + 8] == TAIL
        && buf[n16 + 5] == bcc(&buf[2..n16 + 5])
    {
        let frame = Frame {
            cmd,
            data: buf[5..5 + n16].to_vec(),
            bcc: buf[n16 + 5],
            len16: true,
            prefix: prefix.to_vec(),
        };
        return Ok((frame, &buf[n16 + 8..]));
    }
    Err(ParseError::ChecksumMismatch)
}

/// CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
///
/// Identical to Python's `binascii.crc32(...) & 0xFFFFFFFF`.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// One decoded CRC32 firmware frame:
/// `55 55 | cmd | index:u16 | len | data | crc32:u32 | AA AA`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareFrame {
    pub cmd: u8,
    pub index: u16,
    pub data: Vec<u8>,
    pub crc32: u32,
}

/// Parse the first CRC32 firmware frame in `buf`.
pub fn parse_firmware(buf: &[u8]) -> Result<(FirmwareFrame, &[u8]), ParseError> {
    let i = find_head(buf).ok_or(ParseError::NoHeader)?;
    let buf = &buf[i..];
    if buf.len() < 6 {
        return Err(ParseError::ShortFrame);
    }
    let cmd = buf[2];
    let index = u16::from_be_bytes([buf[3], buf[4]]);
    let n = buf[5] as usize;
    if buf.len() < n + 12 {
        return Err(ParseError::ShortFrame);
    }
    let data = &buf[6..6 + n];
    let crc = u32::from_be_bytes([buf[6 + n], buf[7 + n], buf[8 + n], buf[9 + n]]);
    let tail = &buf[10 + n..12 + n];
    let body = &buf[2..6 + n];
    if tail != TAIL.as_slice() {
        return Err(ParseError::ChecksumMismatch);
    }
    if crc32(body) != crc {
        return Err(ParseError::ChecksumMismatch);
    }
    Ok((
        FirmwareFrame {
            cmd,
            index,
            data: data.to_vec(),
            crc32: crc,
        },
        &buf[12 + n..],
    ))
}

/// Encode a CRC32 firmware frame.
///
/// # Panics
///
/// Panics if `data` is longer than 255 bytes (the chunk length is one byte).
pub fn build_firmware(cmd: u8, index: u16, data: &[u8]) -> Vec<u8> {
    assert!(
        data.len() <= u8::MAX as usize,
        "firmware chunk length is a single byte"
    );
    let mut body = Vec::with_capacity(data.len() + 4);
    body.push(cmd);
    body.extend_from_slice(&index.to_be_bytes());
    body.push(data.len() as u8);
    body.extend_from_slice(data);

    let crc = crc32(&body);
    let mut out = Vec::with_capacity(body.len() + 6);
    out.extend_from_slice(&HEAD);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&TAIL);
    out
}
