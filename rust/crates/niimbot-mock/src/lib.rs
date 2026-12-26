//! Virtual NIIMBOT printer.
//!
//! Port of `lab/mock_printer.py`: consumes protocol frames and answers like
//! hardware, so a full print sequence can be validated without a device. The
//! state machine implements only the commands the lab uses; unknown commands
//! are logged and ignored.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use niimbot_protocol::{crc32, opcodes, Frame, Reassembler};

/// A virtual printer.
#[derive(Debug)]
pub struct MockPrinter {
    /// Printhead width in dots (default page width).
    pub width: u16,
    /// Raw protocol version (e.g. 302), reported by the status response.
    pub protocol_version_raw: u16,
    /// Maximum BLE send size reported by the status response.
    pub max_send_size: u16,
    /// Hardware model id reported for PrinterInfo key 0x08 (`None` answers
    /// `[0x08, 0x00]` like the original minimal mock).
    pub model_id: Option<u16>,
    /// Software version reported for PrinterInfo key 0x09 as `(major, minor)`.
    pub software_version: Option<(u8, u8)>,
    /// Serial number reported for PrinterInfo key 0x0b (ASCII, e.g. the D11
    /// Pro `IB27010469`); `None` answers `[0x0b, 0x00]`.
    pub serial: Option<String>,
    /// Hardware version reported for PrinterInfo key 0x0c as `(major, minor)`
    /// (D11 Pro: `(4, 1)` -> `04 01`); `None` answers `[0x0c, 0x00]`.
    pub hardware_version: Option<(u8, u8)>,
    /// Version received in StartFirmwareUpgrade (`major`, `minor`).
    pub firmware_version: Option<(u8, u8)>,
    /// Whole-image CRC32 supplied by FirmwareCrc (`0x91`).
    pub firmware_crc: Option<u32>,
    /// Chunks received by index (`0x9b`).
    pub firmware_chunks: BTreeMap<u16, Vec<u8>>,
    /// Reassembled firmware bytes after FirmwareNoMoreChunks (`0x9c`).
    pub firmware_data: Vec<u8>,
    /// Whether the reassembled bytes matched the supplied whole-image CRC.
    pub firmware_crc_ok: bool,
    /// Whether FirmwareCommit (`0x92`) was accepted.
    pub firmware_committed: bool,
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
    /// Number of PageEnd answers that report "still printing" (`0x00`) before
    /// the finishing `0x01` (B21_L2B progress mode).
    pub page_end_busy_responses: u8,
    /// Number of PrintEnd answers that report "still printing" (`0x00`)
    /// before the finishing `0x01` (B21_V1 progress mode).
    pub print_end_busy_responses: u8,
    /// Emit an unsolicited `In_PrinterPageIndex` (`0xE0`, payload = copies)
    /// after every PageEnd (D11_V1 progress mode).
    pub page_index_notifications: bool,
    /// Received bitmap rows, keyed by row index.
    pub rows: BTreeMap<u16, Vec<u8>>,
    /// Received grayscale rows (decoded 4-bit levels), keyed by row index.
    pub gray_rows: BTreeMap<u16, Vec<u8>>,
    /// Human-readable command log.
    pub log: Vec<String>,
    /// BT sound flag (`0x58` target 1, D11 Pro).
    pub bt_sound: bool,
    /// Power sound flag (`0x58` target 2, D11 Pro).
    pub power_sound: bool,
    /// RfidSuccessTimes counters reported by `0x64`.
    pub rfid_success_times: (u16, u16),
    /// RfidInfo payload reported by `0x1B` (default: a D11 Pro 4.28 sample).
    pub rfid_info: Vec<u8>,
    /// Auto-shutdown time reported/accepted by `0x27` (1..4, default 3).
    pub auto_shutdown_time: u8,
    /// Whether a Pause (`0xA6 [01]`) is in effect.
    pub paused: bool,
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
            model_id: None,
            software_version: None,
            serial: None,
            hardware_version: None,
            firmware_version: None,
            firmware_crc: None,
            firmware_chunks: BTreeMap::new(),
            firmware_data: Vec::new(),
            firmware_crc_ok: false,
            firmware_committed: false,
            connected: false,
            page_rows: 0,
            page_cols: width,
            page_copies: 1,
            printing: false,
            print_started: false,
            page_ended: false,
            status_polls: 0,
            page_end_busy_responses: 0,
            print_end_busy_responses: 0,
            page_index_notifications: false,
            rows: BTreeMap::new(),
            gray_rows: BTreeMap::new(),
            log: Vec::new(),
            bt_sound: true,
            power_sound: true,
            rfid_success_times: (0, 0),
            rfid_info: vec![
                0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80, // uuid
                0x08, b'0', b'8', b'1', b'5', b'2', b'2', b'3', b'3', // barcode
                0x10, b'P', b'C', b'0', b'I', b'B', b'1', b'7', b'3', b'1', b'2', b'0', b'0', b'1',
                b'5', b'5', b'8', // serial
                0x00, 0xba, // limit 186
                0x00, 0x36, // used 54
                0x01, // label type
            ],
            auto_shutdown_time: 3,
            paused: false,
            buf: Reassembler::new(),
        }
    }

    /// Give the virtual printer a D11 Pro-like identity (model 531, firmware
    /// `major.minor`) for CLI firmware guard tests.
    pub fn with_identity(mut self, model_id: u16, major: u8, minor: u8) -> Self {
        self.model_id = Some(model_id);
        self.software_version = Some((major, minor));
        self
    }

    /// Give the virtual printer the identity the USB-CDC console unlock path
    /// needs: model id (`PrinterInfo 0x08`), serial (`0x0b`) and hardware
    /// version (`0x0c`).
    pub fn with_console_identity(
        mut self,
        model_id: u16,
        serial: &str,
        hardware_version: (u8, u8),
    ) -> Self {
        self.model_id = Some(model_id);
        self.serial = Some(serial.to_string());
        self.hardware_version = Some(hardware_version);
        self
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
                let payload = match (t, self.model_id, self.software_version) {
                    (0x08, Some(model_id), _) => model_id.to_be_bytes().to_vec(),
                    (0x09, _, Some((major, minor))) => vec![major, minor],
                    (0x07, _, _) => vec![self.auto_shutdown_time],
                    _ => match (t, &self.serial, self.hardware_version) {
                        (0x0b, Some(serial), _) => serial.as_bytes().to_vec(),
                        (0x0c, _, Some((major, minor))) => vec![major, minor],
                        _ => vec![t, 0x00],
                    },
                };
                vec![Frame::new(0x40u8.saturating_add(t), payload)]
            }
            opcodes::GET_PRINTER_CAPABILITIES => {
                // TLV: field 0x0a is the printhead width (u16, dots).
                let mut tlv = vec![0x0A, 0x02];
                tlv.extend_from_slice(&self.width.to_be_bytes());
                vec![Frame::new(opcodes::PRINTER_CAPABILITIES_RESP, tlv)]
            }
            // D11 Pro 4.28 SoundSettings: `[mode, target, value]`, reply `0x68`
            // `[mode, target, value]`; anything else answers `0x00 01`.
            opcodes::SOUND_SETTINGS => {
                let mode = data.first().copied().unwrap_or(0);
                let target = data.get(1).copied().unwrap_or(0);
                let fail = || vec![Frame::new(0x00, [0x01])];
                let value = match mode {
                    1 => {
                        let v = data.get(2).copied().unwrap_or(0);
                        if v > 1 {
                            return fail();
                        }
                        match target {
                            1 => self.bt_sound = v != 0,
                            2 => self.power_sound = v != 0,
                            _ => return fail(),
                        }
                        // A successful set echoes `1` (the firmware never echoes the
                        // written value; the get reply carries the stored flag).
                        1
                    }
                    2 => match target {
                        1 => u8::from(self.bt_sound),
                        2 => u8::from(self.power_sound),
                        _ => return fail(),
                    },
                    _ => return fail(),
                };
                vec![Frame::new(opcodes::SOUND_SETTINGS_RESP, [mode, target, value])]
            }
            opcodes::RFID_INFO => vec![Frame::new(opcodes::RFID_INFO_RESP, self.rfid_info.clone())],
            opcodes::RFID_SUCCESS_TIMES => {
                let (a, b) = self.rfid_success_times;
                let mut d = Vec::with_capacity(4);
                d.extend_from_slice(&a.to_be_bytes());
                d.extend_from_slice(&b.to_be_bytes());
                vec![Frame::new(opcodes::RFID_SUCCESS_TIMES_RESP, d)]
            }
            // D11 Pro 4.28: 0x27 accepts 1..4 and replies 0x37 [01] / [00].
            opcodes::SET_AUTO_SHUTDOWN_TIME => {
                let v = data.first().copied().unwrap_or(0);
                let ok = (1..=4).contains(&v);
                if ok {
                    self.auto_shutdown_time = v;
                }
                vec![Frame::new(opcodes::SET_AUTO_SHUTDOWN_TIME_RESP, [u8::from(ok)])]
            }
            // 0x28 resets the settings and answers 0x38 [01] (no reboot).
            opcodes::PRINTER_RESET => {
                self.auto_shutdown_time = 3;
                self.bt_sound = true;
                self.power_sound = true;
                vec![Frame::new(opcodes::PRINTER_RESET_RESP, [0x01])]
            }
            // 0xA6: data 01 pause, 02 resume; 0xB6 [01].
            opcodes::PAUSE => {
                match data.first().copied().unwrap_or(0) {
                    1 => self.paused = true,
                    2 => self.paused = false,
                    _ => {}
                }
                vec![Frame::new(opcodes::PAUSE_RESP, [0x01])]
            }
            // 0xDA: busy (job in progress) -> 0xD0 [00]; idle -> reset, 0xD0 [01].
            opcodes::PRINT_CANCEL => {
                if self.printing {
                    vec![Frame::new(opcodes::PRINT_CANCEL_RESP, [0x00])]
                } else {
                    self.paused = false;
                    vec![Frame::new(opcodes::PRINT_CANCEL_RESP, [0x01])]
                }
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
            opcodes::PRINT_CLEAR => vec![Frame::new(opcodes::PRINT_CLEAR_RESP, [0x01])],
            opcodes::PRINT_QUANTITY => vec![Frame::new(opcodes::PRINT_QUANTITY_RESP, [0x01])],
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
                let payload = if self.page_end_busy_responses > 0 {
                    self.page_end_busy_responses -= 1;
                    0x00
                } else {
                    0x01
                };
                let mut responses = vec![Frame::new(opcodes::PAGE_END_RESP, [payload])];
                if self.page_index_notifications {
                    responses.push(Frame::new(
                        opcodes::PAGE_INDEX,
                        self.page_copies.to_be_bytes().to_vec(),
                    ));
                }
                responses
            }
            opcodes::PRINT_END => {
                self.printing = false;
                let payload = if self.print_end_busy_responses > 0 {
                    self.print_end_busy_responses -= 1;
                    0x00
                } else {
                    0x01
                };
                vec![Frame::new(opcodes::PRINT_END_RESP, [payload])]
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
            opcodes::FIRMWARE_START => {
                self.firmware_version = match data.as_slice() {
                    [major, minor, ..] => Some((*major, *minor)),
                    _ => None,
                };
                self.firmware_crc = None;
                self.firmware_chunks.clear();
                self.firmware_data.clear();
                self.firmware_crc_ok = false;
                self.firmware_committed = false;
                vec![
                    Frame::new(opcodes::FIRMWARE_START_RESP, [0x01]),
                    Frame::firmware(opcodes::FIRMWARE_CRC_REQUEST, 0, Vec::new()),
                ]
            }
            opcodes::FIRMWARE_CRC => {
                if data.len() == 4 {
                    self.firmware_crc = Some(u32::from_be_bytes([data[0], data[1], data[2], data[3]]));
                    self.firmware_chunks.clear();
                    vec![Frame::firmware(
                        opcodes::FIRMWARE_CHUNK_REQUEST,
                        0,
                        Vec::new(),
                    )]
                } else {
                    Vec::new()
                }
            }
            opcodes::FIRMWARE_CHUNK => {
                self.firmware_chunks.insert(frame.index, data);
                vec![Frame::firmware(
                    opcodes::FIRMWARE_CHUNK_REQUEST,
                    frame.index.saturating_add(1),
                    Vec::new(),
                )]
            }
            opcodes::FIRMWARE_END => {
                // Reassemble contiguous chunks from index 0 and verify the
                // whole-image CRC the client announced before streaming.
                let mut assembled = Vec::new();
                let count = self.firmware_chunks.len() as u16;
                let mut contiguous = count > 0;
                for index in 0..count {
                    match self.firmware_chunks.get(&index) {
                        Some(chunk) => assembled.extend_from_slice(chunk),
                        None => {
                            contiguous = false;
                            break;
                        }
                    }
                }
                self.firmware_data = assembled;
                self.firmware_crc_ok = contiguous
                    && self
                        .firmware_crc
                        .is_some_and(|expected| crc32(&self.firmware_data) == expected);
                vec![Frame::firmware(
                    opcodes::FIRMWARE_CHECK_RESULT,
                    0,
                    vec![u8::from(self.firmware_crc_ok)],
                )]
            }
            opcodes::FIRMWARE_COMMIT => {
                self.firmware_committed =
                    self.firmware_crc_ok && data.first().copied() == Some(0x01);
                if self.firmware_committed {
                    if let Some(version) = self.firmware_version {
                        self.software_version = Some(version);
                    }
                }
                vec![Frame::firmware(
                    opcodes::FIRMWARE_RESULT,
                    0,
                    vec![u8::from(self.firmware_committed)],
                )]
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
