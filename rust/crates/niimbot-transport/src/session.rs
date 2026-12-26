//! Printer session: request/response correlation, retries and the print job.
//!
//! The printer is half-duplex and answers with a response opcode that is
//! usually `request + 1` (see [`niimbot_protocol::opcodes::response_for`]).
//! Every request registers its expected response opcode(s) in a pending map;
//! reassembled frames are routed there. Frames nobody waits for (page index
//! notifications, error reports, late responses) are kept in an event queue.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::time::Duration;

use niimbot_protocol::{
    opcodes,
    payload::{self, CountMode, PageSizeExtras},
    print_task::{self, PrintTaskProfile, ProgressMode},
    Frame, ParseError, PayloadError, Reassembler,
};
use tokio::sync::mpsc;
use tokio::time::{timeout_at, Instant};

use crate::transport::{Transport, TransportError};

/// Default request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
/// Default number of retries after the first attempt.
pub const DEFAULT_RETRIES: u32 = 2;
/// Default delay between print-status polls.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(200);
/// Default maximum number of PrintEnd polls.
pub const DEFAULT_MAX_POLLS: u32 = 50;
/// Printhead width used when the printer does not report one (D11 Pro).
pub const DEFAULT_PRINTHEAD_WIDTH: u16 = 144;
/// How long PageEnd may take: the printer starts printing before it answers.
pub const PAGE_END_TIMEOUT: Duration = Duration::from_secs(10);
/// Firmware chunk size requested by the printer (`0x9A` index * 200 bytes).
pub const FIRMWARE_CHUNK_SIZE: usize = 200;
/// How long each firmware-driven request may take.
pub const FIRMWARE_TIMEOUT: Duration = Duration::from_secs(5);
/// Bytes per batched row write. 16 rows (~24 bytes each) keep one serial
/// WriteFile under the 100 ms write timeout at 115200 baud, while cutting a
/// 472-row label from 472 writes (slow on Windows Bluetooth SPP) to ~30.
const ROW_BATCH_BYTES: usize = 384;

/// Session tuning knobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionConfig {
    /// How long to wait for a response before retrying.
    pub timeout: Duration,
    /// Extra attempts after the first one (for idempotent requests).
    pub retries: u32,
    /// Delay between print-status polls while a page is printing.
    pub poll_interval: Duration,
    /// Maximum PrintEnd polls before giving up.
    pub max_polls: u32,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
            retries: DEFAULT_RETRIES,
            poll_interval: DEFAULT_POLL_INTERVAL,
            max_polls: DEFAULT_MAX_POLLS,
        }
    }
}

/// Protocol version reported by the printer, e.g. 3.2 (raw 302).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProtocolVersion {
    pub major: u8,
    pub minor: u8,
}

impl ProtocolVersion {
    /// Version as the printer's raw number (`major * 100 + minor`).
    pub fn raw(self) -> u16 {
        self.major as u16 * 100 + self.minor as u16
    }
}

impl fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// Result of the Connect handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectResult {
    /// Result `0x01`: base protocol.
    Connected,
    /// Result `0x02`: "Connected New" (protocol v1 style).
    ConnectedNew,
    /// Result `0x03`: "Connected V3" (protocol version comes from status).
    ConnectedV3,
}

impl ConnectResult {
    /// Decode the Connect response byte.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0x01 => Some(Self::Connected),
            0x02 => Some(Self::ConnectedNew),
            0x03 => Some(Self::ConnectedV3),
            _ => None,
        }
    }

    /// The wire code of this result.
    pub fn code(self) -> u8 {
        match self {
            Self::Connected => 0x01,
            Self::ConnectedNew => 0x02,
            Self::ConnectedV3 => 0x03,
        }
    }
}

/// Parsed `0xB5` printer status response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterStatus {
    /// Protocol version (payload bytes 11/12, e.g. 3.2).
    pub protocol_version: ProtocolVersion,
    /// Maximum number of bytes the printer accepts per write.
    pub max_send_size: u16,
    /// Delay the printer wants between packets, in milliseconds.
    pub packet_interval: u8,
    /// Full response payload, including fields this crate does not name.
    pub raw: Vec<u8>,
}

/// Parsed `0xB3` print-status response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintStatus {
    pub page: u16,
    pub print_percent: u8,
    pub feed_percent: u8,
    /// `0` when the printer reports no error.
    pub error_code: u8,
}

impl PrintStatus {
    /// Parse a `0xB3` payload.
    ///
    /// The D11 Pro reports 8 bytes: page:u16, print %, feed %, then two
    /// telemetry bytes and two reserved bytes. The 10-byte form is used by
    /// other models and carries an error code at offset 6 (NiimBlueLib skips
    /// the two bytes after the percentages, then reads the error); bytes 4..5
    /// of the 8-byte form are telemetry (temperature/voltage), not an error.
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < 4 {
            return None;
        }
        Some(Self {
            page: u16::from_be_bytes([data[0], data[1]]),
            print_percent: data[2],
            feed_percent: data[3],
            error_code: if data.len() == 10 { data[6] } else { 0 },
        })
    }

    /// True once `pages` pages have finished printing and feeding.
    ///
    /// `page` is the completed-page counter (NiimBlueLib finishes on
    /// `status.page === pagesToPrint`). The idle state reported right after
    /// PageEnd has `page = 0` with both percentages at 100, so the
    /// percentages alone would end the job before the page starts.
    pub fn is_page_complete(&self, pages: u16) -> bool {
        self.page >= pages.max(1) && self.print_percent == 100 && self.feed_percent == 100
    }
}

/// Options for [`PrinterSession::print_job`].
///
/// The defaults are the sequence verified on the D11 Pro (protocol v5):
/// density 3, label type 1, page color 0, speed 0, one copy, 10 ms between
/// rows, the 9-byte PrintStart and the 13-byte SetPageSize.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintOptions {
    /// Number of copies (PrintStart page count and SetPageSize copies).
    pub copies: u16,
    /// PrintStart payload variant (1, 2, 7 or 9). Default 9.
    pub print_start_variant: u8,
    /// SetPageSize payload variant (2, 4, 6 or 13). Default 13.
    pub page_size_variant: u8,
    /// How the row black-dot counters are computed. Default [`CountMode::Split`].
    pub count_mode: CountMode,
    /// Page color byte for PrintStart (0 = black).
    pub page_color: u8,
    /// Speed byte for PrintStart.
    pub speed: u8,
    /// Poll PrintStatus after PageEnd until the printer reports the completed
    /// page (`page >= copies` and print/feed at 100 %).
    pub poll_status: bool,
    /// Print density (SetDensity). Default 3.
    pub density: u8,
    /// Label type (SetLabelType). Default 1.
    pub label_type: u8,
    /// Delay after each bitmap row. Default zero: the D11 Pro printed
    /// correctly over classic SPP with no pacing at all. BLE links may need a
    /// small delay if they cannot keep up.
    pub row_delay: Duration,
    /// Cutter / send-all fields of the 13-byte SetPageSize variant.
    pub page_size_extras: PageSizeExtras,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            copies: 1,
            print_start_variant: 9,
            page_size_variant: 13,
            count_mode: CountMode::Split,
            page_color: 0,
            speed: 0,
            poll_status: true,
            density: 3,
            label_type: 1,
            row_delay: Duration::ZERO,
            page_size_extras: PageSizeExtras::default(),
        }
    }
}

