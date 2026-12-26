//! Session tests against the virtual printer and scripted transports.
//!
//! The mock runs the real frame codec on both sides: requests are chunked into
//! printer-sized writes, responses are chunked into BLE-sized reads, and the
//! row store is compared with the input bitmap at the end.

use std::collections::VecDeque;
use std::time::Duration;

use async_trait::async_trait;
use niimbot_mock::MockPrinter;
use niimbot_protocol::{opcodes, print_task, Frame};
use niimbot_transport::{
    ConnectResult, MockTransport, PrintOptions, PrinterSession, SessionConfig, SessionError,
    Transport, TransportError,
};

const WIDTH: u16 = 64;
const HEIGHT: usize = 16;
const STRIDE: usize = WIDTH as usize / 8;

/// Deterministic bitmap with blank runs (rows 0-2 and row 7).
fn test_bitmap() -> Vec<Vec<u8>> {
    (0..HEIGHT)
        .map(|y| {
            if matches!(y, 0..=2 | 7) {
                vec![0u8; STRIDE]
            } else {
                (0..STRIDE)
                    .map(|x| ((x * 37 + y * 11 + 3) & 0xFF) as u8)
                    .collect()
            }
        })
        .collect()
}

fn fast_config() -> SessionConfig {
    SessionConfig {
        timeout: Duration::from_millis(80),
        retries: 1,
        poll_interval: Duration::from_millis(1),
        max_polls: 2,
    }
}

/// Rebuild the bitmap from the mock's row store.
fn reconstruct(printer: &MockPrinter) -> Vec<u8> {
    let mut out = Vec::new();
    for row in 0..HEIGHT as u16 {
        out.extend_from_slice(&printer.rows[&row]);
    }
    out
}

#[tokio::test]
async fn connect_status_and_full_print_job() {
    // Printer accepts 20-byte writes; reads are fragmented to 5 bytes.
    let transport = MockTransport::new(MockPrinter::with_config(WIDTH, 302, 20)).with_chunk_size(5);
    let mut session = PrinterSession::with_config(transport, fast_config());

    assert_eq!(session.connect().await.unwrap(), ConnectResult::ConnectedV3);
    assert!(session.is_connected());

    let status = session.status().await.unwrap();
    assert_eq!(status.protocol_version.raw(), 302);
    assert_eq!(status.protocol_version.to_string(), "3.2");
    assert_eq!(status.max_send_size, 20);
    assert_eq!(session.max_send_size(), 20);

    let rows = test_bitmap();
    session
        .print_job(&rows, WIDTH, &PrintOptions::default())
        .await
        .unwrap();

    let printer = session.transport().printer();
    assert!(printer.print_started);
    assert_eq!(printer.page_rows, HEIGHT as u16);
    assert_eq!(printer.page_cols, WIDTH);
    assert_eq!(printer.rows.len(), HEIGHT);
    // Every row, including blank ones, is sent as 0x85 and stored unchanged.
    assert_eq!(reconstruct(printer), rows.concat());
    assert!(printer
        .log
        .iter()
        .all(|entry| !entry.starts_with("cmd=0x84")));
}

/// Row widths in bytes for a print width, rounded up to whole bytes.
fn stride(width: u16) -> usize {
    (width as usize).div_ceil(8)
}

#[tokio::test]
async fn print_job_sends_the_verified_sequence_in_order() {
    const HEAD: u16 = 144;
    let transport = MockTransport::new(MockPrinter::with_config(HEAD, 500, 244));
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();
    // Drop the Connect frame: this test asserts the print sequence alone.
    session.transport_mut().printer_mut().log.clear();

    let rows: Vec<Vec<u8>> = (0..4)
        .map(|y| {
            (0..stride(HEAD))
                .map(|x| ((x * 31 + y * 17) & 0xFF) as u8)
                .collect()
        })
        .collect();
    session
        .print_job(&rows, HEAD, &PrintOptions::default())
        .await
        .unwrap();

    let printer = session.transport().printer();
    let expected: Vec<String> = std::iter::once("cmd=0x23 len=1".to_string())
        .chain(std::iter::once("cmd=0x21 len=1".to_string()))
        .chain(std::iter::once("cmd=0x01 len=9".to_string()))
        .chain(std::iter::once("cmd=0xa3 len=1".to_string()))
        .chain(std::iter::once("cmd=0x13 len=13".to_string()))
        .chain((0..rows.len()).map(|_| format!("cmd=0x85 len={}", 6 + stride(HEAD))))
        .chain(
            [
                "cmd=0xe3 len=1",
                // First poll returns the printer's idle state (page 0,
                // 100 %/100 %); only the second reports the completed page,
                // and PrintEnd must wait for it.
                "cmd=0xa3 len=1",
                "cmd=0xa3 len=1",
                "cmd=0xf3 len=1",
                "cmd=0xdc len=1",
                "cmd=0xc3 len=1",
            ]
            .into_iter()
            .map(str::to_string),
        )
        .collect();
    assert_eq!(printer.log, expected);

    assert_eq!(printer.page_rows, rows.len() as u16);
    assert_eq!(printer.page_cols, HEAD);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(printer.rows.get(&(index as u16)), Some(row), "row {index}");
    }
}

