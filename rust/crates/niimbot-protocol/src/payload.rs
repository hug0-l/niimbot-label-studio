//! Payload builders for the print flow.
//!
//! Port of the helpers in `lab/niimbot_lab.py`:
//!
//! * [`print_start_payload`] - 1/2/7/9-byte PrintStart variants,
//! * [`page_size_payload`] - 2/4/6/13-byte SetPageSize variants,
//! * [`pack_row_msb`] - MSB-first dot row packing with byte-aligned padding,
//! * [`count_segment`] - the three black-dot counters carried by row commands,
//! * [`row_payload`] / [`empty_row_payload`] - `0x85` / `0x84` row payloads,
//! * [`tlv_field`] - TLV lookup for GetPrinterCapabilities responses.

use std::fmt;

use crate::frame::Frame;
use crate::opcodes;

/// How the row counters are computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountMode {
    /// Always `00 00 00` (the printer counts by itself).
    Zero,
    /// `00 lo hi` of the total black-dot count.
    Total,
    /// Three equal chunks, each count capped at 255.
    Split,
}

/// Errors from payload builders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadError {
    /// PrintStart has no such payload variant.
    UnsupportedPrintStartVariant(u8),
    /// SetPageSize has no such payload variant.
    UnsupportedPageSizeVariant(u8),
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::UnsupportedPrintStartVariant(v) => {
                write!(f, "unsupported PrintStart variant {v}")
            }
            PayloadError::UnsupportedPageSizeVariant(v) => {
                write!(f, "unsupported SetPageSize variant {v}")
            }
        }
    }
}

impl std::error::Error for PayloadError {}

/// PrintStart payload.
///
/// | variant | bytes | layout |
/// |---|---|---|
/// | 1 | 1 | `01` |
/// | 2 | 2 | `pages:u16` |
/// | 7 | 7 | `pages:u16 00 00 00 00 color` |
/// | 9 | 9 | `pages:u16 00 00 00 00 color speed 00` |
pub fn print_start_payload(
    variant: u8,
    pages: u16,
    color: u8,
    speed: u8,
) -> Result<Vec<u8>, PayloadError> {
    Ok(match variant {
        1 => vec![0x01],
        2 => pages.to_be_bytes().to_vec(),
        7 => {
            let mut v = pages.to_be_bytes().to_vec();
            v.extend_from_slice(&[0, 0, 0, 0, color]);
            v
        }
        9 => {
            let mut v = pages.to_be_bytes().to_vec();
            v.extend_from_slice(&[0, 0, 0, 0, color, speed, 0]);
            v
        }
        other => return Err(PayloadError::UnsupportedPrintStartVariant(other)),
    })
}

/// Extra fields of the 13-byte SetPageSize payload.
///
/// The D110M_V4 print task sends
/// `rows:u16 cols:u16 copies:u16 cut_height:u16 cut_type:u8 0x00 send_all:u8 part_height:u16`.
/// All fields default to zero, which is what the verified D11 Pro job used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageSizeExtras {
    /// Cutter height (0 when the model has no cutter).
    pub cut_height: u16,
    /// Cutter type.
    pub cut_type: u8,
    /// Send-all flag (0 = stream the rows).
    pub send_all: u8,
    /// Partial page height.
    pub part_height: u16,
}

/// 13-byte SetPageSize payload.
///
/// `rows | cols | copies | cut_height | cut_type | 00 | send_all | part_height`
pub fn page_size_payload_13(rows: u16, cols: u16, copies: u16, extras: PageSizeExtras) -> Vec<u8> {
    let mut v = Vec::with_capacity(13);
    v.extend_from_slice(&rows.to_be_bytes());
    v.extend_from_slice(&cols.to_be_bytes());
    v.extend_from_slice(&copies.to_be_bytes());
    v.extend_from_slice(&extras.cut_height.to_be_bytes());
    v.push(extras.cut_type);
    v.push(0x00);
    v.push(extras.send_all);
    v.extend_from_slice(&extras.part_height.to_be_bytes());
    v
}

