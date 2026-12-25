//! PDF417 stacked 2D barcode encoder (ISO/IEC 15438), byte compaction.
//!
//! Data is encoded with Byte Compaction (latch `901`): groups of six bytes
//! become five base-900 codewords, a trailing partial group becomes one
//! codeword per byte. The symbol is laid out with the 17-module start pattern,
//! left/right row indicators, the three 17-module codeword clusters and the
//! 18-module stop pattern; Reed-Solomon error correction is computed over
//! GF(929) with generator roots 3^1..3^k (`k = 2^(ec_level + 1)`).
//!
//! The 3 x 929 codeword patterns live in `pdf417_tables.rs` (extracted from
//! bwip-js/bwipp, MIT). The renderer draws the symbol scaled into the element
//! box with a 3-module row height; no quiet zone is added (leave margins in
//! the label design).

use crate::pdf417_tables::PDF417_CLUSTERS;

const MODULUS: u32 = 929;
/// 17-module start pattern (1 = bar).
const START: [u8; 17] = [1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0];
/// 18-module stop pattern.
const STOP: [u8; 18] = [1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 1];

/// Maximum data codewords in one symbol (the length descriptor is 1..=928).
pub(crate) const MAX_DATA_CODEWORDS: usize = 928;
/// Maximum symbol rows.
pub(crate) const MAX_ROWS: usize = 90;
/// Maximum data columns.
pub(crate) const MAX_COLUMNS: usize = 30;
/// Row height used when drawing (modules); the standard minimum is 3.
pub(crate) const ROW_HEIGHT_MODULES: usize = 3;
/// Error correction level used by the renderer.
pub(crate) const DEFAULT_EC_LEVEL: u8 = 2;

/// A finished PDF417 symbol: `rows * width` modules, 1 = bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pdf417Symbol {
    pub(crate) columns: usize,
    pub(crate) rows: usize,
    /// Modules per row: `17 * columns + 69`.
    pub(crate) width: usize,
    /// Row-major modules (0/1).
    pub(crate) modules: Vec<u8>,
    pub(crate) ec_level: u8,
    pub(crate) row_height: usize,
}

/// Number of error correction codewords for a level (`2^(level + 1)`).
pub(crate) fn ec_count(ec_level: u8) -> usize {
    1usize << (u32::from(ec_level) + 1)
}

/// Byte-compaction codewords: latch 901, then 5 codewords per 6 bytes, then
/// one codeword per remaining byte.
fn byte_compaction(data: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(1 + data.len() / 6 * 5 + data.len() % 6);
    out.push(901);
    let mut i = 0;
    while i + 6 <= data.len() {
        let mut value: u64 = 0;
        for &byte in &data[i..i + 6] {
            value = (value << 8) | u64::from(byte);
        }
        let mut group = [0u16; 5];
        let mut rest = value;
        for slot in group.iter_mut().rev() {
            *slot = (rest % 900) as u16;
            rest /= 900;
        }
        out.extend_from_slice(&group);
        i += 6;
    }
    while i < data.len() {
        out.push(u16::from(data[i]));
        i += 1;
    }
    out
}

/// Number of data codewords byte compaction produces for `len` bytes.
fn byte_compaction_len(len: usize) -> usize {
    1 + len / 6 * 5 + len % 6
}

/// Reed-Solomon generator coefficients for `k` check codewords.
///
/// Port of bwipp's `pdf417_gencoeffs`: `g(x) = prod_{i=1..k} (x - 3^i)` over
/// GF(929), returned in the order the remainder loop expects.
fn generator_coefficients(k: usize) -> Vec<u32> {
    let mut coeffs = vec![0u32; k + 1];
    coeffs[0] = 1;
    let mut alpha = 1u32;
    for i in 1..=k {
        alpha = (alpha * 3) % MODULUS;
        coeffs[i] = coeffs[i - 1];
        for j in (1..i).rev() {
            coeffs[j] = (coeffs[j] * alpha + coeffs[j - 1]) % MODULUS;
        }
        coeffs[0] = (coeffs[0] * alpha) % MODULUS;
    }
    let mut out: Vec<u32> = coeffs[..k].to_vec();
    let mut idx = k as isize - 1;
    while idx >= 0 {
        out[idx as usize] = (MODULUS - out[idx as usize]) % MODULUS;
        idx -= 2;
    }
    out
}