#[tokio::test]
async fn print_gray_job_releases_the_printer_like_the_bitmap_path() {
    let transport = MockTransport::new(MockPrinter::with_config(144, 500, 244));
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();
    session.transport_mut().printer_mut().log.clear();

    let levels = vec![15u8; 8 * 8];
    session
        .print_gray_job(&levels, 8, &PrintOptions::default())
        .await
        .unwrap();

    // Same tail as the bitmap job: Heartbeat then the GetPrinterFree query.
    let log = session.transport().printer().log.clone();
    assert!(
        log.windows(2)
            .any(|pair| pair == ["cmd=0xf3 len=1", "cmd=0xdc len=1"]),
        "gray job log: {log:?}"
    );
    assert_eq!(log.last().map(String::as_str), Some("cmd=0xc3 len=1"));
}

#[tokio::test]
async fn print_job_pads_odd_widths_to_whole_columns() {
    // 142-dot rows are 18 bytes; SetPageSize gets 144 columns.
    let transport = MockTransport::new(MockPrinter::with_config(144, 500, 244));
    let mut session = PrinterSession::with_config(transport, fast_config());
    let rows = vec![vec![0xFFu8; stride(142)]; 2];
    session
        .print_job(&rows, 142, &PrintOptions::default())
        .await
        .unwrap();
    let printer = session.transport().printer();
    assert_eq!(printer.page_cols, 144);
    assert_eq!(printer.page_rows, 2);
    assert_eq!(printer.rows.len(), 2);
}

#[tokio::test]
async fn printhead_width_comes_from_capabilities() {
    let transport = MockTransport::new(MockPrinter::with_config(200, 500, 244));
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();

    // Before the query the D11 Pro default is reported.
    assert_eq!(session.printhead_width(), 144);
    assert_eq!(session.query_printhead_width().await.unwrap(), 200);
    assert_eq!(session.printhead_width(), 200);
}

#[tokio::test]
async fn printhead_width_falls_back_when_the_field_is_missing() {
    let response = Frame::new(opcodes::PRINTER_CAPABILITIES_RESP, vec![0x0A, 0x01]).to_bytes();
    let mut session =
        PrinterSession::with_config(ScriptedTransport::new(vec![response]), fast_config());
    assert_eq!(session.query_printhead_width().await.unwrap(), 144);
    assert_eq!(session.printhead_width(), 144);
}

#[tokio::test]
async fn firmware_upgrade_streams_chunks_and_verifies_crc() {
    let printer = MockPrinter::new().with_identity(531, 4, 27);
    let transport = MockTransport::new(printer).with_chunk_size(7);
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();

    // 450 bytes -> three 200-byte chunks (last 50 bytes), fragmented reads.
    let image: Vec<u8> = (0..450u32).map(|i| (i * 31 + 7) as u8).collect();
    session.firmware_upgrade(&image, 4, 28).await.unwrap();

    let printer = session.transport().printer();
    assert_eq!(printer.firmware_version, Some((4, 28)));
    assert_eq!(printer.firmware_crc, Some(niimbot_protocol::crc32(&image)));
    assert_eq!(printer.firmware_chunks.len(), 3);
    assert_eq!(printer.firmware_chunks[&0].len(), 200);
    assert_eq!(printer.firmware_chunks[&1].len(), 200);
    assert_eq!(printer.firmware_chunks[&2].len(), 50);
    assert!(printer.firmware_crc_ok);
    assert!(printer.firmware_committed);
    assert_eq!(printer.firmware_data, image);
    assert_eq!(printer.software_version, Some((4, 28)));
}

#[tokio::test]
async fn printer_info_returns_the_crc_frame_fields() {
    let transport = MockTransport::new(MockPrinter::new().with_identity(531, 4, 27));
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();

    let model = session.printer_info(0x08).await.unwrap();
    assert_eq!(model.cmd, 0x48);
    assert_eq!(model.data, vec![0x02, 0x13]);
    assert!(model.crc32.is_none());

    let firmware = session.printer_info(0x09).await.unwrap();
    assert_eq!(firmware.cmd, 0x49);
    assert_eq!(firmware.data, vec![4, 27]);
}

