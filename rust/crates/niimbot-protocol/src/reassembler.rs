//! Streaming frame reassembly.
//!
//! BLE notifications arrive in arbitrary chunks, so frames must be parsed from
//! a growing buffer. Unlike the one-shot [`crate::parse_one`], this module
//! distinguishes "need more bytes" from a real checksum error, which matters
//! for 16-bit length frames split across chunks.
//!
//! Ambiguity note: the wire format does not mark whether a frame uses the
//! 8-bit or 16-bit length field. As in the Python reference, the 8-bit
//! interpretation wins when it validates. If an 8-bit frame is complete but
//! invalid while the 16-bit interpretation is still incomplete, the data is
//! buffered rather than rejected - a corrupted 8-bit frame can therefore be
//! held until enough bytes arrive (or forever, if they never do). Use
//! [`crate::parse_one`] when a strict one-shot verdict is wanted.

use crate::frame::{bcc, crc32, find_head, Frame, ParseError, TAIL};
use crate::opcodes::is_crc32_command;

/// How many bytes before a header are retained when waiting for more data.
/// Covers the 1-byte Connect prefix (`0x03`) with margin, without letting
/// garbage accumulate.
const MAX_PREFIX_BYTES: usize = 8;

/// Result of attempting to parse one frame from a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseStep {
    /// A complete frame and the number of bytes it occupies.
    Frame(Frame, usize),
    /// The buffer does not contain a complete frame yet.
    NeedMore,
    /// The buffer contains a complete frame that fails validation.
    Error(ParseError),
}

/// Try to parse one frame from the front of `buf`.
///
/// Leading bytes before the `55 55` header are preserved in
/// [`Frame::prefix`] when a frame is returned.
pub fn parse_step(buf: &[u8]) -> ParseStep {
    let Some(i) = find_head(buf) else {
        return ParseStep::NeedMore;
    };
    let rest = &buf[i..];
    if rest.len() < 5 {
        return ParseStep::NeedMore;
    }
    let cmd = rest[2];
    if is_crc32_command(cmd) {
        // Firmware frame: 55 55 cmd index:u16 len data crc32:u32 aa aa.
        if rest.len() < 6 {
            return ParseStep::NeedMore;
        }
        let index = u16::from_be_bytes([rest[3], rest[4]]);
        let n = rest[5] as usize;
        if rest.len() < n + 12 {
            return ParseStep::NeedMore;
        }
        if rest[n + 10..n + 12] != TAIL
            || crc32(&rest[2..6 + n])
                != u32::from_be_bytes([rest[6 + n], rest[7 + n], rest[8 + n], rest[9 + n]])
        {
            return ParseStep::Error(ParseError::ChecksumMismatch);
        }
        let frame = Frame {
            cmd,
            data: rest[6..6 + n].to_vec(),
            bcc: 0,
            len16: false,
            prefix: buf[..i].to_vec(),
            index,
            crc32: Some(u32::from_be_bytes([
                rest[6 + n],
                rest[7 + n],
                rest[8 + n],
                rest[9 + n],
            ])),
        };
        return ParseStep::Frame(frame, i + n + 12);
    }
    let n8 = rest[3] as usize;
    if rest.len() >= n8 + 7
        && rest[n8 + 5..n8 + 7] == TAIL
        && rest[n8 + 4] == bcc(&rest[2..n8 + 4])
    {
        let frame = Frame {
            cmd,
            data: rest[4..4 + n8].to_vec(),
            bcc: rest[n8 + 4],
            len16: false,
            prefix: buf[..i].to_vec(),
            index: 0,
            crc32: None,
        };
        return ParseStep::Frame(frame, i + n8 + 7);
    }
    let n16 = ((rest[3] as usize) << 8) | rest[4] as usize;
    if rest.len() >= n16 + 8
        && rest[n16 + 6..n16 + 8] == TAIL
        && rest[n16 + 5] == bcc(&rest[2..n16 + 5])
    {
        let frame = Frame {
            cmd,
            data: rest[5..5 + n16].to_vec(),
            bcc: rest[n16 + 5],
            len16: true,
            prefix: buf[..i].to_vec(),
            index: 0,
            crc32: None,
        };
        return ParseStep::Frame(frame, i + n16 + 8);
    }
    if rest.len() < n8 + 7 || rest.len() < n16 + 8 {
        return ParseStep::NeedMore;
    }
    ParseStep::Error(ParseError::ChecksumMismatch)
}

/// Incremental frame reassembler.
///
/// Feed received bytes with [`Reassembler::push`]; every complete frame found
/// in the buffer is returned. On a checksum error the buffer is cleared, which
/// mirrors the Python transport's recovery behaviour.
#[derive(Debug, Default)]
pub struct Reassembler {
    buf: Vec<u8>,
}

impl Reassembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append `data` and drain every complete frame.
    pub fn push(&mut self, data: &[u8]) -> Vec<Result<Frame, ParseError>> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match parse_step(&self.buf) {
                ParseStep::Frame(frame, consumed) => {
                    self.buf.drain(..consumed);
                    out.push(Ok(frame));
                }
                ParseStep::NeedMore => {
                    match find_head(&self.buf) {
                        // Keep only a bounded prefix before an incomplete frame.
                        Some(i) if i > MAX_PREFIX_BYTES => {
                            self.buf.drain(..i - MAX_PREFIX_BYTES);
                        }
                        Some(_) => {}
                        None => {
                            // No header yet: retain a short tail. It may hold a
                            // prefix (Connect's 0x03) or the first half of a
                            // header split across chunks.
                            let excess = self.buf.len().saturating_sub(MAX_PREFIX_BYTES);
                            self.buf.drain(..excess);
                        }
                    }
                    break;
                }
                ParseStep::Error(err) => {
                    self.buf.clear();
                    out.push(Err(err));
                    break;
                }
            }
        }
        out
    }

    /// Bytes currently buffered (incomplete frame and/or its prefix).
    pub fn buffered(&self) -> &[u8] {
        &self.buf
    }

    /// Discard buffered bytes.
    pub fn clear(&mut self) {
        self.buf.clear();
    }
}