impl PrintOptions {
    /// Options pre-filled from a per-model print-task profile.
    ///
    /// Copies the PrintStart and SetPageSize variants; the remaining fields
    /// keep the D11 Pro defaults. `page_color` stays 0 (single color): callers
    /// requesting 16-level grayscale set it to 3 after checking the profile's
    /// [`niimbot_protocol::print_task::GraySupport`] and the printer's
    /// capabilities.
    pub fn for_profile(profile: &PrintTaskProfile) -> Self {
        Self {
            print_start_variant: profile.print_start_variant,
            page_size_variant: profile.page_size_variant,
            ..Self::default()
        }
    }
}

/// Errors from [`PrinterSession`].
#[derive(Debug)]
pub enum SessionError {
    /// The transport failed.
    Transport(TransportError),
    /// No response arrived within the configured attempts.
    Timeout { cmd: u8, attempts: u32 },
    /// The command has no unambiguous response opcode.
    NoResponseMapping(u8),
    /// The printer answered with a failure code.
    PrinterRejected { cmd: u8, code: u8 },
    /// Connect was answered with an unknown result code.
    ConnectRejected(u8),
    /// A response payload was shorter than the protocol requires.
    ShortPayload {
        cmd: u8,
        expected: usize,
        got: usize,
    },
    /// A frame in the byte stream failed to parse.
    Parse(ParseError),
    /// A payload builder rejected the requested variant.
    Payload(PayloadError),
    /// A bitmap row does not match the page width.
    RowWidth {
        row: usize,
        expected: usize,
        got: usize,
    },
    /// Grayscale levels do not form whole rows of the given width.
    GrayShape { width: u16, levels: usize },
    /// The grayscale job has more rows than a 16-bit row index can address.
    GrayTooTall(usize),
    /// The bitmap job has more rows than a 16-bit row index can address.
    TooTall(usize),
    /// The printer reported an error while printing.
    PrintError(u8),
    /// PrintEnd kept reporting "still printing" after the poll budget.
    PrintNotFinished,
    /// A print job with no rows.
    EmptyJob,
    /// Firmware image is empty.
    EmptyFirmware,
    /// Firmware image needs more chunk indices than a u16 can address.
    FirmwareTooLong(usize),
    /// The printer reported that the firmware CRC check failed (`0x9D` data != 1).
    FirmwareCheckRejected,
    /// The printer reported a firmware error (`0x9E` data != 1 or early error).
    FirmwareRejected,
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::Transport(err) => write!(f, "transport: {err}"),
            SessionError::Timeout { cmd, attempts } => {
                write!(f, "no response to 0x{cmd:02x} after {attempts} attempt(s)")
            }
            SessionError::NoResponseMapping(cmd) => {
                write!(f, "no response opcode known for 0x{cmd:02x}")
            }
            SessionError::PrinterRejected { cmd, code } => {
                write!(f, "printer rejected 0x{cmd:02x} with code 0x{code:02x}")
            }
            SessionError::ConnectRejected(code) => {
                write!(f, "connect rejected with code 0x{code:02x}")
            }
            SessionError::ShortPayload { cmd, expected, got } => write!(
                f,
                "0x{cmd:02x} response too short: expected {expected} bytes, got {got}"
            ),
            SessionError::Parse(err) => write!(f, "frame parse error: {err}"),
            SessionError::Payload(err) => write!(f, "payload error: {err}"),
            SessionError::RowWidth { row, expected, got } => write!(
                f,
                "row {row} width mismatch: expected {expected} bytes, got {got}"
            ),
            SessionError::GrayShape { width, levels } => write!(
                f,
                "grayscale data has {levels} levels, not whole rows of width {width}"
            ),
            SessionError::GrayTooTall(rows) => {
                write!(f, "grayscale job has {rows} rows; the row index is 16-bit")
            }
            SessionError::TooTall(rows) => {
                write!(f, "print job has {rows} rows; the row index is 16-bit")
            }
            SessionError::PrintError(code) => write!(f, "printer error 0x{code:02x}"),
            SessionError::PrintNotFinished => f.write_str("print did not finish"),
            SessionError::EmptyJob => f.write_str("print job has no rows"),
            SessionError::EmptyFirmware => f.write_str("firmware image is empty"),
            SessionError::FirmwareTooLong(bytes) => {
                write!(f, "firmware image is too large ({bytes} bytes)")
            }
            SessionError::FirmwareCheckRejected => {
                f.write_str("printer rejected the firmware CRC check")
            }
            SessionError::FirmwareRejected => {
                f.write_str("printer rejected the firmware (wrong model, downgrade protection or flash error)")
            }
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SessionError::Transport(err) => Some(err),
            SessionError::Parse(err) => Some(err),
            SessionError::Payload(err) => Some(err),
            _ => None,
        }
    }
}

impl From<TransportError> for SessionError {
    fn from(err: TransportError) -> Self {
        Self::Transport(err)
    }
}

impl From<ParseError> for SessionError {
    fn from(err: ParseError) -> Self {
        Self::Parse(err)
    }
}

impl From<PayloadError> for SessionError {
    fn from(err: PayloadError) -> Self {
        Self::Payload(err)
    }
}

/// Outcome of waiting for one response.
enum Wait {
    Frame(Frame),
    Timeout,
}

/// A connected printer conversation over any [`Transport`].
#[derive(Debug)]
pub struct PrinterSession<T: Transport> {
    transport: T,
    reassembler: Reassembler,
    /// Expected response opcode -> channel of the request waiting for it.
    pending: HashMap<u8, mpsc::Sender<Frame>>,
    /// Frames nobody was waiting for (page index, error reports, late replies).
    events: VecDeque<Frame>,
    /// Checksum errors seen on the link.
    parse_errors: VecDeque<ParseError>,
    config: SessionConfig,
    connected: bool,
    connect_result: Option<ConnectResult>,
    protocol_version: Option<ProtocolVersion>,
    max_send_size: u16,
    /// Printhead width from GetPrinterCapabilities, once queried.
    printhead_width: Option<u16>,
    /// 16-level grayscale support from GetPrinterCapabilities `0x20`, once queried.
    gray_supported: Option<bool>,
}

impl<T: Transport> PrinterSession<T> {
    /// New session with default [`SessionConfig`].
    pub fn new(transport: T) -> Self {
        Self::with_config(transport, SessionConfig::default())
    }

    /// New session with explicit configuration.
    pub fn with_config(transport: T, config: SessionConfig) -> Self {
        Self {
            transport,
            reassembler: Reassembler::new(),
            pending: HashMap::new(),
            events: VecDeque::new(),
            parse_errors: VecDeque::new(),
            config,
            connected: false,
            connect_result: None,
            protocol_version: None,
            max_send_size: 0,
            printhead_width: None,
            gray_supported: None,
        }
    }

    /// The underlying transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Mutable access to the underlying transport.
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Consume the session and return the transport.
    pub fn into_transport(self) -> T {
        self.transport
    }

    /// Session configuration.
    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// Mutable session configuration.
    pub fn config_mut(&mut self) -> &mut SessionConfig {
        &mut self.config
    }