#[tokio::test]
async fn firmware_rejection_stops_before_commit() {
    use niimbot_protocol::Frame;
    // Start response, then the printer immediately rejects via 0x9e [0].
    let responses = vec![
        Frame::new(opcodes::FIRMWARE_START_RESP, [0x01]).to_bytes(),
        Frame::firmware(opcodes::FIRMWARE_RESULT, 0, [0x00]).to_bytes(),
    ];
    let mut session =
        PrinterSession::with_config(ScriptedTransport::new(responses), fast_config());
    let err = session
        .firmware_upgrade(&[1, 2, 3], 4, 27)
        .await
        .unwrap_err();
    assert!(matches!(err, SessionError::FirmwareRejected));
}

#[tokio::test]
async fn request_retries_after_a_dropped_response() {
    let transport = MockTransport::new(MockPrinter::new());
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();

    // Drop the first STATUS_DATA response: the request times out and retries.
    session.transport_mut().drop_next_reads(1);
    let status = session.status().await.unwrap();
    assert_eq!(status.protocol_version.raw(), 302);

    let status_requests = session
        .transport()
        .printer()
        .log
        .iter()
        .filter(|entry| entry.starts_with("cmd=0xa5"))
        .count();
    assert_eq!(status_requests, 2, "one dropped attempt + one retry");
}

#[tokio::test]
async fn request_fails_after_retries_are_exhausted() {
    let transport = MockTransport::new(MockPrinter::new());
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();

    // Two drops, two attempts (retries = 1).
    session.transport_mut().drop_next_reads(2);
    let err = session.status().await.unwrap_err();
    assert!(
        matches!(
            err,
            SessionError::Timeout {
                cmd: 0xa5,
                attempts: 2
            }
        ),
        "unexpected error: {err:?}"
    );
}

/// Transport that replays canned reads and records writes.
struct ScriptedTransport {
    reads: VecDeque<Vec<u8>>,
    writes: Vec<Vec<u8>>,
}

impl ScriptedTransport {
    fn new(reads: Vec<Vec<u8>>) -> Self {
        Self {
            reads: reads.into(),
            writes: Vec::new(),
        }
    }
}

#[async_trait]
impl Transport for ScriptedTransport {
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        self.writes.push(data.to_vec());
        Ok(())
    }

    async fn read(&mut self) -> Result<Vec<u8>, TransportError> {
        match self.reads.pop_front() {
            Some(chunk) => Ok(chunk),
            // Nothing left: wait forever, like an idle BLE link.
            None => {
                std::future::pending::<()>().await;
                unreachable!()
            }
        }
    }
}

#[tokio::test]
async fn unsolicited_frames_go_to_the_event_queue() {
    let unsolicited = Frame::new(0xE0, vec![0x01]).to_bytes();
    let heartbeat = Frame::new(opcodes::HEARTBEAT_RESP[0], vec![0u8; 10]).to_bytes();
    let mut reads = unsolicited;
    reads.extend_from_slice(&heartbeat);

    let mut session =
        PrinterSession::with_config(ScriptedTransport::new(vec![reads]), fast_config());
    let response = session.heartbeat().await.unwrap();
    assert_eq!(response.cmd, opcodes::HEARTBEAT_RESP[0]);
    assert_eq!(response.data, vec![0u8; 10]);

    let events = session.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].cmd, 0xE0);
}

#[tokio::test]
async fn connect_rejection_is_reported() {
    let response = Frame::new(opcodes::CONNECT_RESP, vec![0x00]).to_bytes();
    let mut session =
        PrinterSession::with_config(ScriptedTransport::new(vec![response]), fast_config());
    let err = session.connect().await.unwrap_err();
    assert!(
        matches!(err, SessionError::ConnectRejected(0)),
        "unexpected error: {err:?}"
    );
    assert!(!session.is_connected());
}

#[tokio::test]
async fn one_way_commands_have_no_response_mapping() {
    let mut session = PrinterSession::new(MockTransport::default_printer());
    let err = session.request(opcodes::PRINT_ROW, &[]).await.unwrap_err();
    assert!(
        matches!(err, SessionError::NoResponseMapping(opcodes::PRINT_ROW)),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn row_width_is_validated_before_writing() {
    let mut session = PrinterSession::new(MockTransport::default_printer());
    let rows = vec![vec![0u8; STRIDE - 1]];
    let err = session
        .print_job(&rows, WIDTH, &PrintOptions::default())
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            SessionError::RowWidth {
                row: 0,
                expected: 8,
                got: 7
            }
        ),
        "unexpected error: {err:?}"
    );
    // Nothing was sent.
    assert!(session.transport().printer().log.is_empty());
}

