//! End-to-end protocol tests against the virtual printer.
//!
//! The bitmap round-trip mirrors `lab/mock_printer.py::selftest`: encode a
//! small 64x16 bitmap with the row builders, stream every frame byte by byte
//! through the mock (exercising reassembly), and reconstruct the bitmap from
//! the printer's row store.

use niimbot_mock::MockPrinter;
use niimbot_protocol::{
    opcodes,
    payload::{
        empty_row_payload, page_size_payload, print_start_payload, row_payload, CountMode,
    },
    parse_one, Frame,
};

const WIDTH: usize = 64;
const HEIGHT: usize = 16;
const STRIDE: usize = WIDTH / 8;

/// Deterministic 1-bit test bitmap: packed rows, MSB first, 1 = black dot.
fn test_bitmap() -> Vec<Vec<u8>> {
    (0..HEIGHT)
        .map(|y| {
            (0..STRIDE)
                .map(|x| ((x * 37 + y * 11 + 3) & 0xFF) as u8)
                .collect()
        })
        .collect()
}

/// Feed one frame byte by byte and return all response bytes.
fn feed_byte_by_byte(mp: &mut MockPrinter, raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for b in raw {
        out.extend_from_slice(&mp.feed(&[*b]));
    }
    out
}

/// Parse every frame in a concatenated response buffer.
fn parse_all(mut raw: &[u8]) -> Vec<Frame> {
    let mut out = Vec::new();
    while !raw.is_empty() {
        let (f, rest) = parse_one(raw).expect("valid response frame");
        out.push(f);
        raw = rest;
    }
    out
}

#[test]
fn connect_and_status_responses() {
    let mut mp = MockPrinter::new();

    let raw = feed_byte_by_byte(
        &mut mp,
        &Frame::new(opcodes::CONNECT, [0x01])
            .with_prefix([0x03])
            .to_bytes(),
    );
    assert!(mp.connected);
    let responses = parse_all(&raw);
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0].cmd, opcodes::CONNECT_RESP);
    assert_eq!(responses[0].data, vec![0x03]);

    let raw = feed_byte_by_byte(&mut mp, &Frame::new(opcodes::STATUS_DATA, [0x01]).to_bytes());
    let responses = parse_all(&raw);
    assert_eq!(responses.len(), 1);
    let d = &responses[0].data;
    assert_eq!(responses[0].cmd, opcodes::STATUS_DATA_RESP);
    assert_eq!(d.len(), 15);
    assert_eq!(u16::from_be_bytes([d[0], d[1]]), 0x0100);
    assert_eq!(u16::from_be_bytes([d[2], d[3]]), 0x01F4);
    assert_eq!(d[4], 5);
    assert_eq!(u16::from_be_bytes([d[6], d[7]]), 244);
    // protocol_version_raw = 302 -> 3.2
    assert_eq!((d[11], d[12]), (3, 2));
}

#[test]
fn bitmap_roundtrip_64x16() {
    let rows = test_bitmap();
    let mut mp = MockPrinter::with_config(WIDTH as u16, 302, 244);

    let mut frames = vec![
        Frame::new(opcodes::CONNECT, [0x01])
            .with_prefix([0x03])
            .to_bytes(),
        Frame::new(opcodes::STATUS_DATA, [0x01]).to_bytes(),
        Frame::new(
            opcodes::PRINT_START,
            print_start_payload(7, 1, 0, 0).unwrap(),
        )
        .to_bytes(),
        Frame::new(opcodes::PAGE_START, Vec::new()).to_bytes(),
        Frame::new(
            opcodes::SET_PAGE_SIZE,
            page_size_payload(4, HEIGHT as u16, WIDTH as u16, 1).unwrap(),
        )
        .to_bytes(),
    ];
    for (i, row) in rows.iter().enumerate() {
        frames.push(
            Frame::new(
                opcodes::PRINT_ROW,
                row_payload(i as u16, row, 1, CountMode::Zero),
            )
            .to_bytes(),
        );
    }
    frames.push(Frame::new(opcodes::PAGE_END, Vec::new()).to_bytes());
    frames.push(Frame::new(opcodes::PRINT_END, Vec::new()).to_bytes());

    let mut responses = Vec::new();
    for raw in &frames {
        responses.extend_from_slice(&feed_byte_by_byte(&mut mp, raw));
    }

    // Printer state.
    assert!(mp.connected);
    assert!(mp.print_started);
    assert_eq!(mp.page_rows, HEIGHT as u16);
    assert_eq!(mp.page_cols, WIDTH as u16);
    assert_eq!(mp.rows.len(), HEIGHT);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(&mp.rows[&(i as u16)], row, "row {i} mismatch");
    }

    // Reconstruct the bitmap from the mock's row store.
    let mut reconstructed = Vec::with_capacity(WIDTH / 8 * HEIGHT);
    for i in 0..HEIGHT as u16 {
        reconstructed.extend_from_slice(&mp.rows[&i]);
    }
    assert_eq!(reconstructed, rows.concat());

    // One response per acknowledged command: connect, status, print start,
    // page start, set page size, page end, print end.
    let cmds: Vec<u8> = parse_all(&responses).iter().map(|f| f.cmd).collect();
    assert_eq!(
        cmds,
        vec![
            opcodes::CONNECT_RESP,
            opcodes::STATUS_DATA_RESP,
            opcodes::PRINT_START_RESP,
            opcodes::PAGE_START_RESP,
            opcodes::SET_PAGE_SIZE_RESP,
            opcodes::PAGE_END_RESP,
            opcodes::PRINT_END_RESP,
        ]
    );
}