/// Reed-Solomon check codewords for `data` (port of bwipp's `rsecprime`).
fn rs_remainder(data: &[u16], coeffs: &[u32], k: usize) -> Vec<u16> {
    let mut lfsr = vec![0u32; k];
    for &codeword in data {
        let feedback = lfsr[0];
        let t = (u32::from(codeword) + MODULUS - feedback) % MODULUS;
        for j in 0..k - 1 {
            lfsr[j] = (lfsr[j + 1] + coeffs[k - j - 1] * t) % MODULUS;
        }
        lfsr[k - 1] = (coeffs[0] * t) % MODULUS;
    }
    lfsr.into_iter().map(|value| value as u16).collect()
}

/// Left and right row-indicator codewords for `row` (port of bwipp).
fn row_indicators(row: usize, rows: usize, columns: usize, ec_level: u8) -> (u16, u16) {
    let c = (columns - 1) as u16;
    let r = (rows - 1) as u16;
    let ec = u16::from(ec_level) * 3;
    let group = 30 * (row as u16 / 3);
    match row % 3 {
        0 => (group + r / 3, group + c),
        1 => (group + ec + r % 3, group + r / 3),
        _ => (group + c, group + ec + r % 3),
    }
}

fn push_codeword(out: &mut Vec<u8>, cluster: usize, value: u16) -> Result<(), String> {
    let pattern = *PDF417_CLUSTERS
        .get(cluster)
        .and_then(|cluster_table| cluster_table.get(value as usize))
        .ok_or_else(|| format!("pdf417 codeword {value} is out of range"))?;
    for shift in (0..17).rev() {
        out.push(((pattern >> shift) & 1) as u8);
    }
    Ok(())
}

/// Choose `(columns, rows)` so the data fits and the symbol aspect
/// (`height / width`, row height 3 modules) best matches `box_aspect`.
pub(crate) fn choose_layout(
    data_len: usize,
    ec_level: u8,
    box_aspect: f64,
) -> Option<(usize, usize)> {
    if data_len == 0 {
        return None;
    }
    let data_cws = byte_compaction_len(data_len);
    if data_cws + 1 > MAX_DATA_CODEWORDS {
        return None;
    }
    let k = ec_count(ec_level);
    let needed = data_cws + 1 + k;
    let mut best: Option<(f64, usize, usize)> = None;
    for columns in 1..=MAX_COLUMNS {
        let rows = needed.div_ceil(columns).max(3);
        if rows > MAX_ROWS {
            continue;
        }
        let total = columns * rows;
        if total < needed {
            continue;
        }
        let n = total - k;
        if n > MAX_DATA_CODEWORDS {
            continue;
        }
        let width = 17 * columns + 69;
        let height = rows * ROW_HEIGHT_MODULES;
        let aspect = height as f64 / width as f64;
        let score = (aspect.ln() - box_aspect.ln()).abs();
        if best.is_none_or(|(best_score, _, _)| score < best_score) {
            best = Some((score, columns, rows));
        }
    }
    best.map(|(_, columns, rows)| (columns, rows))
}

