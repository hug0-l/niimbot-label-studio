//! The six self-test vectors from `analysis/niimbot_frame.py::selftest()`,
//! plus streaming reassembly tests.
//!
//! Vector numbering follows the order in the Python `selftest()`:
//! 1. simple request (RfidInfo), 2. simple response (In_SetDensity),
//! 3. Connect with `0x03` prefix, 4. 16-bit grayscale row, 5. round-trip build,
//! 6. firmware CRC32 frame.

use niimbot_protocol::{
    bcc, build_firmware, crc32, parse_firmware, parse_one, Frame, ParseError, Reassembler,
};

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex string");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn vector_1_simple_request_rfid_info() {
    // Publicly documented simple request: 55 55 1a 01 01 1a aa aa
    let raw = hex("55551a01011aaaaa");
    let (f, rest) = parse_one(&raw).unwrap();
    assert_eq!(f.cmd, 0x1A);
    assert_eq!(f.data, vec![0x01]);
    assert_eq!(f.bcc, 0x1A);
    assert!(!f.len16);
    assert!(f.prefix.is_empty());
    assert!(rest.is_empty());
}

#[test]
fn vector_2_simple_response_set_density() {
    // Publicly documented simple response: 55 55 31 01 01 31 aa aa
    let raw = hex("555531010131aaaa");
    let (f, rest) = parse_one(&raw).unwrap();
    assert_eq!(f.cmd, 0x31);
    assert_eq!(f.data, vec![0x01]);
    assert_eq!(f.bcc, 0x31);
    assert!(rest.is_empty());
}

#[test]
fn vector_3_connect_with_prefix() {
    // Connect with 0x03 prefix: 03 55 55 c1 01 01 c1 aa aa
    let raw = hex("035555c10101c1aaaa");
    let (f, rest) = parse_one(&raw).unwrap();
    assert_eq!(f.prefix, vec![0x03]);
    assert_eq!(f.cmd, 0xC1);
    assert_eq!(f.data, vec![0x01]);
    assert_eq!(f.bcc, 0xC1);
    assert!(rest.is_empty());
}

#[test]
fn vector_4_gray_row_16bit_length() {
    // 16-bit length grayscale row from public docs:
    // 55 55 8d 00 09 86 01 02 01 00 12 34 56 78 08 aa aa
    let raw = hex("55558d000986010201001234567808aaaa");
    let (f, rest) = parse_one(&raw).unwrap();
    assert!(f.len16);
    assert_eq!(f.cmd, 0x8D);
    assert_eq!(f.data, hex("860102010012345678"));
    assert_eq!(f.bcc, 0x08);
    assert!(rest.is_empty());
}

#[test]
fn vector_5_round_trip_build() {
    for (cmd, data, len16) in [
        (0x1A, vec![0x01], false),
        (0x8D, hex("860102010012345678"), true),
    ] {
        let raw = Frame::new(cmd, data.clone()).with_len16(len16).to_bytes();
        let (g, rest) = parse_one(&raw).unwrap();
        assert_eq!(g.cmd, cmd);
        assert_eq!(g.data, data);
        assert_eq!(g.len16, len16);
        assert!(rest.is_empty());
    }
}

#[test]
fn vector_6_firmware_crc32_round_trip() {
    let body = {
        let mut v = vec![0x9B];
        v.extend_from_slice(&7u16.to_be_bytes());
        v.push(3);
        v.extend_from_slice(b"abc");
        v
    };
    // Same values as the Python reference: binascii.crc32(body) = 0x1a531696.
    assert_eq!(crc32(&body), 0x1a53_1696);

    let raw = build_firmware(0x9B, 7, b"abc");
    assert_eq!(
        raw,
        [hex("5555"), body.clone(), hex("1a531696"), hex("aaaa")].concat()
    );

    let (r, rest) = parse_firmware(&raw).unwrap();
    assert_eq!(r.cmd, 0x9B);
    assert_eq!(r.index, 7);
    assert_eq!(r.data, b"abc");
    assert_eq!(r.crc32, 0x1a53_1696);
    assert!(rest.is_empty());
}

