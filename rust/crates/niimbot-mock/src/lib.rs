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
    /// Whether a print job is in progress.
    pub printing: bool,
    /// Whether PrintStart has been seen.
    pub print_started: bool,
    /// Received bitmap rows, keyed by row index.
    pub rows: BTreeMap<u16, Vec<u8>>,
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
            printing: false,
            print_started: false,
            rows: BTreeMap::new(),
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
            opcodes::PRINT_START => {
                self.print_started = true;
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
            opcodes::PAGE_END => vec![Frame::new(opcodes::PAGE_END_RESP, [0x01])],
            opcodes::PRINT_END => {
                self.printing = false;
                vec![Frame::new(opcodes::PRINT_END_RESP, [0x01])]
            }
            opcodes::PRINT_STATUS => vec![Frame::new(opcodes::PRINT_STATUS_RESP, [0, 0, 100, 100])],
            opcodes::HEARTBEAT => {
                vec![Frame::new(opcodes::HEARTBEAT_RESP[0], vec![0u8; 10])]
            }
            _ => Vec::new(),
        }
    }
}
