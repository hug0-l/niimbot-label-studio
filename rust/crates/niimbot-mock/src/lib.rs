//! Virtual NIIMBOT printer.
//!
//! Port of `lab/mock_printer.py`: consumes protocol frames and answers like
//! hardware, so a full print sequence can be validated without a device. The
//! state machine implements only the commands the lab uses; unknown commands
//! are logged and ignored.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use niimbot_protocol::{opcodes, Frame, Reassembler};

/// A virtual printer.
#[derive(Debug)]
pub struct MockPrinter {
    /// Printhead width in dots (default page width).
    pub width: u16,
    /// Raw protocol version (e.g. 302), reported by the status response.
    pub protocol_version_raw: u16,
    /// Maximum BLE send size reported by the status response.
    pub max_send_size: u16,
    /// Whether a Connect frame has been seen.
    pub connected: bool,
    /// Page height from SetPageSize.
    pub page_rows: u16,
    /// Page width from SetPageSize.
    pub page_cols: u16,
    /// Page copies from SetPageSize (completed pages reported by PRINT_STATUS).
    pub page_copies: u16,
    /// Whether a print job is in progress.
    pub printing: bool,
    /// Whether PrintStart has been seen.
    pub print_started: bool,
    /// Whether PageEnd has been seen for the current job.
    pub page_ended: bool,
    /// PrintStatus polls served since the last PageEnd (hardware first
    /// reports its idle state, then the completed page).
    pub status_polls: u8,
    /// Received bitmap rows, keyed by row index.
    pub rows: BTreeMap<u16, Vec<u8>>,
    /// Received grayscale rows (decoded 4-bit levels), keyed by row index.
    pub gray_rows: BTreeMap<u16, Vec<u8>>,
    /// Human-readable command log.
    pub log: Vec<String>,
    buf: Reassembler,
}

impl Default for MockPrinter {
    fn default() -> Self {
        Self::new()
    }
}

impl MockPrinter {
    /// Printer with the lab defaults: 384 dots, protocol 302, MTU 244.
    pub fn new() -> Self {
        Self::with_config(384, 302, 244)
    }

    /// Printer with explicit configuration.
    pub fn with_config(width: u16, protocol_version_raw: u16, max_send_size: u16) -> Self {
        Self {
            width,
            protocol_version_raw,
            max_send_size,
            connected: false,
            page_rows: 0,
            page_cols: width,
            page_copies: 1,
            printing: false,
            print_started: false,
            page_ended: false,
            status_polls: 0,
            rows: BTreeMap::new(),
            gray_rows: BTreeMap::new(),
            log: Vec::new(),
            buf: Reassembler::new(),
        }
    }

    /// Feed raw bytes; return concatenated raw response frames.
    ///
    /// Mirrors `MockPrinter.feed` in the Python lab. Bytes of one frame may be
    /// split across calls (the reassembler handles that).
    pub fn feed(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for frame in self.feed_frames(data) {
            out.extend_from_slice(&frame.to_bytes());
        }
        out
    }

    /// Feed raw bytes; return decoded response frames.
    pub fn feed_frames(&mut self, data: &[u8]) -> Vec<Frame> {
        let mut out = Vec::new();
        for frame in self.buf.push(data).into_iter().flatten() {
            out.extend(self.handle(frame));
        }
        out
    }

