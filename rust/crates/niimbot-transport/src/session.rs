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
    payload::{self, CountMode},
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

/// Options for [`PrinterSession::print_job`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintOptions {
    /// Number of copies (also the PrintStart page count).
    pub copies: u16,
    /// PrintStart payload variant (1, 2, 7 or 9).
    pub print_start_variant: u8,
    /// SetPageSize payload variant (2, 4 or 6).
    pub page_size_variant: u8,
    /// How the row black-dot counters are computed.
    pub count_mode: CountMode,
    /// Color byte for PrintStart (0 = black).
    pub color: u8,
    /// Speed byte for the 9-byte PrintStart variant.
    pub speed: u8,
    /// Poll PrintStatus while waiting for PrintEnd to report completion.
    pub poll_status: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            copies: 1,
            print_start_variant: 7,
            page_size_variant: 4,
            count_mode: CountMode::Zero,
            color: 0,
            speed: 0,
            poll_status: true,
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
    /// The printer reported an error while printing.
    PrintError(u8),
    /// PrintEnd kept reporting "still printing" after the poll budget.
    PrintNotFinished,
    /// A print job with no rows.
    EmptyJob,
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
            SessionError::PrintError(code) => write!(f, "printer error 0x{code:02x}"),
            SessionError::PrintNotFinished => f.write_str("print did not finish"),
            SessionError::EmptyJob => f.write_str("print job has no rows"),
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

    /// Query print progress (`0xA3`).
    pub async fn print_status(&mut self) -> Result<PrintStatus, SessionError> {
        let response = self.request(opcodes::PRINT_STATUS, &[]).await?;
        let data = &response.data;
        if data.len() < 4 {
            return Err(SessionError::ShortPayload {
                cmd: opcodes::PRINT_STATUS_RESP,
                expected: 4,
                got: data.len(),
            });
        }
        Ok(PrintStatus {
            page: u16::from_be_bytes([data[0], data[1]]),
            print_percent: data[2],
            feed_percent: data[3],
            error_code: data.get(4).copied().unwrap_or(0),
        })
    }

    /// Send a heartbeat (`0xDC`) and return the response frame.
    pub async fn heartbeat(&mut self) -> Result<Frame, SessionError> {
        self.request_frame(
            Frame::new(opcodes::HEARTBEAT, Vec::new()),
            &opcodes::HEARTBEAT_RESP,
            true,
        )
        .await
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
        if expected.is_empty() {
            return Err(SessionError::NoResponseMapping(frame.cmd));
        }
        let attempts = if retry { self.config.retries + 1 } else { 1 };
        for attempt in 0..attempts {
            let (tx, mut rx) = mpsc::channel(8);
            for &response_cmd in expected {
                self.pending.insert(response_cmd, tx.clone());
            }
            let outcome = match self.write_frame(&frame).await {
                Ok(()) => self.await_response(&mut rx).await,
                Err(err) => Err(SessionError::Transport(err)),
            };
            for &response_cmd in expected {
                self.pending.remove(&response_cmd);
            }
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
    ) -> Result<Wait, SessionError> {
        let deadline = Instant::now() + self.config.timeout;
        loop {
            if let Ok(frame) = rx.try_recv() {
                return Ok(Wait::Frame(frame));
            }
            match timeout_at(deadline, self.transport.read()).await {
                Ok(Ok(chunk)) => {
                    for item in self.reassembler.push(&chunk) {
                        match item {
                            Ok(frame) => self.dispatch(frame),
                            Err(err) => self.parse_errors.push_back(err),
                        }
                    }
                }
                Ok(Err(err)) => return Err(SessionError::Transport(err)),
                Err(_) => return Ok(Wait::Timeout),
            }
        }
    }

    /// Route a frame to the request waiting for its opcode, or to the events.
    fn dispatch(&mut self, frame: Frame) {
        if let Some(tx) = self.pending.get(&frame.cmd) {
            // Capacity is 8 and one request is in flight, so this cannot
            // block; a full channel would mean a protocol bug, not backpressure.
            let _ = tx.try_send(frame);
        } else {
            self.events.push_back(frame);
        }
    }

    /// Encode a frame and write it, split into printer-sized chunks.
    async fn write_frame(&mut self, frame: &Frame) -> Result<(), TransportError> {
        let bytes = frame.to_bytes();
        let chunk = self.write_chunk_size();
        for part in bytes.chunks(chunk) {
            self.transport.write(part).await?;
        }
        Ok(())
    }

    /// Conservative 20-byte chunks until the printer reports its limit.
    fn write_chunk_size(&self) -> usize {
        if self.max_send_size >= 20 {
            self.max_send_size as usize
        } else {
            20
        }
    }

    // -----------------------------------------------------------------
    // Print job
    // -----------------------------------------------------------------

    /// Print a 1-bit bitmap.
    ///
    /// `rows` are packed bytes (MSB first, 1 = black), each exactly
    /// `ceil(width / 8)` bytes; `width` is the printhead width in dots.
    ///
    /// Sequence: PrintStart -> PageStart -> SetPageSize -> rows (`0x85`, with
    /// runs of blank rows collapsed into `0x84`) -> PageEnd -> PrintEnd polled
    /// until the printer reports completion.
    pub async fn print_job(
        &mut self,
        rows: &[Vec<u8>],
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        if rows.is_empty() {
            return Err(SessionError::EmptyJob);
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
        self.begin_page(height, width, options).await?;

        // 4. Rows: coalesce consecutive blank rows into one 0x84 run.
        let mut index = 0u16;
        while index < height {
            let i = index as usize;
            if rows[i].iter().all(|&b| b == 0) {
                let mut repeat = 1u8;
                while repeat < u8::MAX
                    && (i + repeat as usize) < rows.len()
                    && rows[i + repeat as usize].iter().all(|&b| b == 0)
                {
                    repeat += 1;
                }
                let frame = payload::empty_row_frame(index, repeat);
                self.write_frame(&frame).await?;
                index += repeat as u16;
            } else {
                let frame = payload::row_frame(index, &rows[i], 1, options.count_mode);
                self.write_frame(&frame).await?;
                index += 1;
            }
        }

        self.end_page(options).await
    }

    /// Print a 16-level grayscale label.
    ///
    /// `levels` is row-major, one 4-bit level per dot (`0` = white,
    /// `15` = black), exactly `width` levels per row. Rows are sent as `0x8d`
    /// frames (16-bit length); runs of blank rows are collapsed into `0x84`
    /// payloads.
    ///
    /// Sequence: PrintStart -> PageStart -> SetPageSize -> rows -> PageEnd ->
    /// PrintEnd polled until the printer reports completion.
    pub async fn print_gray_job(
        &mut self,
        levels: &[u8],
        width: u16,
        options: &PrintOptions,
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

        self.begin_page(height as u16, width, options).await?;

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

        self.end_page(options).await
    }

    /// PrintStart, PageStart and SetPageSize for one page.
    async fn begin_page(
        &mut self,
        height: u16,
        width: u16,
        options: &PrintOptions,
    ) -> Result<(), SessionError> {
        // 1. PrintStart.
        let start = payload::print_start_payload(
            options.print_start_variant,
            options.copies,
            options.color,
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

        // 2. PageStart.
        let response = self
            .request_frame(
                Frame::new(opcodes::PAGE_START, Vec::new()),
                &[opcodes::PAGE_START_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::PAGE_START)?;

        // 3. SetPageSize.
        let size =
            payload::page_size_payload(options.page_size_variant, height, width, options.copies)?;
        let response = self
            .request_frame(
                Frame::new(opcodes::SET_PAGE_SIZE, size),
                &[opcodes::SET_PAGE_SIZE_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::SET_PAGE_SIZE)
    }

    /// PageEnd and the PrintEnd polling loop.
    async fn end_page(&mut self, options: &PrintOptions) -> Result<(), SessionError> {
        // PageEnd.
        let response = self
            .request_frame(
                Frame::new(opcodes::PAGE_END, Vec::new()),
                &[opcodes::PAGE_END_RESP],
                false,
            )
            .await?;
        expect_ok(&response, opcodes::PAGE_END)?;

        // PrintEnd, polled while the printer is still feeding.
        for poll in 0..=self.config.max_polls {
            let response = self
                .request_frame(
                    Frame::new(opcodes::PRINT_END, Vec::new()),
                    &[opcodes::PRINT_END_RESP],
                    true,
                )
                .await?;
            // 0x01 = finished, 0x00 = still printing.
            if response.data.first().copied().unwrap_or(0x01) == 0x01 {
                return Ok(());
            }
            if options.poll_status {
                let status = self.print_status().await?;
                if status.error_code != 0 {
                    return Err(SessionError::PrintError(status.error_code));
                }
            }
            if poll < self.config.max_polls {
                tokio::time::sleep(self.config.poll_interval).await;
            }
        }
        Err(SessionError::PrintNotFinished)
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
}