#[test]
fn bcc_is_xor_of_body() {
    assert_eq!(bcc(&[0x1A, 0x01, 0x01]), 0x1A);
    assert_eq!(bcc(&[0xC1, 0x01, 0x01]), 0xC1);
    assert_eq!(bcc(&[]), 0);
}

#[test]
fn parse_rejects_bad_tail_and_checksum() {
    // Bad BCC: both interpretations are complete and invalid -> error.
    assert_eq!(
        parse_one(&hex("55558d000986010201001234567809aaaa")),
        Err(ParseError::ChecksumMismatch)
    );
    // Bad tail on a simple frame (the 16-bit interpretation is incomplete,
    // so the one-shot parser reports a checksum mismatch like Python).
    assert_eq!(
        parse_one(&hex("55551a01011aabaa")),
        Err(ParseError::ChecksumMismatch)
    );
    assert_eq!(parse_one(&[]), Err(ParseError::NoHeader));
    assert_eq!(parse_one(&hex("5555")), Err(ParseError::ShortFrame));
}

#[test]
fn reassembler_byte_by_byte() {
    let raw = hex("035555c10101c1aaaa");
    let mut r = Reassembler::new();
    let mut frames = Vec::new();
    for b in &raw {
        frames.extend(r.push(&[*b]));
    }
    assert_eq!(frames.len(), 1);
    let f = frames[0].as_ref().unwrap();
    assert_eq!(f.cmd, 0xC1);
    assert_eq!(f.prefix, vec![0x03]);
    assert!(r.buffered().is_empty());
}

#[test]
fn reassembler_multiple_frames_in_one_chunk() {
    let raw = [
        hex("55551a01011aaaaa"),
        hex("555531010131aaaa"),
        hex("55558d000986010201001234567808aaaa"),
    ]
    .concat();
    let mut r = Reassembler::new();
    let frames = r.push(&raw);
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].as_ref().unwrap().cmd, 0x1A);
    assert_eq!(frames[1].as_ref().unwrap().cmd, 0x31);
    let gray = frames[2].as_ref().unwrap();
    assert_eq!(gray.cmd, 0x8D);
    assert!(gray.len16);
    assert_eq!(gray.data, hex("860102010012345678"));
    assert!(r.buffered().is_empty());
}

#[test]
fn reassembler_waits_for_split_16bit_frame() {
    // The first 7 bytes form a complete but invalid 8-bit frame; the 16-bit
    // frame needs 17 bytes. The reassembler must buffer, not error.
    let raw = hex("55558d000986010201001234567808aaaa");
    let mut r = Reassembler::new();
    assert!(r.push(&raw[..7]).is_empty());
    assert_eq!(r.buffered(), &raw[..7]);
    let frames = r.push(&raw[7..]);
    assert_eq!(frames.len(), 1);
    let f = frames[0].as_ref().unwrap();
    assert!(f.len16);
    assert_eq!(f.data, hex("860102010012345678"));
}

#[test]
fn reassembler_reports_bad_checksum_and_recovers() {
    let mut r = Reassembler::new();
    let events = r.push(&hex("55558d000986010201001234567809aaaa"));
    assert_eq!(events, vec![Err(ParseError::ChecksumMismatch)]);
    assert!(r.buffered().is_empty());

    // A following valid frame parses normally.
    let events = r.push(&hex("55551a01011aaaaa"));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].as_ref().unwrap().cmd, 0x1A);
}

#[test]
fn reassembler_keeps_bounded_prefix_and_partial_header() {
    let mut r = Reassembler::new();
    assert!(r.push(&[0x00, 0x11]).is_empty());
    assert_eq!(r.buffered(), &[0x00, 0x11], "short prefix kept");
    assert!(r.push(&[0x55]).is_empty());
    assert_eq!(r.buffered(), &[0x00, 0x11, 0x55], "partial header kept");
    let events = r.push(&hex("551a01011aaaaa"));
    assert_eq!(events.len(), 1);
    let f = events[0].as_ref().unwrap();
    assert_eq!(f.cmd, 0x1A);
    assert_eq!(f.prefix, vec![0x00, 0x11]);

    // Long garbage is bounded to the prefix window.
    let mut r = Reassembler::new();
    assert!(r.push(&vec![0x00; 1000]).is_empty());
    assert_eq!(r.buffered().len(), 8);
}