#[test]
fn empty_rows_expand_to_blank_rows() {
    let mut mp = MockPrinter::with_config(WIDTH as u16, 302, 244);
    feed_byte_by_byte(
        &mut mp,
        &Frame::new(
            opcodes::SET_PAGE_SIZE,
            page_size_payload(4, HEIGHT as u16, WIDTH as u16, 1).unwrap(),
        )
        .to_bytes(),
    );

    let raw = feed_byte_by_byte(
        &mut mp,
        &Frame::new(opcodes::PRINT_ROW_EMPTY, empty_row_payload(3, 4)).to_bytes(),
    );
    assert!(raw.is_empty(), "empty rows are one-way");
    for i in 3..7u16 {
        assert_eq!(mp.rows[&i], vec![0u8; STRIDE]);
    }
    assert_eq!(mp.rows.len(), 4);
}

#[test]
fn verified_page_size_13_and_one_way_status() {
    let mut mp = MockPrinter::with_config(144, 500, 244);

    // 9-byte PrintStart, then the mid-job PrintStatus probe gets no answer.
    let raw = mp.feed(
        &Frame::new(
            opcodes::PRINT_START,
            print_start_payload(9, 1, 0, 0).unwrap(),
        )
        .to_bytes(),
    );
    assert_eq!(parse_all(&raw)[0].cmd, opcodes::PRINT_START_RESP);
    assert!(
        mp.feed(&Frame::new(opcodes::PRINT_STATUS, [0x01]).to_bytes())
            .is_empty(),
        "the pre-page status probe is one-way"
    );

    // 13-byte SetPageSize: rows and cols are the first four bytes.
    let raw = mp.feed(
        &Frame::new(
            opcodes::SET_PAGE_SIZE,
            page_size_payload(13, 40, 144, 1).unwrap(),
        )
        .to_bytes(),
    );
    assert_eq!(parse_all(&raw)[0].cmd, opcodes::SET_PAGE_SIZE_RESP);
    assert_eq!((mp.page_rows, mp.page_cols), (40, 144));

    // A row and PageEnd, then the status poll is answered.
    let row = [0xFFu8; 18];
    mp.feed(
        &Frame::new(
            opcodes::PRINT_ROW,
            row_payload(0, &row, 1, CountMode::Split),
        )
        .to_bytes(),
    );
    let raw = mp.feed(&Frame::new(opcodes::PAGE_END, [0x01]).to_bytes());
    assert_eq!(parse_all(&raw)[0].cmd, opcodes::PAGE_END_RESP);
    let raw = mp.feed(&Frame::new(opcodes::PRINT_STATUS, [0x01]).to_bytes());
    let responses = parse_all(&raw);
    assert_eq!(responses[0].cmd, opcodes::PRINT_STATUS_RESP);
    assert_eq!(&responses[0].data[2..4], &[100, 100]);
}

#[test]
fn print_status_and_heartbeat() {
    let mut mp = MockPrinter::new();

    let responses = parse_all(&mp.feed(&Frame::new(opcodes::PRINT_STATUS, Vec::new()).to_bytes()));
    assert_eq!(responses[0].cmd, opcodes::PRINT_STATUS_RESP);
    assert_eq!(responses[0].data, vec![0, 0, 100, 100]);

    let responses = parse_all(&mp.feed(&Frame::new(opcodes::HEARTBEAT, Vec::new()).to_bytes()));
    assert_eq!(responses[0].cmd, opcodes::HEARTBEAT_RESP[0]);
    assert_eq!(responses[0].data, vec![0u8; 10]);
}

#[test]
fn printer_info_response_uses_key_as_opcode() {
    let mut mp = MockPrinter::new();
    let responses = parse_all(&mp.feed(&Frame::new(opcodes::PRINTER_INFO, [0x08]).to_bytes()));
    assert_eq!(responses[0].cmd, 0x48);
    assert_eq!(responses[0].data, vec![0x08, 0x00]);
}