#[tokio::test]
async fn print_status_is_parsed() {
    let mut session = PrinterSession::new(MockTransport::default_printer());
    session.connect().await.unwrap();
    let status = session.print_status().await.unwrap();
    assert_eq!(status.page, 0);
    assert_eq!(status.print_percent, 100);
    assert_eq!(status.feed_percent, 100);
    assert_eq!(status.error_code, 0);
}

#[tokio::test]
async fn session_works_with_a_boxed_transport() {
    // The trait is object-safe: transports can be chosen at run time.
    let boxed: Box<dyn Transport> = Box::new(MockTransport::default_printer());
    let mut session = PrinterSession::with_config(boxed, fast_config());
    session.connect().await.unwrap();
    assert!(session.is_connected());
}

/// Command log after connect, with one 4-row x 64-dot bitmap printed through
/// `profile`.
async fn print_with_profile(profile: &print_task::PrintTaskProfile) -> Vec<String> {
    let mut printer = MockPrinter::with_config(WIDTH, 500, 244);
    printer.page_index_notifications = profile.id == "D11_V1";
    printer.page_end_busy_responses = u8::from(profile.id == "B21_L2B");
    printer.print_end_busy_responses = u8::from(profile.id == "B21_V1");
    let transport = MockTransport::new(printer);
    let mut session = PrinterSession::with_config(transport, fast_config());
    session.connect().await.unwrap();
    session.transport_mut().printer_mut().log.clear();

    let rows: Vec<Vec<u8>> = (0..4)
        .map(|y| {
            (0..stride(WIDTH))
                .map(|x| ((x * 31 + y * 17) & 0xFF) as u8)
                .collect()
        })
        .collect();
    let options = PrintOptions::for_profile(profile);
    session
        .print_job_with_profile(&rows, WIDTH, &options, profile)
        .await
        .unwrap();
    let printer = session.transport().printer();
    assert_eq!(printer.page_rows, 4);
    assert_eq!(printer.page_cols, WIDTH);
    assert_eq!(printer.rows.len(), 4);
    printer.log.clone()
}