    /// Whether the Connect handshake succeeded.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Connect result, once the handshake ran.
    pub fn connect_result(&self) -> Option<ConnectResult> {
        self.connect_result
    }

    /// Protocol version learned from the last status query.
    pub fn protocol_version(&self) -> Option<ProtocolVersion> {
        self.protocol_version
    }

    /// Maximum write size learned from the last status query (0 = unknown).
    pub fn max_send_size(&self) -> u16 {
        self.max_send_size
    }

    /// Take the unsolicited frames received so far.
    pub fn drain_events(&mut self) -> Vec<Frame> {
        self.events.drain(..).collect()
    }

    /// Take the checksum errors received so far.
    pub fn drain_parse_errors(&mut self) -> Vec<ParseError> {
        self.parse_errors.drain(..).collect()
    }

    // -----------------------------------------------------------------
    // Handshake and status
    // -----------------------------------------------------------------

    /// Send Connect (`0x03`-prefixed `0xC1`) and interpret the result.
    pub async fn connect(&mut self) -> Result<ConnectResult, SessionError> {
        let frame = Frame::new(opcodes::CONNECT, vec![0x01]).with_prefix([0x03]);
        let response = self
            .request_frame(frame, &[opcodes::CONNECT_RESP], true)
            .await?;
        let code = response.data.first().copied().unwrap_or(0);
        let result = ConnectResult::from_code(code).ok_or(SessionError::ConnectRejected(code))?;
        self.connected = true;
        self.connect_result = Some(result);
        Ok(result)
    }

    /// Query printer status (`0xA5`), learning protocol version and max send size.
    pub async fn status(&mut self) -> Result<PrinterStatus, SessionError> {
        let response = self.request(opcodes::STATUS_DATA, &[0x01]).await?;
        let data = &response.data;
        // 15 bytes in practice; 13 is the minimum this parser consumes.
        if data.len() < 13 {
            return Err(SessionError::ShortPayload {
                cmd: opcodes::STATUS_DATA_RESP,
                expected: 13,
                got: data.len(),
            });
        }
        let protocol_version = ProtocolVersion {
            major: data[11],
            minor: data[12],
        };
        let max_send_size = u16::from_be_bytes([data[6], data[7]]);
        if max_send_size > 0 {
            self.max_send_size = max_send_size;
        }
        self.protocol_version = Some(protocol_version);
        Ok(PrinterStatus {
            protocol_version,
            max_send_size,
            packet_interval: data[4],
            raw: data.clone(),
        })
    }

    /// Query print progress (`0xA3 [01]`).
    pub async fn print_status(&mut self) -> Result<PrintStatus, SessionError> {
        let response = self.request(opcodes::PRINT_STATUS, &[0x01]).await?;
        let data = &response.data;
        let status = PrintStatus::parse(data).ok_or(SessionError::ShortPayload {
            cmd: opcodes::PRINT_STATUS_RESP,
            expected: 4,
            got: data.len(),
        })?;
        Ok(status)
    }

    /// Query the printer capabilities (`0xAF`), returning the TLV payload.
    pub async fn printer_capabilities(&mut self) -> Result<Vec<u8>, SessionError> {
        let response = self
            .request(opcodes::GET_PRINTER_CAPABILITIES, &[0x01])
            .await?;
        Ok(response.data)
    }

    /// Query the capabilities and cache the printhead width (TLV field `0x0a`)
    /// and the 16-level grayscale support (TLV field `0x20`).
    ///
    /// Falls back to [`DEFAULT_PRINTHEAD_WIDTH`] when the printer does not
    /// report the field (or the payload is truncated).
    pub async fn query_printhead_width(&mut self) -> Result<u16, SessionError> {
        let data = self.printer_capabilities().await?;
        let width =
            payload::printhead_width_from_capabilities(&data).unwrap_or(DEFAULT_PRINTHEAD_WIDTH);
        self.printhead_width = Some(width);
        self.gray_supported = Some(payload::gray_supported_from_capabilities(&data));
        Ok(width)
    }

    /// Last known printhead width in dots (144 until the capabilities answer).
    pub fn printhead_width(&self) -> u16 {
        self.printhead_width.unwrap_or(DEFAULT_PRINTHEAD_WIDTH)
    }

    /// Whether the printer advertises 16-level grayscale printing, once the
    /// capabilities have been queried (`None` = not queried yet).
    pub fn gray_supported(&self) -> Option<bool> {
        self.gray_supported
    }