/// SetPageSize payload.
///
/// | variant | bytes | layout |
/// |---|---|---|
/// | 2 | 2 | `rows:u16` |
/// | 4 | 4 | `rows:u16 cols:u16` |
/// | 6 | 6 | `rows:u16 cols:u16 copies:u16` |
/// | 9 | 9 | `rows:u16 cols:u16 copies:u16 0000 00` (H1S task; last 3 bytes zero) |
/// | 13 | 13 | `rows:u16 cols:u16 copies:u16 cut_height:u16 cut_type:u8 00 send_all:u8 part_height:u16` |
///
/// Variant 13 uses zero for the cutter/send-all fields; call
/// [`page_size_payload_13`] to set them.
pub fn page_size_payload(
    variant: u8,
    rows: u16,
    cols: u16,
    copies: u16,
) -> Result<Vec<u8>, PayloadError> {
    Ok(match variant {
        2 => rows.to_be_bytes().to_vec(),
        4 => {
            let mut v = rows.to_be_bytes().to_vec();
            v.extend_from_slice(&cols.to_be_bytes());
            v
        }
        6 => {
            let mut v = rows.to_be_bytes().to_vec();
            v.extend_from_slice(&cols.to_be_bytes());
            v.extend_from_slice(&copies.to_be_bytes());
            v
        }
        9 => {
            // H1S task: rows, cols, copies, then 2 unknown size bytes + 1 zero.
            let mut v = rows.to_be_bytes().to_vec();
            v.extend_from_slice(&cols.to_be_bytes());
            v.extend_from_slice(&copies.to_be_bytes());
            v.extend_from_slice(&[0x00, 0x00, 0x00]);
            v
        }
        13 => page_size_payload_13(rows, cols, copies, PageSizeExtras::default()),
        other => return Err(PayloadError::UnsupportedPageSizeVariant(other)),
    })
}

/// Pack one row of dots into bytes, MSB first (`1` = black).
///
/// `dots` holds one entry per column (any non-zero value is a black dot);
/// `cols` is the row width in dots. The result is exactly `ceil(cols / 8)`
/// bytes: the printer reads whole bytes, so columns past `cols` up to the next
/// multiple of 8 are zero padding.
pub fn pack_row_msb(dots: &[u8], cols: usize) -> Vec<u8> {
    let mut out = vec![0u8; cols.div_ceil(8)];
    for (i, &dot) in dots.iter().take(cols).enumerate() {
        if dot != 0 {
            out[i / 8] |= 0x80 >> (i % 8);
        }
    }
    out
}

/// First value of TLV field `tag` in a GetPrinterCapabilities payload.
///
/// The payload is a sequence of `tag:u8 len:u8 value[len]` blocks. Truncated
/// blocks end the walk and yield `None` rather than an error.
pub fn tlv_field(data: &[u8], tag: u8) -> Option<&[u8]> {
    let mut rest = data;
    while let [field, len, ..] = *rest {
        let len = len as usize;
        let value = rest.get(2..2 + len)?;
        if field == tag {
            return Some(value);
        }
        rest = rest.get(2 + len..)?;
    }
    None
}

/// Capability field ID of the printhead width (u16, dots).
pub const CAPABILITY_PRINTHEAD_WIDTH: u8 = 0x0A;

/// Capability field ID of the 16-level grayscale buffer (u16, max lines).
pub const CAPABILITY_SIXTEEN_GRAY_MAX_BUFFER: u8 = 0x20;

/// Printhead width from a GetPrinterCapabilities TLV payload.
///
/// Reads field `0x0a` as a big-endian u16; a one-byte value is accepted too.
pub fn printhead_width_from_capabilities(data: &[u8]) -> Option<u16> {
    match tlv_field(data, CAPABILITY_PRINTHEAD_WIDTH)? {
        [hi, lo, ..] => Some(u16::from_be_bytes([*hi, *lo])),
        [only] => Some(u16::from(*only)),
        _ => None,
    }
}

/// Whether a GetPrinterCapabilities TLV payload advertises 16-level grayscale
/// printing: field `0x20` (SixteenGrayMaxBuffer) present and non-zero.
///
/// The D11 Pro reports `05 b3` (1459) here and PrintColor `0x0f`.
pub fn gray_supported_from_capabilities(data: &[u8]) -> bool {
    match tlv_field(data, CAPABILITY_SIXTEEN_GRAY_MAX_BUFFER) {
        Some([hi, lo, ..]) => u16::from_be_bytes([*hi, *lo]) > 0,
        Some([only]) => *only > 0,
        _ => false,
    }
}

