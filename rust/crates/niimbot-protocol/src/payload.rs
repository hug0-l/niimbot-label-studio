//! Payload builders for the print flow.
//!
//! Port of the helpers in `lab/niimbot_lab.py`:
//!
//! * [`print_start_payload`] - 1/2/7/9-byte PrintStart variants,
//! * [`page_size_payload`] - 2/4/6-byte SetPageSize variants,
//! * [`count_segment`] - the three black-dot counters carried by row commands,
//! * [`row_payload`] / [`empty_row_payload`] - `0x85` / `0x84` row payloads.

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

/// SetPageSize payload.
///
/// | variant | bytes | layout |
/// |---|---|---|
/// | 2 | 2 | `rows:u16` |
/// | 4 | 4 | `rows:u16 cols:u16` |
/// | 6 | 6 | `rows:u16 cols:u16 copies:u16` |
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
        other => return Err(PayloadError::UnsupportedPageSizeVariant(other)),
    })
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
        for v in [2u8, 4, 6] {
            let len = page_size_payload(v, 1, 1, 1).unwrap().len();
            assert_eq!(len, v as usize, "variant {v} payload length");
        }
        assert_eq!(
            page_size_payload(9, 1, 1, 1),
            Err(PayloadError::UnsupportedPageSizeVariant(9))
        );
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
}