    /// Read the printer's key-function setting (`0x09 [01]` -> `0x0A`).
    ///
    /// Read-only: the D11 Pro 4.28 dispatch table only contains GetKeyFunction
    /// (no setter). The D11 Pro answers two bytes, e.g. `01 00`.
    pub async fn key_function(&mut self) -> Result<Vec<u8>, SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::GET_KEY_FUNCTION, vec![0x01]),
                &[opcodes::GET_KEY_FUNCTION_RESP],
                false,
            )
            .await?;
        Ok(response.data)
    }

    /// Read the printer's per-roll printing history (`0x52` pages).
    ///
    /// Each `0x62` reply carries up to five 12-byte records
    /// (`uuid[8]`, capacity u16, used u16); the firmware answers `0x63`
    /// (data = record count) once the pages are exhausted.
    pub async fn printing_history(&mut self) -> Result<Vec<payload::HistoryRecord>, SessionError> {
        let mut records = Vec::new();
        for page in 1u8..=4 {
            let frame = Frame::new(opcodes::PRINTING_HISTORY, vec![page]);
            let response = self
                .request_frame(
                    frame,
                    &[
                        opcodes::PRINTING_HISTORY_DATA,
                        opcodes::PRINTING_HISTORY_END,
                    ],
                    false,
                )
                .await?;
            if response.cmd == opcodes::PRINTING_HISTORY_END {
                break;
            }
            let page_records = payload::parse_history_records(&response.data);
            let count = page_records.len();
            records.extend(page_records);
            if count < 5 {
                break;
            }
        }
        Ok(records)
    }

    /// Read the roll RFID tag (`0x1A [01]` -> `0x1B`, 39 bytes on a D11 Pro).
    ///
    /// Layout: `uuid[8] | barcode | serial | limit:u16 BE | used:u16 BE | type`.
    /// Read-only; the D11 Pro 4.28 firmware blocks printing instead when the
    /// tag read fails or `used > limit` (error `0x14`, WriteRfidFail).
    pub async fn rfid_info(&mut self) -> Result<payload::RfidInfo, SessionError> {
        let response = self.request(opcodes::RFID_INFO, &[0x01]).await?;
        payload::parse_rfid_info(&response.data).ok_or(SessionError::ShortPayload {
            cmd: opcodes::RFID_INFO_RESP,
            expected: 39,
            got: response.data.len(),
        })
    }

    /// Read the RFID success counters (`0x54 [01]` -> `0x64`, two u16 BE).
    pub async fn rfid_success_times(&mut self) -> Result<(u16, u16), SessionError> {
        let response = self.request(opcodes::RFID_SUCCESS_TIMES, &[0x01]).await?;
        payload::parse_rfid_success_times(&response.data).ok_or(SessionError::ShortPayload {
            cmd: opcodes::RFID_SUCCESS_TIMES_RESP,
            expected: 4,
            got: response.data.len(),
        })
    }

    /// Read one SoundSettings flag (`0x58 [02, target, 00]` -> `0x68`).
    ///
    /// `target` 1 = BT sound, 2 = power sound. Firmware-verified request layout
    /// (D11 Pro 4.28): `[mode, target, value]` with mode 1 = set, 2 = get; the
    /// reply is `0x68 [mode, target, value]` (value 0/1).
    pub async fn sound_setting(&mut self, target: u8) -> Result<bool, SessionError> {
        let response = self
            .request(opcodes::SOUND_SETTINGS, &[0x02, target, 0x00])
            .await?;
        let (_, _, value) =
            payload::parse_sound_settings(&response.data).ok_or(SessionError::ShortPayload {
                cmd: opcodes::SOUND_SETTINGS_RESP,
                expected: 3,
                got: response.data.len(),
            })?;
        Ok(value != 0)
    }

    /// Set one SoundSettings flag (`0x58 [01, target, value]` -> `0x68 [01, target, 01]`).
    pub async fn set_sound_setting(&mut self, target: u8, on: bool) -> Result<(), SessionError> {
        let response = self
            .request(opcodes::SOUND_SETTINGS, &[0x01, target, u8::from(on)])
            .await?;
        let (_, _, value) =
            payload::parse_sound_settings(&response.data).ok_or(SessionError::ShortPayload {
                cmd: opcodes::SOUND_SETTINGS_RESP,
                expected: 3,
                got: response.data.len(),
            })?;
        if value == 0 {
            return Err(SessionError::PrinterRejected {
                cmd: opcodes::SOUND_SETTINGS_RESP,
                code: value,
            });
        }
        Ok(())
    }

    /// Pause the running job (`0xA6 [01]` -> `0xB6 [01]`).
    ///
    /// D11 Pro 4.28 handler `0x0101CA00` (static): data `01` runs `pause_job`
    /// (`0x102248C`), data `02` runs the resume path (`0x10230C4`); success
    /// answers `0xB6 [01]` (the earlier "0xA7" reply guess in the opcode table
    /// was corrected from the handler). When the printer is busy (`[0x203BC] !=
    /// 0`) it sends `0xDB [05]` instead.
    pub async fn pause(&mut self) -> Result<(), SessionError> {
        self.pause_resume(0x01).await
    }

    /// Resume a paused job (`0xA6 [02]` -> `0xB6 [01]`).
    pub async fn resume(&mut self) -> Result<(), SessionError> {
        self.pause_resume(0x02).await
    }

    async fn pause_resume(&mut self, mode: u8) -> Result<(), SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::PAUSE, vec![mode]),
                &[opcodes::PAUSE_RESP, opcodes::PRINT_ERROR],
                false,
            )
            .await?;
        if response.cmd == opcodes::PRINT_ERROR {
            return Err(SessionError::PrinterRejected {
                cmd: opcodes::PAUSE,
                code: response.data.first().copied().unwrap_or(0),
            });
        }
        expect_ok(&response, opcodes::PAUSE)
    }

    /// Cancel the current job (`0xDA` -> `0xD0 [01]` idle / `[00]` busy).
    ///
    /// D11 Pro 4.28 handler `0x01012AD4`: when the job is idle
    /// (`[0x47484+0x24]` is 0 or equals `+0x20`) it resets the job
    /// (`0x1020E64`), logs `0x0602` and answers `0xD0 [01]`; otherwise
    /// `0xD0 [00]`. Returns `true` when the printer accepted the cancel.
    pub async fn cancel_print(&mut self) -> Result<bool, SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::PRINT_CANCEL, vec![0x01]),
                &[opcodes::PRINT_CANCEL_RESP],
                false,
            )
            .await?;
        Ok(response.data.first().copied().unwrap_or(0) != 0)
    }

    /// Set the auto-shutdown time (`0x27 [value]` -> `0x37 [01]` / `[00]`).
    ///
    /// D11 Pro 4.28 handler `0x01017FA8` (static): accepts 1..4, stores the
    /// value at `[0x20920+7]` and replies `0x37 [01]`; out-of-range values
    /// answer `0x37 [00]`. Readback is `PrinterInfo 0x07` (one byte).
    pub async fn set_auto_shutdown_time(&mut self, value: u8) -> Result<(), SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::SET_AUTO_SHUTDOWN_TIME, vec![value]),
                &[opcodes::SET_AUTO_SHUTDOWN_TIME_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::SET_AUTO_SHUTDOWN_TIME)
    }

    /// Reset the printer settings (`0x28` -> `0x38 [01]`).
    ///
    /// D11 Pro 4.28 handler `0x01017FE8` (static): restores the settings
    /// defaults (`0x1024B08`) and persists them to flash (`0x10253C0`); it
    /// answers `0x38 [01]` but does not reboot the printer.
    pub async fn printer_reset(&mut self) -> Result<(), SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::PRINTER_RESET, vec![0x01]),
                &[opcodes::PRINTER_RESET_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::PRINTER_RESET)
    }

    /// Send a heartbeat (`0xDC [01]`) and return the response frame.
    pub async fn heartbeat(&mut self) -> Result<Frame, SessionError> {
        self.request_frame(
            Frame::new(opcodes::HEARTBEAT, vec![0x01]),
            &opcodes::HEARTBEAT_RESP,
            true,
        )
        .await
    }

    /// Query one `PrinterInfo` field (`0x40 [key]` -> `0x40 + key`).
    ///
    /// Key `0x08` is the model id, `0x09` the software version (`[major, minor]`
    /// on the D11 Pro), `0x0a` battery level and `0x0b` serial number.
    pub async fn printer_info(&mut self, key: u8) -> Result<Frame, SessionError> {
        let response_cmd = opcodes::PRINTER_INFO + key;
        self.request_frame(
            Frame::new(opcodes::PRINTER_INFO, vec![key]),
            &[response_cmd],
            false,
        )
        .await
    }

    // -----------------------------------------------------------------
    // Firmware upgrade (printer-driven CRC32 framing)
    // -----------------------------------------------------------------

    /// Flash a validated `0x18` firmware image over the active transport.
    ///
    /// Sequence (from the community protocol docs and NiimBlueLib):
    /// 1. `StartFirmwareUpgrade` (`0xF5 [major, minor]`, normal frame) ->
    ///    `0xF6`; the printer asks for the CRC with `0x90`.
    /// 2. Send `FirmwareCrc` (`0x91`, CRC32 of the whole file, big-endian).
    /// 3. The printer requests each 200-byte chunk with `0x9A index`; answer
    ///    with `0x9B index <chunk>`. Stop when a requested offset is past the
    ///    image.
    /// 4. Send `FirmwareNoMoreChunks` (`0x9C [1]`); wait for `0x9D [1]`.
    /// 5. Send `FirmwareCommit` (`0x92 [1]`); wait for `0x9E [1]`.
    ///
    /// The printer drives the transfer and may report an error (`0x9E [0]`)
    /// at any point. This method only speaks the protocol; callers must
    /// validate the image header, model and version before calling it.
    pub async fn firmware_upgrade(
        &mut self,
        image: &[u8],
        major: u8,
        minor: u8,
    ) -> Result<(), SessionError> {
        if image.is_empty() {
            return Err(SessionError::EmptyFirmware);
        }
        let chunk_count = image.len().div_ceil(FIRMWARE_CHUNK_SIZE);
        if chunk_count > u16::MAX as usize + 1 {
            return Err(SessionError::FirmwareTooLong(image.len()));
        }

        // 1. Start upgrade with the target version bytes (ordinary framing).
        let response = self
            .request_frame(
                Frame::new(opcodes::FIRMWARE_START, vec![major, minor]),
                &[opcodes::FIRMWARE_START_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::FIRMWARE_START)?;

        // 2. Wait until the printer asks for the whole-image CRC.
        let request = self
            .wait_for_event(
                &[opcodes::FIRMWARE_CRC_REQUEST, opcodes::FIRMWARE_RESULT],
                FIRMWARE_TIMEOUT,
            )
            .await?;
        if request.cmd == opcodes::FIRMWARE_RESULT {
            return Err(SessionError::FirmwareRejected);
        }
        let crc = niimbot_protocol::crc32(image).to_be_bytes();
        self.write_frame(&Frame::firmware(opcodes::FIRMWARE_CRC, 0, crc))
            .await?;

        // 3. Answer each chunk request with the requested 200-byte slice.
        loop {
            let request = self
                .wait_for_event(
                    &[opcodes::FIRMWARE_CHUNK_REQUEST, opcodes::FIRMWARE_RESULT],
                    FIRMWARE_TIMEOUT,
                )
                .await?;
            if request.cmd == opcodes::FIRMWARE_RESULT {
                return Err(SessionError::FirmwareRejected);
            }
            let offset = request.index as usize * FIRMWARE_CHUNK_SIZE;
            if offset >= image.len() {
                break;
            }
            let end = (offset + FIRMWARE_CHUNK_SIZE).min(image.len());
            self.write_frame(&Frame::firmware(
                opcodes::FIRMWARE_CHUNK,
                request.index,
                &image[offset..end],
            ))
            .await?;
        }

        // 4. No more chunks; wait for the CRC verification result.
        self.write_frame(&Frame::firmware(opcodes::FIRMWARE_END, 0, [0x01]))
            .await?;
        let check = self
            .wait_for_event(
                &[opcodes::FIRMWARE_CHECK_RESULT, opcodes::FIRMWARE_RESULT],
                FIRMWARE_TIMEOUT,
            )
            .await?;
        if check.cmd == opcodes::FIRMWARE_RESULT {
            return Err(SessionError::FirmwareRejected);
        }
        if check.data.first().copied() != Some(0x01) {
            return Err(SessionError::FirmwareCheckRejected);
        }

        // 5. Commit and wait for the final result.
        self.write_frame(&Frame::firmware(opcodes::FIRMWARE_COMMIT, 0, [0x01]))
            .await?;
        let result = self
            .wait_for_event(&[opcodes::FIRMWARE_RESULT], FIRMWARE_TIMEOUT)
            .await?;
        if result.data.first().copied() == Some(0x01) {
            Ok(())
        } else {
            Err(SessionError::FirmwareRejected)
        }
    }

    /// Wait for one of `expected` frames, reading from the link and keeping
    /// unrelated frames in the events queue for later.
    async fn wait_for_event(
        &mut self,
        expected: &[u8],
        timeout: Duration,
    ) -> Result<Frame, SessionError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(pos) = self
                .events
                .iter()
                .position(|frame| expected.contains(&frame.cmd))
            {
                return Ok(self.events.remove(pos).expect("position came from iter"));
            }
            match timeout_at(deadline, self.transport.read()).await {
                Ok(Ok(chunk)) => {
                    for item in self.reassembler.push(&chunk) {
                        match item {
                            Ok(frame) => self.events.push_back(frame),
                            Err(err) => self.parse_errors.push_back(err),
                        }
                    }
                }
                Ok(Err(err)) => return Err(SessionError::Transport(err)),
                Err(_) => {
                    return Err(SessionError::Timeout {
                        cmd: expected.first().copied().unwrap_or(0),
                        attempts: 1,
                    })
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Generic request machinery
    // -----------------------------------------------------------------

    /// Send a request and wait for its canonical response opcode.
    ///
    /// Retries on timeout (see [`SessionConfig::retries`]). Only use this for
    /// idempotent commands; print commands go through [`Self::print_job`].
    pub async fn request(&mut self, cmd: u8, data: &[u8]) -> Result<Frame, SessionError> {
        let expected = opcodes::response_for(cmd).ok_or(SessionError::NoResponseMapping(cmd))?;
        self.request_frame(Frame::new(cmd, data.to_vec()), &[expected], true)
            .await
    }

    /// Send a request and wait for its canonical response once (no retry).
    ///
    /// Best-effort setting commands use this so an unsupported command (for
    /// example SetPrintSpeed `0x22` on the D11 Pro) times out after one attempt
    /// instead of holding up the rest of the settings.
    pub async fn request_once(&mut self, cmd: u8, data: &[u8]) -> Result<Frame, SessionError> {
        let expected = opcodes::response_for(cmd).ok_or(SessionError::NoResponseMapping(cmd))?;
        self.request_frame(Frame::new(cmd, data.to_vec()), &[expected], false)
            .await
    }

    /// Send a one-way command (no response expected), e.g. a bitmap row.
    pub async fn send(&mut self, cmd: u8, data: &[u8]) -> Result<(), SessionError> {
        self.write_frame(&Frame::new(cmd, data.to_vec()))
            .await
            .map_err(SessionError::Transport)
    }

    async fn request_frame(
        &mut self,
        frame: Frame,
        expected: &[u8],
        retry: bool,
    ) -> Result<Frame, SessionError> {
        self.request_frame_timeout(frame, expected, retry, self.config.timeout)
            .await
    }

    /// [`Self::request_frame`] with an explicit per-attempt timeout.
    async fn request_frame_timeout(
        &mut self,
        frame: Frame,
        expected: &[u8],
        retry: bool,
        timeout: Duration,
    ) -> Result<Frame, SessionError> {
        if expected.is_empty() {
            return Err(SessionError::NoResponseMapping(frame.cmd));
        }
        let attempts = if retry { self.config.retries + 1 } else { 1 };
        for attempt in 0..attempts {
            let (tx, mut rx) = mpsc::channel(8);
            // The pending map lives in a local while the request is in
            // flight: if the future is cancelled (dropped at an await), the
            // entries are dropped with it instead of going stale in `self`.
            let mut pending = std::mem::take(&mut self.pending);
            for &response_cmd in expected {
                pending.insert(response_cmd, tx.clone());
            }
            let outcome = match self.write_frame(&frame).await {
                Ok(()) => self.await_response(&mut rx, &mut pending, timeout).await,
                Err(err) => Err(SessionError::Transport(err)),
            };
            drop(pending);
            match outcome? {
                Wait::Frame(response) => return Ok(response),
                Wait::Timeout if attempt + 1 < attempts => continue,
                Wait::Timeout => {
                    return Err(SessionError::Timeout {
                        cmd: frame.cmd,
                        attempts,
                    })
                }
            }
        }
        unreachable!("the loop always returns on the last attempt")
    }

    /// Read and dispatch frames until the waiting request receives one, or
    /// the deadline expires.
    async fn await_response(
        &mut self,
        rx: &mut mpsc::Receiver<Frame>,
        pending: &mut HashMap<u8, mpsc::Sender<Frame>>,
        timeout: Duration,
    ) -> Result<Wait, SessionError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(frame) = rx.try_recv() {
                return Ok(Wait::Frame(frame));
            }
            match timeout_at(deadline, self.transport.read()).await {
                Ok(Ok(chunk)) => {
                    for item in self.reassembler.push(&chunk) {
                        match item {
                            Ok(frame) => dispatch(frame, pending, &mut self.events),
                            Err(err) => self.parse_errors.push_back(err),
                        }
                    }
                }
                Ok(Err(err)) => return Err(SessionError::Transport(err)),
                Err(_) => return Ok(Wait::Timeout),
            }
        }
    }

    /// Encode a frame and write it. Transports split large buffers themselves
    /// (BLE chunks to the GATT write size); serial streams take the whole frame
    /// in one WriteFile, which matters because each Bluetooth SPP write costs a
    /// round-trip on Windows.
    async fn write_frame(&mut self, frame: &Frame) -> Result<(), TransportError> {
        self.transport.write(&frame.to_bytes()).await
    }

    // -----------------------------------------------------------------
    // Print job
    // -----------------------------------------------------------------

    /// Print a 1-bit bitmap with the sequence verified on the D11 Pro
    /// (the D110M_V4 print task).
    ///
    /// `rows` are packed bytes (MSB first, 1 = black), each exactly
    /// `ceil(width / 8)` bytes; `width` is the print width in dots. Columns are
    /// rounded up to a multiple of 8 for SetPageSize (the printer reads whole
    /// bytes).
    ///
    /// See [`Self::print_job_with_profile`] for the per-model command flow.
    pub async fn print_job(
        &mut self,
        rows: &[Vec<u8>],
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        self.print_job_with_profile(rows, width, options, &print_task::D110M_V4)
            .await
    }

    /// Print a 1-bit bitmap using a per-model print-task profile.
    ///
    /// The profile decides the command order and which optional steps run:
    ///
    /// * SetLabelType/SetDensity order (`label_type_before_density`),
    /// * PrintStart payload variant (`print_start_variant`),
    /// * PrintClear (`0x20`), PageStart (`0x03`, payload `01`) and the one-way
    ///   PrintStatus probe before SetPageSize (`status_before_page_size`),
    /// * SetPageSize payload variant (`page_size_variant`) and PrintQuantity
    ///   (`0x15`, payload = copies),
    /// * completion detection (`progress`): PrintStatus polling, the
    ///   `In_PrinterPageIndex` (`0xE0`) event, the PageEnd response, or the
    ///   PrintEnd poll,
    /// * the Heartbeat/PrinterFree tail (`heartbeat_after_print_end`).
    ///
    /// `options` supplies copies, density, label type, page color, speed, row
    /// pacing and status polling; the profile supplies the payload variants.
    pub async fn print_job_with_profile(
        &mut self,
        rows: &[Vec<u8>],
        width: u16,
        options: &PrintOptions,
        profile: &PrintTaskProfile,
    ) -> Result<(), SessionError> {
        if rows.is_empty() || width == 0 {
            return Err(SessionError::EmptyJob);
        }
        if rows.len() > u16::MAX as usize {
            return Err(SessionError::TooTall(rows.len()));
        }
        let stride = (width as usize).div_ceil(8);
        for (i, row) in rows.iter().enumerate() {
            if row.len() != stride {
                return Err(SessionError::RowWidth {
                    row: i,
                    expected: stride,
                    got: row.len(),
                });
            }
        }
        let height = rows.len() as u16;
        // The printer's column count is byte-aligned.
        let cols = u16::try_from(stride * 8).unwrap_or(u16::MAX);

        self.begin_job(options, profile, height, cols).await?;

        // Rows, paced by the printer packet interval. With no pacing (the
        // default) rows are batched into a few larger writes: a WriteFile
        // per 24-byte row over Windows Bluetooth SPP is far too slow.
        if options.row_delay.is_zero() {
            let mut batch: Vec<u8> = Vec::with_capacity(ROW_BATCH_BYTES * 2);
            for (index, row) in rows.iter().enumerate() {
                let frame = payload::row_frame(index as u16, row, 1, options.count_mode);
                let bytes = frame.to_bytes();
                if !batch.is_empty() && batch.len() + bytes.len() > ROW_BATCH_BYTES {
                    self.transport
                        .write(&batch)
                        .await
                        .map_err(SessionError::Transport)?;
                    batch.clear();
                }
                batch.extend_from_slice(&bytes);
            }
            if !batch.is_empty() {
                self.transport
                    .write(&batch)
                    .await
                    .map_err(SessionError::Transport)?;
            }
        } else {
            for (index, row) in rows.iter().enumerate() {
                let frame = payload::row_frame(index as u16, row, 1, options.count_mode);
                self.write_frame(&frame).await?;
                tokio::time::sleep(options.row_delay).await;
            }
        }

        self.finish_job(options, profile).await
    }

    async fn set_density(&mut self, options: &PrintOptions) -> Result<(), SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::SET_DENSITY, vec![options.density]),
                &[opcodes::SET_DENSITY_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::SET_DENSITY)
    }

    async fn set_label_type(&mut self, options: &PrintOptions) -> Result<(), SessionError> {
        let response = self
            .request_frame(
                Frame::new(opcodes::SET_LABEL_TYPE, vec![options.label_type]),
                &[opcodes::SET_LABEL_TYPE_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::SET_LABEL_TYPE)
    }

    /// Density/label type, PrintStart, the task's pre-page steps and
    /// SetPageSize / PrintQuantity.
    async fn begin_job(
        &mut self,
        options: &PrintOptions,
        profile: &PrintTaskProfile,
        height: u16,
        cols: u16,
    ) -> Result<(), SessionError> {
        // 1. Label type and density, in the order the task expects.
        if profile.label_type_before_density {
            self.set_label_type(options).await?;
            self.set_density(options).await?;
        } else {
            self.set_density(options).await?;
            self.set_label_type(options).await?;
        }

        // 2. PrintStart.
        let start = payload::print_start_payload(
            profile.print_start_variant,
            options.copies,
            options.page_color,
            options.speed,
        )?;
        let response = self
            .request_frame(
                Frame::new(opcodes::PRINT_START, start),
                &[opcodes::PRINT_START_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::PRINT_START)?;

        // 3. Optional per-page steps before the page geometry.
        if profile.print_clear {
            let response = self
                .request_frame(
                    Frame::new(opcodes::PRINT_CLEAR, vec![0x01]),
                    &[opcodes::PRINT_CLEAR_RESP],
                    false,
                )
                .await?;
            expect_ok(&response, opcodes::PRINT_CLEAR)?;
        }
        if profile.page_start {
            let response = self
                .request_frame(
                    Frame::new(opcodes::PAGE_START, vec![0x01]),
                    &[opcodes::PAGE_START_RESP],
                    false,
                )
                .await?;
            expect_ok(&response, opcodes::PAGE_START)?;
        }
        if profile.status_before_page_size {
            // One-way progress probe before the page geometry (D110M_V4 task).
            self.send(opcodes::PRINT_STATUS, &[0x01]).await?;
        }

        // 4. SetPageSize.
        let size = if profile.page_size_variant == 13 {
            payload::page_size_payload_13(height, cols, options.copies, options.page_size_extras)
        } else {
            payload::page_size_payload(profile.page_size_variant, height, cols, options.copies)?
        };
        let response = self
            .request_frame(
                Frame::new(opcodes::SET_PAGE_SIZE, size),
                &[opcodes::SET_PAGE_SIZE_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::SET_PAGE_SIZE)?;

        // 5. PrintQuantity (tasks that set the copy count separately).
        if profile.print_quantity {
            let quantity = options.copies.max(1);
            let response = self
                .request_frame(
                    Frame::new(opcodes::PRINT_QUANTITY, quantity.to_be_bytes().to_vec()),
                    &[opcodes::PRINT_QUANTITY_RESP],
                    false,
                )
                .await?;
            expect_ok(&response, opcodes::PRINT_QUANTITY)?;
        }
        Ok(())
    }

    /// PageEnd, completion detection and PrintEnd, then the task tail.
    async fn finish_job(
        &mut self,
        options: &PrintOptions,
        profile: &PrintTaskProfile,
    ) -> Result<(), SessionError> {
        // 1. PageEnd. The printer starts printing before answering, so this
        //    waits longer than a plain request.
        let mut page_end = self
            .request_frame_timeout(
                Frame::new(opcodes::PAGE_END, vec![0x01]),
                &[opcodes::PAGE_END_RESP],
                false,
                PAGE_END_TIMEOUT,
            )
            .await?;

        // 2. Completion detection.
        match profile.progress {
            ProgressMode::PrintStatus => {
                expect_ok(&page_end, opcodes::PAGE_END)?;
                if options.poll_status {
                    // Poll PrintStatus until the printer reports the completed
                    // page: `page` must have reached the copy count, and print
                    // and feed must both be 100 %. Percentages alone are not
                    // enough: right after PageEnd the printer still answers
                    // with its idle state (`page = 0, print = 100, feed = 100`)
                    // before the page starts, and sending PrintEnd on that
                    // answer silently aborts the job.
                    let pages = options.copies.max(1);
                    let mut complete = false;
                    let mut last_error = 0;
                    for poll in 0..=self.config.max_polls {
                        let status = self.print_status().await?;
                        if status.is_page_complete(pages) {
                            complete = true;
                            break;
                        }
                        // Some models report a benign RFID-write error while
                        // the page still prints; only surface it if the page
                        // never ends.
                        if status.error_code != 0 {
                            last_error = status.error_code;
                        }
                        if poll < self.config.max_polls {
                            tokio::time::sleep(self.config.poll_interval).await;
                        }
                    }
                    if !complete {
                        return Err(if last_error != 0 {
                            SessionError::PrintError(last_error)
                        } else {
                            SessionError::PrintNotFinished
                        });
                    }
                }
            }
            ProgressMode::PageIndexE0 => {
                expect_ok(&page_end, opcodes::PAGE_END)?;
                if options.poll_status {
                    // D11_V1: wait for In_PrinterPageIndex (0xE0) whose u16
                    // payload equals the total page count.
                    let pages = options.copies.max(1);
                    let mut complete = false;
                    for _ in 0..=self.config.max_polls {
                        match self
                            .wait_for_event(&[opcodes::PAGE_INDEX], self.config.poll_interval)
                            .await
                        {
                            Ok(frame) => {
                                let value = if frame.data.len() >= 2 {
                                    u16::from_be_bytes([frame.data[0], frame.data[1]])
                                } else {
                                    0
                                };
                                if value >= pages {
                                    complete = true;
                                    break;
                                }
                            }
                            Err(SessionError::Timeout { .. }) => {}
                            Err(err) => return Err(err),
                        }
                    }
                    if !complete {
                        return Err(SessionError::PrintNotFinished);
                    }
                }
            }
            ProgressMode::PageEndResponse => {
                // B21_L2B: the PageEnd response itself reports completion
                // (`01` finished, `00` still printing).
                let mut complete = false;
                for poll in 0..=self.config.max_polls {
                    let code = page_end.data.first().copied().unwrap_or(0x01);
                    if code == 0x01 {
                        complete = true;
                        break;
                    }
                    if code != 0x00 {
                        return Err(SessionError::PrinterRejected {
                            cmd: opcodes::PAGE_END,
                            code,
                        });
                    }
                    if poll == self.config.max_polls {
                        break;
                    }
                    tokio::time::sleep(self.config.poll_interval).await;
                    page_end = self
                        .request_frame_timeout(
                            Frame::new(opcodes::PAGE_END, vec![0x01]),
                            &[opcodes::PAGE_END_RESP],
                            false,
                            PAGE_END_TIMEOUT,
                        )
                        .await?;
                }
                if !complete {
                    return Err(SessionError::PrintNotFinished);
                }
            }
            ProgressMode::PrintEndPoll => {
                // B21_V1: the PrintEnd polling loop below is the completion check.
                expect_ok(&page_end, opcodes::PAGE_END)?;
            }
        }

        // 3. PrintEnd, retried while the printer still reports "printing".
        let mut finished = false;
        for poll in 0..=self.config.max_polls {
            let response = self
                .request_frame(
                    Frame::new(opcodes::PRINT_END, vec![0x01]),
                    &[opcodes::PRINT_END_RESP],
                    true,
                )
                .await?;
            // 0x01 = finished, 0x00 = still printing.
            if response.data.first().copied().unwrap_or(0x01) == 0x01 {
                finished = true;
                break;
            }
            if poll < self.config.max_polls {
                tokio::time::sleep(self.config.poll_interval).await;
            }
        }
        if !finished {
            return Err(SessionError::PrintNotFinished);
        }

        // 4. Tail: the D110M_V4 task sends a one-way Heartbeat (and the
        //    best-effort PrinterFree query) after PrintEnd.
        if profile.heartbeat_after_print_end {
            self.close_job().await?;
        }
        Ok(())
    }

    /// Heartbeat and GetPrinterFree (`0xc3`).
    ///
    /// `0xc3` is only a "is the printer free?" query, not a release command,
    /// and plain consecutive jobs print fine without it. It is sent as a
    /// best-effort query because the lab sequence included it; failures are
    /// ignored (some models do not answer `0xc4`).
    async fn close_job(&mut self) -> Result<(), SessionError> {
        self.send(opcodes::HEARTBEAT, &[0x01]).await?;
        let _ = self
            .request_frame(
                Frame::new(opcodes::PRINTER_FREE, vec![0x01]),
                &[opcodes::PRINTER_FREE_RESP],
                true,
            )
            .await;
        Ok(())
    }

    /// Print a 16-level grayscale label (D110M_V4 task).
    ///
    /// See [`Self::print_gray_job_with_profile`].
    pub async fn print_gray_job(
        &mut self,
        levels: &[u8],
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        self.print_gray_job_with_profile(levels, width, options, &print_task::D110M_V4)
            .await
    }

    /// Print a 16-level grayscale label with a per-model print-task profile.
    ///
    /// `levels` is row-major, one 4-bit level per dot (`0` = white,
    /// `15` = black), exactly `width` levels per row. Rows are sent as `0x8d`
    /// frames (16-bit length); runs of blank rows are collapsed into `0x84`
    /// payloads. Callers must set `options.page_color = 3` and only use a
    /// profile whose `gray` is capability-gated.
    pub async fn print_gray_job_with_profile(
        &mut self,
        levels: &[u8],
        width: u16,
        options: &PrintOptions,
        profile: &PrintTaskProfile,
    ) -> Result<(), SessionError> {
        if levels.is_empty() || width == 0 {
            return Err(SessionError::EmptyJob);
        }
        let row_width = width as usize;
        if !levels.len().is_multiple_of(row_width) {
            return Err(SessionError::GrayShape {
                width,
                levels: levels.len(),
            });
        }
        let height = levels.len() / row_width;
        if height > u16::MAX as usize {
            return Err(SessionError::GrayTooTall(height));
        }

        self.begin_job(options, profile, height as u16, width)
            .await?;

        let mut y = 0usize;
        while y < height {
            let row = &levels[y * row_width..(y + 1) * row_width];
            if row.iter().all(|&level| (level & 0x0F) == 0) {
                let mut repeat = 1usize;
                while repeat < u8::MAX as usize
                    && y + repeat < height
                    && levels[(y + repeat) * row_width..(y + repeat + 1) * row_width]
                        .iter()
                        .all(|&level| (level & 0x0F) == 0)
                {
                    repeat += 1;
                }
                let frame = payload::gray_blank_row_frame(y as u16, repeat as u8);
                self.write_frame(&frame).await?;
                y += repeat;
            } else {
                let frame = payload::gray_row_frame(y as u16, 1, row);
                self.write_frame(&frame).await?;
                y += 1;
            }
        }

        self.finish_job(options, profile).await
    }
}

/// Route a frame to the request waiting for its opcode, or to the events.
fn dispatch(
    frame: Frame,
    pending: &mut HashMap<u8, mpsc::Sender<Frame>>,
    events: &mut VecDeque<Frame>,
) {
    if let Some(tx) = pending.get(&frame.cmd) {
        // Capacity is 8 and one request is in flight, so this cannot block;
        // a full channel would mean a protocol bug, not backpressure.
        let _ = tx.try_send(frame);
    } else {
        events.push_back(frame);
    }
}

/// Interpret a command response: empty or `0x01` is success.
fn expect_ok(response: &Frame, cmd: u8) -> Result<(), SessionError> {
    match response.data.first() {
        None | Some(0x01) => Ok(()),
        Some(&code) => Err(SessionError::PrinterRejected { cmd, code }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_options_for_profile_copy_the_task_variants() {
        use niimbot_protocol::print_task;
        let v4 = PrintOptions::for_profile(&print_task::D110M_V4);
        assert_eq!(v4.print_start_variant, 9);
        assert_eq!(v4.page_size_variant, 13);
        assert_eq!(v4.page_color, 0);
        let d110 = PrintOptions::for_profile(&print_task::D110);
        assert_eq!(d110.print_start_variant, 1);
        assert_eq!(d110.page_size_variant, 4);
        let b1 = PrintOptions::for_profile(&print_task::B1);
        assert_eq!(b1.print_start_variant, 7);
        assert_eq!(b1.page_size_variant, 6);
        // Unknown models fall back to the current D110M_V4 task.
        assert_eq!(
            print_task::profile_for_model(None, Some("unknown")).id,
            print_task::DEFAULT_PROFILE.id
        );
    }

    #[test]
    fn protocol_version_roundtrip() {
        let v = ProtocolVersion { major: 3, minor: 2 };
        assert_eq!(v.raw(), 302);
        assert_eq!(v.to_string(), "3.2");
    }

    #[test]
    fn connect_result_codes() {
        for code in [1u8, 2, 3] {
            assert_eq!(ConnectResult::from_code(code).unwrap().code(), code);
        }
        assert!(ConnectResult::from_code(0x5a).is_none());
    }

    #[test]
    fn print_options_defaults_match_the_verified_sequence() {
        let options = PrintOptions::default();
        assert_eq!(options.density, 3);
        assert_eq!(options.label_type, 1);
        assert_eq!(options.page_color, 0);
        assert_eq!(options.speed, 0);
        assert_eq!(options.copies, 1);
        assert_eq!(options.row_delay, Duration::ZERO);
        assert_eq!(options.print_start_variant, 9);
        assert_eq!(options.page_size_variant, 13);
        assert_eq!(options.count_mode, CountMode::Split);
    }

    #[test]
    fn print_status_parse_uses_the_completed_page_and_real_error_offset() {
        // Real D11 Pro status: 8 bytes. Idle right after PageEnd.
        let idle = PrintStatus::parse(&[0x00, 0x00, 100, 100, 0x15, 0x17, 0x00, 0x00]).unwrap();
        assert_eq!(idle, PrintStatus {
            page: 0,
            print_percent: 100,
            feed_percent: 100,
            error_code: 0,
        });
        assert!(!idle.is_page_complete(1), "idle state must not end the job");

        // Completed page: page counter reached 1, telemetry bytes are not errors.
        let done = PrintStatus::parse(&[0x00, 0x01, 100, 100, 0x15, 0x16, 0x00, 0x00]).unwrap();
        assert_eq!(done.error_code, 0);
        assert!(done.is_page_complete(1));
        assert!(!done.is_page_complete(2), "one of two copies is not done");

        // Mid-print: page still 0 even while percentages climb.
        let busy = PrintStatus::parse(&[0x00, 0x00, 0x64, 0x41, 0x15, 0x16, 0x00, 0x01]).unwrap();
        assert!(!busy.is_page_complete(1));

        // 10-byte form: error code lives at offset 6.
        let error = PrintStatus::parse(&[0, 0, 50, 0, 0x11, 0x22, 0x17, 0, 0, 0]).unwrap();
        assert_eq!(error.error_code, 0x17);
        assert!(!error.is_page_complete(1));

        // Two copies completed.
        let two = PrintStatus::parse(&[0x00, 0x02, 100, 100, 0x15, 0x16, 0x00, 0x00]).unwrap();
        assert!(two.is_page_complete(2));
        assert!(PrintStatus::parse(&[0, 1, 100]).is_none());
    }

    #[tokio::test]
    async fn cancelling_a_request_drops_its_pending_entry() {
        let transport =
            crate::mock::MockTransport::new(niimbot_mock::MockPrinter::with_config(64, 302, 244));
        let mut session = PrinterSession::new(transport);
        session.connect().await.unwrap();
        // Lose the PageEnd response, then cancel while the request waits.
        session.transport_mut().drop_next_reads(1);
        let options = PrintOptions {
            row_delay: Duration::ZERO,
            ..PrintOptions::default()
        };
        let rows = vec![vec![0xFFu8; 8]; 2];
        let job = session.print_job(&rows, 64, &options);
        let result = tokio::time::timeout(Duration::from_millis(100), job).await;
        assert!(result.is_err(), "the job is still waiting for 0xE4");
        assert!(
            session.pending.is_empty(),
            "cancellation left a stale pending entry"
        );
    }
}
