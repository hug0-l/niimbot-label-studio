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
}