/// One 12-byte PrintingHistory (`0x62`) record.
///
/// Layout verified on the D11 Pro: `uuid[8] | capacity:u16 BE | used:u16 BE`
/// (capacity/used use the same units as RfidInfo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRecord {
    /// Paper RFID UUID (8 bytes, same as RfidInfo's UUID).
    pub uuid: [u8; 8],
    /// Roll capacity.
    pub capacity: u16,
    /// Consumed labels.
    pub used: u16,
}

/// Parse a PrintingHistory (`0x62`) payload into its 12-byte records.
///
/// Trailing bytes that do not form a whole record are ignored.
pub fn parse_history_records(data: &[u8]) -> Vec<HistoryRecord> {
    data.chunks_exact(12)
        .map(|record| HistoryRecord {
            uuid: [
                record[0], record[1], record[2], record[3], record[4], record[5], record[6], record[7],
            ],
            capacity: u16::from_be_bytes([record[8], record[9]]),
            used: u16::from_be_bytes([record[10], record[11]]),
        })
        .collect()
}

/// One RfidInfo (`0x1B`) reply from the D11 Pro 4.28.
///
/// Layout verified on hardware (39 bytes):
/// `uuid[8] | barcode_len:u8, barcode ASCII | serial_len:u8, serial ASCII |
/// capacity:u16 BE | used:u16 BE | label_type:u8`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RfidInfo {
    /// Tag UUID (8 bytes, reversed ISO14443A UID).
    pub uuid: [u8; 8],
    /// Roll barcode printed on the tag.
    pub barcode: String,
    /// Roll serial number.
    pub serial: String,
    /// Label capacity of the roll.
    pub limit: u16,
    /// Labels used so far.
    pub used: u16,
    /// Label type byte (`01` = gap roll on the D11 Pro).
    pub label_type: u8,
}

/// Parse an RfidInfo (`0x1B`) payload; `None` when it is truncated or malformed.
pub fn parse_rfid_info(data: &[u8]) -> Option<RfidInfo> {
    if data.len() < 10 {
        return None;
    }
    let mut uuid = [0u8; 8];
    uuid.copy_from_slice(&data[..8]);
    let mut pos = 8usize;
    let barcode_len = *data.get(pos)? as usize;
    pos += 1;
    if data.len() < pos + barcode_len + 1 {
        return None;
    }
    let barcode = String::from_utf8_lossy(&data[pos..pos + barcode_len]).into_owned();
    pos += barcode_len;
    let serial_len = *data.get(pos)? as usize;
    pos += 1;
    if data.len() < pos + serial_len + 5 {
        return None;
    }
    let serial = String::from_utf8_lossy(&data[pos..pos + serial_len]).into_owned();
    pos += serial_len;
    let limit = u16::from_be_bytes([data[pos], data[pos + 1]]);
    let used = u16::from_be_bytes([data[pos + 2], data[pos + 3]]);
    let label_type = data[pos + 4];
    Some(RfidInfo {
        uuid,
        barcode,
        serial,
        limit,
        used,
        label_type,
    })
}

/// Parse an RfidSuccessTimes (`0x64`) payload: two equal u16 BE counters.
pub fn parse_rfid_success_times(data: &[u8]) -> Option<(u16, u16)> {
    if data.len() < 4 {
        return None;
    }
    Some((
        u16::from_be_bytes([data[0], data[1]]),
        u16::from_be_bytes([data[2], data[3]]),
    ))
}

/// SoundSettings (`0x68`) reply data: `[mode, target, value]`.
///
/// `mode` 1 = set (value is always `01` on success), 2 = get (value is the
/// stored flag); `target` 1 = BT sound, 2 = power sound; `value` 0/1.
pub fn parse_sound_settings(data: &[u8]) -> Option<(u8, u8, u8)> {
    match data {
        [mode, target, value, ..] => Some((*mode, *target, *value)),
        _ => None,
    }
}