/// Encode `data` into a PDF417 symbol with the given data columns and error
/// correction level (0..=8).
pub(crate) fn encode(data: &[u8], columns: usize, ec_level: u8) -> Result<Pdf417Symbol, String> {
    if data.is_empty() {
        return Err("pdf417 data must not be empty".into());
    }
    if columns == 0 || columns > MAX_COLUMNS {
        return Err(format!(
            "pdf417 columns must be 1..={MAX_COLUMNS}, got {columns}"
        ));
    }
    if ec_level > 8 {
        return Err(format!(
            "pdf417 error correction level must be 0..=8, got {ec_level}"
        ));
    }
    let data_cws = byte_compaction(data);
    if data_cws.len() > MAX_DATA_CODEWORDS - 1 {
        return Err("pdf417 data is too long".into());
    }
    let k = ec_count(ec_level);
    let needed = data_cws.len() + 1 + k;
    let rows = needed.div_ceil(columns).max(3);
    if rows > MAX_ROWS {
        return Err(format!(
            "pdf417 data does not fit: needs {rows} rows of {columns} columns (max {MAX_ROWS})"
        ));
    }
    let total = rows * columns;
    let n = total - k;
    if n > MAX_DATA_CODEWORDS {
        return Err("pdf417 data is too long for the symbol capacity".into());
    }
    let mut codewords = vec![900u16; total];
    codewords[0] = n as u16;
    codewords[1..1 + data_cws.len()].copy_from_slice(&data_cws);
    let coeffs = generator_coefficients(k);
    let ec = rs_remainder(&codewords[..n], &coeffs, k);
    codewords[n..n + k].copy_from_slice(&ec);

    let width = 17 * columns + 69;
    let mut modules = Vec::with_capacity(width * rows);
    for row in 0..rows {
        let cluster = row % 3;
        let (left, right) = row_indicators(row, rows, columns, ec_level);
        modules.extend_from_slice(&START);
        push_codeword(&mut modules, cluster, left)?;
        for col in 0..columns {
            push_codeword(&mut modules, cluster, codewords[row * columns + col])?;
        }
        push_codeword(&mut modules, cluster, right)?;
        modules.extend_from_slice(&STOP);
    }
    debug_assert_eq!(modules.len(), width * rows);
    Ok(Pdf417Symbol {
        columns,
        rows,
        width,
        modules,
        ec_level,
        row_height: ROW_HEIGHT_MODULES,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference matrix from bwip-js (`bwipjs.raw`, binarytext, eclevel 2,
    /// columns 2) for bytes 0x80..=0x86.
    const BWIP_HI7: [&str; 8] = [
        "1111111101010100011111010101111100110101000011000001000001000010001011110101011110000111111101000101001",
        "1111111101010100011111101010001110111111001010011101001001111010000011110101001000000111111101000101001",
        "1111111101010100011101010111111000100111011011100001001001000001111011101010001111110111111101000101001",
        "1111111101010100011010111100111110101011111011111001010000010000010010101111001111000111111101000101001",
        "1111111101010100011101011100001100111001000000110101110001000111011011110101110011100111111101000101001",
        "1111111101010100011110101111010000100010000010111101000011101011000011101011111010000111111101000101001",
        "1111111101010100011101001110111110110001100001101101111010110011111011010011101111000111111101000101001",
        "1111111101010100011111010010110000101000111100010001101100000111101010101111110111000111111101000101001",
    ];

    #[test]
    fn byte_mode_matches_bwip_reference_matrix() {
        let data = [0x80u8, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86];
        let symbol = encode(&data, 2, 2).unwrap();
        assert_eq!(symbol.columns, 2);
        assert_eq!(symbol.rows, 8);
        assert_eq!(symbol.width, 103);
        assert_eq!(symbol.modules.len(), 103 * 8);
        for (row, expected) in BWIP_HI7.iter().enumerate() {
            let actual: String = symbol.modules[row * 103..(row + 1) * 103]
                .iter()
                .map(|bit| char::from(b'0' + bit))
                .collect();
            assert_eq!(&actual, expected, "row {row}");
        }
    }

    #[test]
    fn byte_compaction_encodes_six_bytes_as_five_codewords() {
        // 00 01 02 03 04 05 = 0x000102030405 = 1108152157446
        let cws = byte_compaction(&[0, 1, 2, 3, 4, 5]);
        assert_eq!(cws.len(), 6);
        assert_eq!(cws[0], 901);
        let value = cws[1..]
            .iter()
            .fold(0u64, |acc, &c| acc * 900 + u64::from(c));
        assert_eq!(value, 0x0001_0203_0405);
        // Trailing bytes become single codewords.
        assert_eq!(byte_compaction(&[7, 8, 9]), vec![901, 7, 8, 9]);
    }

    #[test]
    fn layout_and_limits() {
        // Short data in a wide box picks a layout that fits 3..=90 rows.
        let (columns, rows) = choose_layout(5, DEFAULT_EC_LEVEL, 0.4).unwrap();
        assert!((1..=MAX_COLUMNS).contains(&columns));
        assert!((3..=MAX_ROWS).contains(&rows));
        let symbol = encode(b"HELLO", columns, DEFAULT_EC_LEVEL).unwrap();
        assert_eq!(symbol.rows, rows);
        assert_eq!(symbol.width, 17 * columns + 69);

        assert!(encode(b"", 2, 2).is_err());
        assert!(encode(b"x", 0, 2).is_err());
        assert!(encode(b"x", 31, 2).is_err());
        assert!(encode(b"x", 2, 9).is_err());
        // Too much data for one symbol (2 columns x 90 rows with level 8).
        assert!(encode(&vec![b'a'; 4000], 2, 8).is_err());
        assert!(choose_layout(0, 2, 1.0).is_none());
    }
}