#[tokio::test]
async fn d11_v1_profile_uses_clear_page_start_quantity_and_page_index_event() {
    let log = print_with_profile(&print_task::D11_V1).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1", // SetDensity
        "cmd=0x23 len=1", // SetLabelType
        "cmd=0x01 len=1", // PrintStart 1 byte
        "cmd=0x20 len=1", // PrintClear
        "cmd=0x03 len=1", // PageStart
        "cmd=0x13 len=2", // SetPageSize 2 bytes
        "cmd=0x15 len=2", // PrintQuantity
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(["cmd=0xe3 len=1", "cmd=0xf3 len=1"].map(str::to_string))
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn d110_profile_uses_clear_page_start_quantity_and_status_poll() {
    let log = print_with_profile(&print_task::D110).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1",
        "cmd=0x23 len=1",
        "cmd=0x01 len=1",
        "cmd=0x20 len=1",
        "cmd=0x03 len=1",
        "cmd=0x13 len=4",
        "cmd=0x15 len=2",
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(
        [
            "cmd=0xe3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xf3 len=1",
        ]
        .map(str::to_string),
    )
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn b21_v1_profile_polls_print_end_until_finished() {
    let log = print_with_profile(&print_task::B21_V1).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1",
        "cmd=0x23 len=1",
        "cmd=0x01 len=1",
        "cmd=0x03 len=1",
        "cmd=0x13 len=4",
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(
        [
            "cmd=0xe3 len=1",
            // First PrintEnd answers 0x00 (still printing), the second 0x01.
            "cmd=0xf3 len=1",
            "cmd=0xf3 len=1",
        ]
        .map(str::to_string),
    )
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn b21_l2b_profile_polls_page_end_response_until_finished() {
    let log = print_with_profile(&print_task::B21_L2B).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1",
        "cmd=0x23 len=1",
        "cmd=0x01 len=1",
        "cmd=0x03 len=1",
        "cmd=0x13 len=4",
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(
        [
            // First PageEnd answers 0x00 (still printing), the second 0x01.
            "cmd=0xe3 len=1",
            "cmd=0xe3 len=1",
            "cmd=0xf3 len=1",
        ]
        .map(str::to_string),
    )
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn h1s_profile_uses_two_byte_start_and_nine_byte_page_size() {
    let log = print_with_profile(&print_task::H1S).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1",
        "cmd=0x23 len=1",
        "cmd=0x01 len=2",
        "cmd=0x03 len=1",
        "cmd=0x13 len=9",
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(
        [
            "cmd=0xe3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xf3 len=1",
        ]
        .map(str::to_string),
    )
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn b1_profile_uses_seven_byte_start_and_six_byte_page_size() {
    let log = print_with_profile(&print_task::B1).await;
    let expected: Vec<String> = [
        "cmd=0x21 len=1",
        "cmd=0x23 len=1",
        "cmd=0x01 len=7",
        "cmd=0x03 len=1",
        "cmd=0x13 len=6",
    ]
    .into_iter()
    .map(str::to_string)
    .chain((0..4).map(|_| format!("cmd=0x85 len={}", 6 + stride(WIDTH))))
    .chain(
        [
            "cmd=0xe3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xa3 len=1",
            "cmd=0xf3 len=1",
        ]
        .map(str::to_string),
    )
    .collect();
    assert_eq!(log, expected);
}

#[tokio::test]
async fn rfid_info_times_and_sound_settings_roundtrip() {
    let transport = MockTransport::new(MockPrinter::new());
    let mut session = PrinterSession::with_config(transport, fast_config());
    assert_eq!(session.connect().await.unwrap(), ConnectResult::ConnectedV3);

    // RfidInfo 0x1A -> 0x1B: D11 Pro 4.28 sample (39 bytes).
    let info = session.rfid_info().await.unwrap();
    assert_eq!(info.uuid, [0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80]);
    assert_eq!(info.barcode, "08152233");
    assert_eq!(info.serial, "PC0IB17312001558");
    assert_eq!(info.limit, 186);
    assert_eq!(info.used, 54);
    assert_eq!(info.label_type, 1);

    // RfidSuccessTimes 0x54 -> 0x64 (two u16 BE counters).
    session.transport_mut().printer_mut().rfid_success_times = (0x31, 0x31);
    let (a, b) = session.rfid_success_times().await.unwrap();
    assert_eq!((a, b), (0x31, 0x31));

    // SoundSettings 0x58: get/set for BT (target 1) and power (target 2).
    assert!(session.sound_setting(1).await.unwrap());
    session.set_sound_setting(1, false).await.unwrap();
    assert!(!session.sound_setting(1).await.unwrap());
    assert!(session.sound_setting(2).await.unwrap());
    session.set_sound_setting(2, false).await.unwrap();
    assert!(!session.sound_setting(2).await.unwrap());
}

#[tokio::test]
async fn pause_resume_cancel_autoshutdown_and_reset_roundtrip() {
    let transport = MockTransport::new(MockPrinter::new());
    let mut session = PrinterSession::with_config(transport, fast_config());
    assert_eq!(session.connect().await.unwrap(), ConnectResult::ConnectedV3);

    // 0x27 -> 0x37 [01] for 1..4, [00] rejected otherwise.
    session.set_auto_shutdown_time(2).await.unwrap();
    assert_eq!(session.transport().printer().auto_shutdown_time, 2);
    assert!(matches!(
        session.set_auto_shutdown_time(9).await,
        Err(SessionError::PrinterRejected {
            cmd: opcodes::SET_AUTO_SHUTDOWN_TIME,
            code: 0
        })
    ));
    // Readback via PrinterInfo 0x07 -> 0x47.
    let frame = session.printer_info(0x07).await.unwrap();
    assert_eq!(frame.data, vec![2]);

    // 0xA6 pause / resume -> 0xB6 [01].
    session.pause().await.unwrap();
    assert!(session.transport().printer().paused);
    session.resume().await.unwrap();
    assert!(!session.transport().printer().paused);

    // 0xDA CancelPrint: idle -> 0xD0 [01] (true); job in progress -> [00] (false).
    assert!(session.cancel_print().await.unwrap());
    session.request(opcodes::PRINT_START, &[0x01]).await.unwrap();
    assert!(!session.cancel_print().await.unwrap());
    session.request(opcodes::PRINT_END, &[0x01]).await.unwrap();
    assert!(session.cancel_print().await.unwrap());

    // 0x28 PrinterReset -> 0x38 [01]; the mock restores the default 3.
    session.printer_reset().await.unwrap();
    assert_eq!(session.transport().printer().auto_shutdown_time, 3);
}