/// Three black-dot counters for one row of packed pixels (MSB first, 1 = dot).
pub fn count_segment(pixels: &[u8], mode: CountMode) -> [u8; 3] {
    let total: usize = pixels.iter().map(|b| b.count_ones() as usize).sum();
    match mode {
        CountMode::Zero => [0, 0, 0],
        CountMode::Total => [0, total as u8, (total >> 8) as u8],
        CountMode::Split => {
            let n = std::cmp::max(1, pixels.len() / 3);
            let chunks = [
                pixels.get(..n),
                pixels.get(n..2 * n),
                pixels.get(2 * n..),
            ];
            let mut out = [0u8; 3];
            for (i, chunk) in chunks.into_iter().enumerate() {
                let ones: usize = chunk
                    .unwrap_or(&[])
                    .iter()
                    .map(|b| b.count_ones() as usize)
                    .sum();
                out[i] = ones.min(255) as u8;
            }
            out
        }
    }
}

/// `0x85` row payload: `row:u16 | counts[3] | repeat:u8 | pixels`.
pub fn row_payload(row_idx: u16, pixels: &[u8], repeat: u8, mode: CountMode) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + pixels.len());
    out.extend_from_slice(&row_idx.to_be_bytes());
    out.extend_from_slice(&count_segment(pixels, mode));
    out.push(repeat);
    out.extend_from_slice(pixels);
    out
}

/// `0x84` empty-row payload: `row:u16 | repeat:u8`.
pub fn empty_row_payload(row_idx: u16, repeat: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(3);
    out.extend_from_slice(&row_idx.to_be_bytes());
    out.push(repeat);
    out
}

/// Frame for a `0x85` bitmap row.
pub fn row_frame(row_idx: u16, pixels: &[u8], repeat: u8, mode: CountMode) -> Frame {
    Frame::new(opcodes::PRINT_ROW, row_payload(row_idx, pixels, repeat, mode))
}

/// Frame for a `0x84` empty-row run.
pub fn empty_row_frame(row_idx: u16, repeat: u8) -> Frame {
    Frame::new(opcodes::PRINT_ROW_EMPTY, empty_row_payload(row_idx, repeat))
}

/// Maximum run descriptors emitted per grayscale row.
pub const GRAY_MAX_RUNS: usize = 126;

/// `0x8d` blank-row payload: `84 | row:u16 | repeat:u8 | 00`.
pub fn gray_blank_row_payload(row_idx: u16, repeat: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    out.push(0x84);
    out.extend_from_slice(&row_idx.to_be_bytes());
    out.push(repeat);
    out.push(0);
    out
}

/// `0x8d` grayscale data-row payload: `86 | row:u16 | repeat | rc | runs | data`.
///
/// `levels` holds one 4-bit dot level per column (0 = white, 15 = black), two
/// dots per data byte (high nibble first). Runs of equal levels are replaced by
/// a two-byte descriptor so the printer repeats the last referenced dot; the
/// descriptor stores an even run length (8..=254) and a 9-bit data position.
pub fn gray_row_payload(row_idx: u16, repeat: u8, levels: &[u8]) -> Vec<u8> {
    let mut dots: Vec<u8> = levels.iter().map(|v| v & 0x0F).collect();
    if dots.len() % 2 == 1 {
        dots.push(0);
    }
    let mut data: Vec<u8> = Vec::new();
    let mut runs: Vec<(u8, u16)> = Vec::new();
    let mut i = 0;
    while i < dots.len() {
        let a = dots[i];
        let b = dots[i + 1];
        let data_pos = data.len();
        data.push((a << 4) | b);
        i += 2;
        if a == b {
            // Count following equal dots (cap 252, keep the total even).
            let mut count = 0;
            while i + count < dots.len() && dots[i + count] == a && count < 252 {
                count += 1;
            }
            count -= count % 2;
            if count >= 6 && runs.len() < GRAY_MAX_RUNS && data_pos < 512 {
                runs.push(((count + 2) as u8, data_pos as u16));
                i += count;
            }
        }
    }
    let mut out = Vec::with_capacity(6 + runs.len() * 2 + data.len());
    out.push(0x86);
    out.extend_from_slice(&row_idx.to_be_bytes());
    out.push(repeat);
    out.push((runs.len() * 2) as u8);
    for (run_len, data_pos) in runs {
        out.push(run_len | ((data_pos >> 8) as u8 & 1));
        out.push((data_pos & 0xFF) as u8);
    }
    out.extend_from_slice(&data);
    out
}

/// Frame for a `0x8d` grayscale data row (16-bit length).
pub fn gray_row_frame(row_idx: u16, repeat: u8, levels: &[u8]) -> Frame {
    Frame::new(
        opcodes::PRINT_ROW_GRAY,
        gray_row_payload(row_idx, repeat, levels),
    )
    .with_len16(true)
}