    fn handle(&mut self, frame: Frame) -> Vec<Frame> {
        let cmd = frame.cmd;
        let data = frame.data;
        self.log.push(format!("cmd=0x{cmd:02x} len={}", data.len()));

        match cmd {
            opcodes::CONNECT => {
                self.connected = true;
                // ConnectedV3.
                vec![Frame::new(opcodes::CONNECT_RESP, [0x03])]
            }
            opcodes::STATUS_DATA => {
                let mut d = vec![0u8; 15];
                d[0..2].copy_from_slice(&0x0100u16.to_be_bytes());
                d[2..4].copy_from_slice(&0x01F4u16.to_be_bytes());
                d[4] = 5; // packet interval
                d[6..8].copy_from_slice(&self.max_send_size.to_be_bytes());
                d[11] = (self.protocol_version_raw / 100) as u8;
                d[12] = (self.protocol_version_raw % 100) as u8;
                vec![Frame::new(opcodes::STATUS_DATA_RESP, d)]
            }
            opcodes::PRINTER_INFO => {
                let t = data.first().copied().unwrap_or(0);
                vec![Frame::new(0x40u8.saturating_add(t), [t, 0x00])]
            }
            opcodes::GET_PRINTER_CAPABILITIES => {
                // TLV: field 0x0a is the printhead width (u16, dots).
                let mut tlv = vec![0x0A, 0x02];
                tlv.extend_from_slice(&self.width.to_be_bytes());
                vec![Frame::new(opcodes::PRINTER_CAPABILITIES_RESP, tlv)]
            }
            opcodes::SET_LABEL_TYPE => vec![Frame::new(opcodes::SET_LABEL_TYPE_RESP, [0x01])],
            opcodes::SET_DENSITY => vec![Frame::new(opcodes::SET_DENSITY_RESP, [0x01])],
            opcodes::PRINT_START => {
                self.print_started = true;
                self.printing = true;
                self.page_ended = false;
                self.status_polls = 0;
                self.rows.clear();
                vec![Frame::new(opcodes::PRINT_START_RESP, [0x01])]
            }
            opcodes::PAGE_START => vec![Frame::new(opcodes::PAGE_START_RESP, [0x01])],
            opcodes::SET_PAGE_SIZE => {
                if data.len() >= 2 {
                    self.page_rows = u16::from_be_bytes([data[0], data[1]]);
                }
                if data.len() >= 4 {
                    self.page_cols = u16::from_be_bytes([data[2], data[3]]);
                }
                if data.len() >= 6 {
                    self.page_copies = u16::from_be_bytes([data[4], data[5]]).max(1);
                }
                vec![Frame::new(opcodes::SET_PAGE_SIZE_RESP, [0x01])]
            }
            opcodes::PRINT_ROW => {
                if data.len() >= 2 {
                    let row = u16::from_be_bytes([data[0], data[1]]);
                    let pixels = data.get(6..).unwrap_or(&[]).to_vec();
                    self.rows.insert(row, pixels);
                }
                Vec::new()
            }
            opcodes::PRINT_ROW_EMPTY => {
                if data.len() >= 2 {
                    let row = u16::from_be_bytes([data[0], data[1]]);
                    let repeat = data.get(2).copied().unwrap_or(1);
                    let blank = vec![0u8; (self.page_cols / 8) as usize];
                    for i in 0..repeat {
                        self.rows.insert(row.saturating_add(i as u16), blank.clone());
                    }
                }
                Vec::new()
            }
            opcodes::PRINT_ROW_GRAY => {
                if let Some((row, repeat, levels)) = decode_gray_row(&data, self.page_cols) {
                    for i in 0..u16::from(repeat) {
                        self.gray_rows
                            .insert(row.saturating_add(i), levels.clone());
                    }
                }
                Vec::new()
            }
            opcodes::PAGE_END => {
                self.page_ended = true;
                self.status_polls = 0;
                vec![Frame::new(opcodes::PAGE_END_RESP, [0x01])]
            }
            opcodes::PRINT_END => {
                self.printing = false;
                vec![Frame::new(opcodes::PRINT_END_RESP, [0x01])]
            }
            opcodes::PRINTER_FREE => vec![Frame::new(opcodes::PRINTER_FREE_RESP, [0x01])],
            opcodes::PRINT_STATUS => {
                // Mid-job the D110M_V4 task sends 0xa3 [01] one-way as a
                // progress probe; the printer only answers the poll after
                // PageEnd. Outside a job it answers like hardware does.
                if self.print_started && !self.page_ended {
                    Vec::new()
                } else if self.page_ended {
                    // Hardware still reports its idle state (page 0, 100 %,
                    // 100 %) on the first poll after PageEnd; only a later
                    // poll shows the completed page.
                    self.status_polls = self.status_polls.saturating_add(1);
                    let page = u16::from(self.status_polls.saturating_sub(1)).min(self.page_copies);
                    let mut data = page.to_be_bytes().to_vec();
                    data.extend_from_slice(&[100, 100]);
                    vec![Frame::new(opcodes::PRINT_STATUS_RESP, data)]
                } else {
                    vec![Frame::new(opcodes::PRINT_STATUS_RESP, [0, 0, 100, 100])]
                }
            }
            opcodes::HEARTBEAT => {
                vec![Frame::new(opcodes::HEARTBEAT_RESP[0], vec![0u8; 10])]
            }
            _ => Vec::new(),
        }
    }
}

/// Decode one `0x8d` payload into `(row, repeat, levels)`.
///
/// `0x84` is a blank-row run (all-zero levels for `page_width` dots). `0x86`
/// data rows expand their run descriptors so the result is the full dot row,
/// trimmed to `page_width` when the payload padded an odd width.
fn decode_gray_row(data: &[u8], page_width: u16) -> Option<(u16, u8, Vec<u8>)> {
    let kind = *data.first()?;
    let row = u16::from_be_bytes([*data.get(1)?, *data.get(2)?]);
    let repeat = *data.get(3)?;
    match kind {
        0x84 => Some((row, repeat, vec![0u8; page_width as usize])),
        0x86 => {
            let rc = usize::from(*data.get(4)?);
            let descriptors = data.get(5..5 + rc)?;
            let mut runs = Vec::with_capacity(rc / 2);
            for d in descriptors.as_chunks::<2>().0 {
                let len = usize::from(d[0] & 0xFE);
                let pos = usize::from(d[0] & 0x01) << 8 | usize::from(d[1]);
                runs.push((len, pos));
            }
            let raw = data.get(5 + rc..)?;
            let mut out = Vec::with_capacity(raw.len() * 2);
            let mut runs = runs.into_iter().peekable();
            // Descriptor positions index data bytes: each pair is emitted once
            // and a run only appends repeats of its first dot.
            for (byte_pos, pair) in raw.iter().enumerate() {
                let high = pair >> 4;
                out.push(high);
                out.push(pair & 0x0F);
                if let Some(&(len, pos)) = runs.peek() {
                    if pos == byte_pos {
                        out.extend(std::iter::repeat_n(high, len.saturating_sub(2)));
                        runs.next();
                    }
                }
            }
            if page_width > 0 && out.len() > page_width as usize {
                out.truncate(page_width as usize);
            }
            Some((row, repeat, out))
        }
        _ => None,
    }
}