/// Frame for a `0x8d` blank-row run (16-bit length).
pub fn gray_blank_row_frame(row_idx: u16, repeat: u8) -> Frame {
    Frame::new(
        opcodes::PRINT_ROW_GRAY,
        gray_blank_row_payload(row_idx, repeat),
    )
    .with_len16(true)
}

/// Frame for PrintStart.
pub fn print_start_frame(
    variant: u8,
    pages: u16,
    color: u8,
    speed: u8,
) -> Result<Frame, PayloadError> {
    Ok(Frame::new(
        opcodes::PRINT_START,
        print_start_payload(variant, pages, color, speed)?,
    ))
}

/// Frame for SetPageSize.
pub fn page_size_frame(
    variant: u8,
    rows: u16,
    cols: u16,
    copies: u16,
) -> Result<Frame, PayloadError> {
    Ok(Frame::new(
        opcodes::SET_PAGE_SIZE,
        page_size_payload(variant, rows, cols, copies)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_printing_history_records() {
        let raw = [
            0x88, 0x1d, 0x20, 0xe8, 0xb7, 0x1e, 0x10, 0x80, 0x00, 0x9c, 0x00, 0x00, //
            0x88, 0x1d, 0x43, 0x22, 0x4b, 0x20, 0x10, 0x80, 0x2e, 0xde, 0x0f, 0x86, //
            0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80, 0x00, 0xba, 0x00, 0x33, //
            0xff, 0xff, // trailing partial record is ignored
        ];
        let records = parse_history_records(&raw);
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].uuid, [0x88, 0x1d, 0x20, 0xe8, 0xb7, 0x1e, 0x10, 0x80]);
        assert_eq!((records[0].capacity, records[0].used), (156, 0));
        assert_eq!((records[1].capacity, records[1].used), (11998, 3974));
        assert_eq!(records[2].uuid, [0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80]);
        assert_eq!((records[2].capacity, records[2].used), (186, 51));
        assert!(parse_history_records(&[]).is_empty());
    }

    #[test]
    fn gray_support_comes_from_the_sixteen_gray_buffer_field() {
        let caps = [
            0x0a, 0x02, 0x00, 0x90, // printhead width 144
            0x20, 0x02, 0x05, 0xb3, // SixteenGrayMaxBuffer 1459
        ];
        assert!(gray_supported_from_capabilities(&caps));
        assert!(!gray_supported_from_capabilities(&[0x0a, 0x02, 0x00, 0x90]));
        assert!(!gray_supported_from_capabilities(&[0x20, 0x02, 0x00, 0x00]));
        assert!(gray_supported_from_capabilities(&[0x20, 0x01, 0x01]));
        assert!(!gray_supported_from_capabilities(&[]));
    }

    #[test]
    fn print_start_variants_have_expected_lengths_and_bytes() {
        assert_eq!(print_start_payload(1, 1, 0, 0).unwrap(), vec![0x01]);
        assert_eq!(print_start_payload(2, 1, 0, 0).unwrap(), vec![0x00, 0x01]);
        assert_eq!(
            print_start_payload(7, 0x0102, 0x05, 0).unwrap(),
            vec![0x01, 0x02, 0, 0, 0, 0, 0x05]
        );
        assert_eq!(
            print_start_payload(9, 0x0102, 0x05, 0x03).unwrap(),
            vec![0x01, 0x02, 0, 0, 0, 0, 0x05, 0x03, 0]
        );
        for v in [1u8, 2, 7, 9] {
            let len = print_start_payload(v, 1, 0, 0).unwrap().len();
            assert_eq!(len, v as usize, "variant {v} payload length");
        }
        assert_eq!(
            print_start_payload(3, 1, 0, 0),
            Err(PayloadError::UnsupportedPrintStartVariant(3))
        );
    }

    #[test]
    fn page_size_variants_have_expected_lengths_and_bytes() {
        assert_eq!(page_size_payload(2, 16, 64, 1).unwrap(), vec![0x00, 0x10]);
        assert_eq!(
            page_size_payload(4, 16, 64, 1).unwrap(),
            vec![0x00, 0x10, 0x00, 0x40]
        );
        assert_eq!(
            page_size_payload(6, 16, 64, 2).unwrap(),
            vec![0x00, 0x10, 0x00, 0x40, 0x00, 0x02]
        );
        for v in [2u8, 4, 6, 9, 13] {
            let len = page_size_payload(v, 1, 1, 1).unwrap().len();
            assert_eq!(len, v as usize, "variant {v} payload length");
        }
        assert_eq!(
            page_size_payload(9, 16, 64, 2).unwrap(),
            vec![0x00, 0x10, 0x00, 0x40, 0x00, 0x02, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            page_size_payload(7, 1, 1, 1),
            Err(PayloadError::UnsupportedPageSizeVariant(7))
        );
    }

    #[test]
    fn page_size_variant_13_layout() {
        // The verified D11 Pro page: 472 rows, 144 columns, 1 copy, no cutter.
        assert_eq!(
            page_size_payload(13, 472, 144, 1).unwrap(),
            vec![
                0x01, 0xD8, // rows
                0x00, 0x90, // cols
                0x00, 0x01, // copies
                0x00, 0x00, // cut height
                0x00, // cut type
                0x00, // reserved
                0x00, // send all
                0x00, 0x00, // part height
            ]
        );
        let extras = PageSizeExtras {
            cut_height: 0x0102,
            cut_type: 3,
            send_all: 1,
            part_height: 0x0405,
        };
        assert_eq!(
            page_size_payload_13(2, 8, 3, extras),
            vec![0x00, 0x02, 0x00, 0x08, 0x00, 0x03, 0x01, 0x02, 0x03, 0x00, 0x01, 0x04, 0x05,]
        );
    }

    #[test]
    fn pack_row_msb_packs_and_pads_to_whole_bytes() {
        // 9 dots -> 2 bytes; the last 7 bits are zero padding.
        assert_eq!(
            pack_row_msb(&[1, 0, 0, 0, 0, 0, 0, 1, 1], 9),
            vec![0x81, 0x80]
        );
        // Any non-zero value is a black dot.
        assert_eq!(pack_row_msb(&[7, 0, 255], 3), vec![0xA0]);
        // Exact byte widths are unchanged.
        assert_eq!(pack_row_msb(&[1; 8], 8), vec![0xFF]);
        assert_eq!(pack_row_msb(&[1; 16], 16), vec![0xFF, 0xFF]);
        // Extra dots past `cols` are ignored, missing dots are white.
        assert_eq!(pack_row_msb(&[1, 1, 1, 1], 2), vec![0xC0]);
        assert_eq!(pack_row_msb(&[], 10), vec![0x00, 0x00]);
        assert_eq!(pack_row_msb(&[1], 0), Vec::<u8>::new());
    }

    #[test]
    fn tlv_fields_are_extracted() {
        let payload = [
            0x04, 0x02, 0x01, 0x2C, // dpi 300
            0x0A, 0x02, 0x00, 0x90, // printhead 144
            0x0B, 0x02, 0x01, 0xD8, // max height 472
        ];
        assert_eq!(tlv_field(&payload, 0x0A), Some(&[0x00, 0x90][..]));
        assert_eq!(tlv_field(&payload, 0x0B), Some(&[0x01, 0xD8][..]));
        assert_eq!(tlv_field(&payload, 0x01), None);
        assert_eq!(printhead_width_from_capabilities(&payload), Some(144));
        // One-byte values are accepted; truncated blocks are ignored.
        assert_eq!(
            printhead_width_from_capabilities(&[0x0A, 0x01, 0x90]),
            Some(144)
        );
        assert_eq!(printhead_width_from_capabilities(&[0x0A, 0x02, 0x00]), None);
        assert_eq!(printhead_width_from_capabilities(&[]), None);
    }

    #[test]
    fn count_segments() {
        let pixels = [0xFF, 0x00, 0xFF];
        assert_eq!(count_segment(&pixels, CountMode::Zero), [0, 0, 0]);
        assert_eq!(count_segment(&pixels, CountMode::Total), [0, 16, 0]);
        assert_eq!(count_segment(&pixels, CountMode::Split), [8, 0, 8]);
        // Short rows still produce three chunks.
        assert_eq!(count_segment(&[0xF0], CountMode::Split), [4, 0, 0]);
        assert_eq!(count_segment(&[], CountMode::Split), [0, 0, 0]);
    }

    #[test]
    fn row_payload_layout() {
        assert_eq!(
            row_payload(3, &[0xFF, 0x0F], 1, CountMode::Zero),
            vec![0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0xFF, 0x0F]
        );
        assert_eq!(
            empty_row_payload(0x0102, 7),
            vec![0x01, 0x02, 0x07]
        );
    }

    #[test]
    fn gray_row_vectors() {
        // Data row without runs: 8 dots -> 4 packed bytes.
        assert_eq!(
            gray_row_payload(0x0102, 1, &[1, 2, 3, 4, 5, 6, 7, 8]),
            vec![0x86, 0x01, 0x02, 0x01, 0x00, 0x12, 0x34, 0x56, 0x78]
        );
        // 32 dots of level 5 -> one run descriptor (length 32, position 0).
        assert_eq!(
            gray_row_payload(0, 1, &[5u8; 32]),
            vec![0x86, 0x00, 0x00, 0x01, 0x02, 0x20, 0x00, 0x55]
        );
        // Blank rows 4 and 5.
        assert_eq!(
            gray_blank_row_payload(4, 2),
            vec![0x84, 0x00, 0x04, 0x02, 0x00]
        );
        // 16-bit length framing.
        assert_eq!(
            gray_row_frame(0x0102, 1, &[1, 2, 3, 4, 5, 6, 7, 8]).to_bytes(),
            vec![0x55, 0x55, 0x8d, 0x00, 0x09, 0x86, 0x01, 0x02, 0x01, 0x00,
                 0x12, 0x34, 0x56, 0x78, 0x08, 0xaa, 0xaa]
        );
        assert_eq!(
            gray_blank_row_frame(4, 2).to_bytes(),
            vec![0x55, 0x55, 0x8d, 0x00, 0x05, 0x84, 0x00, 0x04, 0x02, 0x00,
                 0x0a, 0xaa, 0xaa]
        );
    }

    #[test]
    fn gray_run_descriptor_carries_data_position_high_bit() {
        // 300 alternating pairs fill DATA, then a 32-dot run starts at position
        // 300 (0x12c): descriptor = length 32 | high bit 1 = 0x21, low = 0x2c.
        let mut levels = Vec::new();
        for _ in 0..300 {
            levels.push(0);
            levels.push(1);
        }
        levels.extend(std::iter::repeat_n(5, 32));
        let payload = gray_row_payload(0, 1, &levels);
        assert_eq!(payload[4], 0x02, "rc = one descriptor");
        assert_eq!(&payload[5..7], &[0x21, 0x2c]);
    }

    #[test]
    fn rfid_info_parses_the_d11_pro_sample() {
        // Live D11 Pro 4.28 reply (`0x1A 01` -> `0x1B`, 39 bytes).
        let data: Vec<u8> = vec![
            0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80, 0x08, b'0', b'8', b'1', b'5', b'2',
            b'2', b'3', b'3', 0x10, b'P', b'C', b'0', b'I', b'B', b'1', b'7', b'3', b'1', b'2',
            b'0', b'0', b'1', b'5', b'5', b'8', 0x00, 0xba, 0x00, 0x36, 0x01,
        ];
        assert_eq!(data.len(), 39);
        let info = parse_rfid_info(&data).unwrap();
        assert_eq!(info.uuid, [0x88, 0x1d, 0x25, 0x9b, 0xa3, 0x1e, 0x10, 0x80]);
        assert_eq!(info.barcode, "08152233");
        assert_eq!(info.serial, "PC0IB17312001558");
        assert_eq!(info.limit, 186);
        assert_eq!(info.used, 54);
        assert_eq!(info.label_type, 1);
        assert!(parse_rfid_info(&data[..38]).is_none());
    }

    #[test]
    fn rfid_success_times_and_sound_settings_parse() {
        assert_eq!(parse_rfid_success_times(&[0x00, 0x30, 0x00, 0x30]), Some((48, 48)));
        assert_eq!(parse_rfid_success_times(&[0x00, 0x30]), None);
        assert_eq!(parse_sound_settings(&[0x02, 0x01, 0x01]), Some((2, 1, 1)));
        assert_eq!(parse_sound_settings(&[0x01, 0x02, 0x01]), Some((1, 2, 1)));
        assert_eq!(parse_sound_settings(&[0x02]), None);
    }
}
