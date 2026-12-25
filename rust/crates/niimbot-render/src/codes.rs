//! Machine-readable code elements: QR, 1D barcode and Data Matrix.

use std::collections::BTreeMap;

use barcoders::sym::{
    codabar::Codabar,
    code128::Code128,
    code39::Code39,
    code93::Code93,
    ean13::{EAN13, ENCODINGS},
    ean8::EAN8,
    tf::TF,
};
use datamatrix::{DataMatrix, SymbolList};
use qrcode::{Color, EcLevel as QrEcLevel, QrCode};

use crate::document::{
    resolve_placeholders, BarcodeElement, DataMatrixElement, EcLevel, QrElement, Symbology,
};
use crate::error::RenderError;
use crate::geometry::Rect;
use crate::raster::Canvas;

/// Geometry shared by code elements; errors when the box is degenerate.
fn code_rect(
    index: usize,
    kind: &'static str,
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
    dpi: u32,
) -> Result<Rect, RenderError> {
    let rect = Rect::new(x_mm, y_mm, w_mm, h_mm, dpi);
    if rect.w <= 0 || rect.h <= 0 {
        return Err(RenderError::element(
            index,
            kind,
            format!(
                "w_mm and h_mm must be at least one dot at {dpi} dpi (got {}x{} dots)",
                rect.w, rect.h
            ),
        ));
    }
    Ok(rect)
}

/// Draw a QR code, scaled to the smaller box side and centred.
pub(crate) fn draw_qr(
    canvas: &mut Canvas,
    index: usize,
    element: &QrElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = code_rect(
        index,
        "qr",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let data = resolve_placeholders(&element.data, values);
    if data.is_empty() {
        return Ok(());
    }
    let ec = match element.ec {
        EcLevel::L => QrEcLevel::L,
        EcLevel::M => QrEcLevel::M,
        EcLevel::Q => QrEcLevel::Q,
        EcLevel::H => QrEcLevel::H,
    };
    let code = QrCode::with_error_correction_level(data.as_bytes(), ec)
        .map_err(|e| RenderError::element(index, "qr", format!("cannot encode QR: {e}")))?;
    let modules = code.width();
    let colors = code.to_colors();
    let side = rect.w.min(rect.h);
    let ox = rect.x + (rect.w - side) / 2;
    let oy = rect.y + (rect.h - side) / 2;
    // Module edges rounded from a continuous scale so no gaps appear when the
    // module size is not an integer number of dots.
    let bounds: Vec<i64> = (0..=modules)
        .map(|i| (i as f64 * side as f64 / modules as f64).round() as i64)
        .collect();
    for my in 0..modules {
        for mx in 0..modules {
            if colors[my * modules + mx] != Color::Dark {
                continue;
            }
            let w = bounds[mx + 1] - bounds[mx];
            let h = bounds[my + 1] - bounds[my];
            if w > 0 && h > 0 {
                canvas.fill_rect(ox + bounds[mx], oy + bounds[my], w, h);
            }
        }
    }
    Ok(())
}

/// One item of a GS1-128 payload: the FNC1 separator or a data character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gs1Item {
    Fnc1,
    Ch(char),
}

/// Parse GS1 data into Code 128 payload items (FNC1 + AI/value characters).
///
/// Human-readable element strings such as `(01)12345678901231(10)ABC` are
/// split into `(AI, value)` pairs: the parentheses are dropped and an FNC1
/// separator is inserted before every AI after the first. Data without
/// parentheses is treated as already-encoded AI data: a leading FNC1 is added
/// and ASCII GS (`\u{1d}`) is taken as the FNC1 separator.
fn gs1_items(data: &str) -> Result<Vec<Gs1Item>, String> {
    let mut items = vec![Gs1Item::Fnc1];
    if data.contains('(') {
        let mut rest = data;
        let mut first = true;
        while !rest.is_empty() {
            let after_open = rest
                .strip_prefix('(')
                .ok_or_else(|| format!("expected '(' at {rest:?}"))?;
            let close = after_open
                .find(')')
                .ok_or_else(|| format!("unclosed application identifier in {rest:?}"))?;
            let ai = &after_open[..close];
            if ai.is_empty() || !ai.chars().all(|c| c.is_ascii_digit()) {
                return Err(format!("application identifier {ai:?} must be digits"));
            }
            let after = &after_open[close + 1..];
            let end = after.find('(').unwrap_or(after.len());
            let value = &after[..end];
            if value.is_empty() {
                return Err(format!("application identifier ({ai}) has no value"));
            }
            if !first {
                items.push(Gs1Item::Fnc1);
            }
            first = false;
            items.extend(ai.chars().chain(value.chars()).map(Gs1Item::Ch));
            rest = &after[end..];
        }
    } else {
        for c in data.chars() {
            items.push(if c == '\u{1d}' {
                Gs1Item::Fnc1
            } else {
                Gs1Item::Ch(c)
            });
        }
    }
    Ok(items)
}

/// Build the barcoders Code 128 input for GS1 items, auto-selecting sets B/C.
///
/// barcoders uses Unicode selectors: `Ɓ` (U+0181) = set B, `Ć` (U+0106) =
/// set C, `Ź` (U+0179) = FNC1. Set C packs digit pairs, set B carries
/// everything else; the encoder switches only on even digit boundaries.
fn gs1_code128(items: &[Gs1Item]) -> String {
    let first_run = items
        .iter()
        .skip_while(|item| matches!(item, Gs1Item::Fnc1))
        .take_while(|item| matches!(item, Gs1Item::Ch(c) if c.is_ascii_digit()))
        .count();
    let mut set_c = first_run >= 4;
    let mut out = String::new();
    out.push(if set_c { 'Ć' } else { 'Ɓ' });
    let mut i = 0;
    while i < items.len() {
        let Gs1Item::Ch(c) = items[i] else {
            out.push('Ź');
            i += 1;
            continue;
        };
        let run = items[i..]
            .iter()
            .take_while(|item| matches!(item, Gs1Item::Ch(d) if d.is_ascii_digit()))
            .count();
        if set_c {
            if run >= 2 {
                // Set C encodes digits in pairs.
                for _ in 0..run / 2 {
                    if let (Gs1Item::Ch(a), Gs1Item::Ch(b)) = (items[i], items[i + 1]) {
                        out.push(a);
                        out.push(b);
                    }
                    i += 2;
                }
            } else {
                out.push('Ɓ');
                set_c = false;
            }
        } else if run >= 4 {
            out.push('Ć');
            set_c = true;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// GS1 modulo-10 check digit: weights 3,1 from the rightmost digit.
fn gs1_check_digit(digits: &[u8]) -> u8 {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| u32::from(d) * if i % 2 == 0 { 3 } else { 1 })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

/// UPC-E parity by check digit: `true` selects the even/B encoding.
///
/// Rows are check digits 0-9 for number system 0; number system 1 uses the
/// complement.
const UPCE_PARITY: [[bool; 6]; 10] = [
    [true, true, true, false, false, false],
    [true, true, false, true, false, false],
    [true, true, false, false, true, false],
    [true, true, false, false, false, true],
    [true, false, true, true, false, false],
    [true, false, false, true, true, false],
    [true, false, false, false, true, true],
    [true, false, true, false, true, false],
    [true, false, true, false, false, true],
    [true, false, false, true, false, true],
];

/// Expand UPC-E (number system + 6 digits) to the 11-digit UPC-A body.
fn upce_to_upca(ns: u8, payload: &[u8]) -> [u8; 11] {
    let (d0, d1, d2, d3, d4, d5) = (
        payload[0], payload[1], payload[2], payload[3], payload[4], payload[5],
    );
    let (manufacturer, product) = match d5 {
        0..=2 => ([d0, d1, d5, 0, 0], [0, 0, d2, d3, d4]),
        3 => ([d0, d1, d2, 0, 0], [0, 0, 0, d3, d4]),
        4 => ([d0, d1, d2, d3, 0], [0, 0, 0, 0, d4]),
        _ => ([d0, d1, d2, d3, d4], [0, 0, 0, 0, d5]),
    };
    let mut upca = [0u8; 11];
    upca[0] = ns;
    upca[1..6].copy_from_slice(&manufacturer);
    upca[6..].copy_from_slice(&product);
    upca
}

/// Encode UPC-E: 6 payload digits, or 7/8 digits with the check digit.
fn encode_upce(index: usize, data: &str) -> Result<Vec<u8>, RenderError> {
    let invalid = |message: String| {
        RenderError::element(
            index,
            "barcode",
            format!("cannot encode upce data {data:?}: {message}"),
        )
    };
    if !data.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid("upce requires digits".into()));
    }
    let digits: Vec<u8> = data.bytes().map(|b| b - b'0').collect();
    let (ns, payload, check) = match digits.len() {
        6 => (0, &digits[..6], None),
        7 => (0, &digits[..6], Some(digits[6])),
        8 => (digits[0], &digits[1..7], Some(digits[7])),
        n => return Err(invalid(format!("upce requires 6, 7 or 8 digits, got {n}"))),
    };
    if ns > 1 {
        return Err(invalid(format!(
            "UPC-E number system must be 0 or 1, got {ns}"
        )));
    }
    let expected = gs1_check_digit(&upce_to_upca(ns, payload));
    if let Some(given) = check {
        if given != expected {
            return Err(invalid(format!(
                "check digit {given} does not match computed {expected}"
            )));
        }
    }
    let mut bits = vec![1, 0, 1];
    for (i, &digit) in payload.iter().enumerate() {
        let mut even = UPCE_PARITY[usize::from(expected)][i];
        if ns == 1 {
            even = !even;
        }
        let side = if even { 1 } else { 0 };
        bits.extend_from_slice(&ENCODINGS[side][usize::from(digit)]);
    }
    bits.extend_from_slice(&[0, 1, 0, 1, 0, 1]);
    Ok(bits)
}

/// Encode ITF-14: 14 digits (check digit verified) or 13 (check appended).
fn encode_itf14(index: usize, data: &str) -> Result<Vec<u8>, RenderError> {
    let invalid = |message: String| {
        RenderError::element(
            index,
            "barcode",
            format!("cannot encode itf14 data {data:?}: {message}"),
        )
    };
    if !data.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid("itf14 requires digits".into()));
    }
    let mut digits: Vec<u8> = data.bytes().map(|b| b - b'0').collect();
    match digits.len() {
        13 => digits.push(gs1_check_digit(&digits)),
        14 => {
            let expected = gs1_check_digit(&digits[..13]);
            if digits[13] != expected {
                return Err(invalid(format!(
                    "check digit {} does not match computed {expected}",
                    digits[13]
                )));
            }
        }
        n => return Err(invalid(format!("itf14 requires 13 or 14 digits, got {n}"))),
    }
    let text: String = digits.iter().map(|&d| char::from(b'0' + d)).collect();
    TF::interleaved(&text)
        .map(|tf| tf.encode())
        .map_err(|e| invalid(e.to_string()))
}

/// Encode UPC-A: 11 digits (check computed) or 12 with the check digit.
///
/// UPC-A is EAN-13 with a leading `0`; adding it on the left keeps the
/// 3-1-... weighting from the right, so the check digit and 95 modules match.
fn encode_upca(index: usize, data: &str) -> Result<Vec<u8>, RenderError> {
    let invalid = |message: String| {
        RenderError::element(
            index,
            "barcode",
            format!("cannot encode upca data {data:?}: {message}"),
        )
    };
    if !data.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("upca requires digits".into()));
    }
    match data.len() {
        11 | 12 => {}
        n => return Err(invalid(format!("upca requires 11 or 12 digits, got {n}"))),
    }
    let ean = format!("0{data}");
    EAN13::new(&ean)
        .map(|code| code.encode())
        .map_err(|e| invalid(e.to_string()))
}

/// Encode Codabar, framing the data with 'A' when no start/stop is given.
fn encode_codabar(index: usize, data: &str) -> Result<Vec<u8>, RenderError> {
    let invalid = |message: String| {
        RenderError::element(
            index,
            "barcode",
            format!("cannot encode codabar data {data:?}: {message}"),
        )
    };
    let frame = |c: char| matches!(c, 'A' | 'B' | 'C' | 'D');
    let mut framed = String::with_capacity(data.len() + 2);
    if !data.chars().next().is_some_and(frame) {
        framed.push('A');
    }
    framed.push_str(data);
    if !data.chars().last().is_some_and(frame) {
        framed.push('A');
    }
    Codabar::new(&framed)
        .map(|code| code.encode())
        .map_err(|e| invalid(e.to_string()))
}

/// Encode a 1D barcode into its module bit string.
fn encode_1d(index: usize, sym: Symbology, data: &str) -> Result<Vec<u8>, RenderError> {
    if data.is_empty() {
        return Err(RenderError::element(
            index,
            "barcode",
            format!("{} data must not be empty", sym.as_str()),
        ));
    }
    let context = |e: barcoders::error::Error| {
        RenderError::element(
            index,
            "barcode",
            format!("cannot encode {} data {data:?}: {e}", sym.as_str()),
        )
    };
    let bits = match sym {
        Symbology::Code128 => {
            // barcoders requires an explicit character-set selector as the
            // first character ('Ɓ' = U+0181 selects set B); set B covers the
            // printable ASCII range that Code 128 supports.
            let prepared = format!("\u{0181}{data}");
            Code128::new(&prepared).map_err(context)?.encode()
        }
        Symbology::Gs1128 => {
            let items = gs1_items(data).map_err(|e| {
                RenderError::element(
                    index,
                    "barcode",
                    format!("cannot encode gs1_128 data {data:?}: {e}"),
                )
            })?;
            Code128::new(gs1_code128(&items)).map_err(context)?.encode()
        }
        Symbology::Ean13 => EAN13::new(data).map_err(context)?.encode(),
        Symbology::Ean8 => EAN8::new(data).map_err(context)?.encode(),
        Symbology::Upce => encode_upce(index, data)?,
        Symbology::Upca => encode_upca(index, data)?,
        Symbology::Code39 => Code39::new(data).map_err(context)?.encode(),
        Symbology::Code93 => Code93::new(data).map_err(context)?.encode(),
        Symbology::Itf => TF::interleaved(data).map_err(context)?.encode(),
        Symbology::Itf14 => encode_itf14(index, data)?,
        Symbology::Codabar => encode_codabar(index, data)?,
        Symbology::Pdf417 => {
            return Err(RenderError::element(
                index,
                "barcode",
                "pdf417 is a 2D symbol; draw_barcode renders it as a matrix",
            ))
        }
    };
    Ok(bits)
}

/// Draw a 1D barcode; bars fill the full box height.
pub(crate) fn draw_barcode(
    canvas: &mut Canvas,
    index: usize,
    element: &BarcodeElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = code_rect(
        index,
        "barcode",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let data = resolve_placeholders(&element.data, values);
    if element.sym == Symbology::Pdf417 {
        return draw_pdf417(canvas, index, &rect, &data);
    }
    let bits = encode_1d(index, element.sym, &data)?;
    if bits.is_empty() {
        return Ok(());
    }
    let module = rect.w as f64 / bits.len() as f64;
    for (i, bit) in bits.iter().enumerate() {
        if *bit == 0 {
            continue;
        }
        let x0 = rect.x + (i as f64 * module).round() as i64;
        let x1 = rect.x + ((i + 1) as f64 * module).round() as i64;
        if x1 > x0 {
            canvas.fill_rect(x0, rect.y, x1 - x0, rect.h);
        }
    }
    Ok(())
}

/// Draw a PDF417 stacked symbol, scaled into the box preserving aspect.
///
/// Columns are chosen to fit the data and the box aspect (row height 3
/// modules); no quiet zone is added inside the box.
fn draw_pdf417(
    canvas: &mut Canvas,
    index: usize,
    rect: &Rect,
    data: &str,
) -> Result<(), RenderError> {
    if data.is_empty() {
        return Ok(());
    }
    let box_aspect = rect.h as f64 / rect.w as f64;
    let (columns, _rows) =
        crate::pdf417::choose_layout(data.len(), crate::pdf417::DEFAULT_EC_LEVEL, box_aspect)
            .ok_or_else(|| {
                RenderError::element(
                    index,
                    "barcode",
                    "pdf417 data is too long for the symbol".to_string(),
                )
            })?;
    let symbol = crate::pdf417::encode(data.as_bytes(), columns, crate::pdf417::DEFAULT_EC_LEVEL)
        .map_err(|err| RenderError::element(index, "barcode", err))?;
    let mw = symbol.width as i64;
    let mh = (symbol.rows * symbol.row_height) as i64;
    let scale = f64::min(rect.w as f64 / mw as f64, rect.h as f64 / mh as f64);
    let draw_w = ((mw as f64 * scale).round() as i64).max(1);
    let draw_h = ((mh as f64 * scale).round() as i64).max(1);
    let ox = rect.x + (rect.w - draw_w) / 2;
    let oy = rect.y + (rect.h - draw_h) / 2;
    let xb: Vec<i64> = (0..=mw)
        .map(|i| (i as f64 * draw_w as f64 / mw as f64).round() as i64)
        .collect();
    let yb: Vec<i64> = (0..=mh)
        .map(|i| (i as f64 * draw_h as f64 / mh as f64).round() as i64)
        .collect();
    for row in 0..symbol.rows {
        let start = row * symbol.width;
        for (x, &bit) in symbol.modules[start..start + symbol.width]
            .iter()
            .enumerate()
        {
            if bit == 0 {
                continue;
            }
            let x0 = xb[x];
            let x1 = xb[x + 1];
            if x1 <= x0 {
                continue;
            }
            for ry in 0..symbol.row_height {
                let y = row * symbol.row_height + ry;
                let y0 = yb[y];
                let y1 = yb[y + 1];
                if y1 > y0 {
                    canvas.fill_rect(ox + x0, oy + y0, x1 - x0, y1 - y0);
                }
            }
        }
    }
    Ok(())
}

/// Draw a Data Matrix symbol, scaled into the box preserving aspect.
pub(crate) fn draw_datamatrix(
    canvas: &mut Canvas,
    index: usize,
    element: &DataMatrixElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = code_rect(
        index,
        "datamatrix",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let data = resolve_placeholders(&element.data, values);
    if data.is_empty() {
        return Ok(());
    }
    let code = DataMatrix::encode(data.as_bytes(), SymbolList::default())
        .map_err(|e| RenderError::element(index, "datamatrix", format!("cannot encode: {e:?}")))?;
    let bitmap = code.bitmap();
    let (mw, mh) = (bitmap.width() as i64, bitmap.height() as i64);
    let scale = f64::min(rect.w as f64 / mw as f64, rect.h as f64 / mh as f64);
    let draw_w = ((mw as f64 * scale).round() as i64).max(1);
    let draw_h = ((mh as f64 * scale).round() as i64).max(1);
    let ox = rect.x + (rect.w - draw_w) / 2;
    let oy = rect.y + (rect.h - draw_h) / 2;
    let xb: Vec<i64> = (0..=mw)
        .map(|i| (i as f64 * draw_w as f64 / mw as f64).round() as i64)
        .collect();
    let yb: Vec<i64> = (0..=mh)
        .map(|i| (i as f64 * draw_h as f64 / mh as f64).round() as i64)
        .collect();
    for (x, y) in bitmap.pixels() {
        let w = xb[x + 1] - xb[x];
        let h = yb[y + 1] - yb[y];
        if w > 0 && h > 0 {
            canvas.fill_rect(ox + xb[x], oy + yb[y], w, h);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules(sym: Symbology, data: &str) -> Result<Vec<u8>, RenderError> {
        encode_1d(0, sym, data)
    }

    fn bit_string(bits: &[u8]) -> String {
        bits.iter().map(|b| char::from(b'0' + b)).collect()
    }

    #[test]
    fn gs1_ai_pairs_become_fnc1_separated_fields() {
        let items = gs1_items("(01)12345678901231(10)ABC").unwrap();
        assert_eq!(
            gs1_code128(&items),
            "ĆŹ0112345678901231Ź10ƁABC",
            "start C, FNC1, digit pairs, FNC1, pair, switch B, letters"
        );
        // Parentheses are required to be balanced and the AI numeric.
        assert!(gs1_items("(01)1234(10").is_err());
        assert!(gs1_items("(AB)1234").is_err());
        assert!(gs1_items("(01)").is_err());
    }

    #[test]
    fn gs1_128_has_known_module_count() {
        let bits = modules(Symbology::Gs1128, "(01)12345678901231(10)ABC").unwrap();
        // Symbols: start C, FNC1, 8 digit pairs, FNC1, 1 pair, switch B,
        // A, B, C, checksum = 17 * 11 modules, plus the 13-module stop.
        assert_eq!(bits.len(), 200);
        // Code 128 start C is 11010011100.
        assert_eq!(bit_string(&bits[..11]), "11010011100");
        // Raw AI data with a GS separator encodes to the same pattern.
        let raw = modules(Symbology::Gs1128, "0112345678901231\u{1d}10ABC").unwrap();
        assert_eq!(raw, bits);
    }

    #[test]
    fn upca_matches_ean13_with_leading_zero() {
        let ean = modules(Symbology::Ean13, "0036000291452").unwrap();
        assert_eq!(modules(Symbology::Upca, "036000291452").unwrap(), ean);
        assert_eq!(modules(Symbology::Upca, "03600029145").unwrap(), ean);
        assert!(modules(Symbology::Upca, "03600029145x").is_err());
        assert!(modules(Symbology::Upca, "12345").is_err());
    }

    #[test]
    fn code93_known_value_has_91_modules() {
        let bits = modules(Symbology::Code93, "TEST93").unwrap();
        // guard + 6 data + C/K checksums + guard + terminator = 91.
        assert_eq!(bits.len(), 91);
        assert_eq!(bit_string(&bits[..9]), "101011110");
        assert!(modules(Symbology::Code93, "lowercase").is_err());
    }

    #[test]
    fn upce_known_value_encodes_51_modules() {
        let bits = modules(Symbology::Upce, "04252614").unwrap();
        // left guard 3 + 6 * 7 + right guard 6 = 51.
        assert_eq!(bits.len(), 51);
        assert_eq!(&bits[..3], &[1, 0, 1]);
        assert_eq!(&bits[45..], &[0, 1, 0, 1, 0, 1]);
        // 04252614 expands to UPC-A 042100005264: check digit 4.
        assert_eq!(modules(Symbology::Upce, "425261").unwrap(), bits);
        assert!(modules(Symbology::Upce, "04252615").is_err());
        assert!(modules(Symbology::Upce, "14252614").is_err());
        assert!(modules(Symbology::Upce, "0425261x").is_err());
    }

    #[test]
    fn itf14_module_count_and_check_digit() {
        let bits = modules(Symbology::Itf14, "12345678901231").unwrap();
        // start 4 + 7 pairs * 18 + stop 4 = 134 modules.
        assert_eq!(bits.len(), 134);
        // A 13-digit value gets the GS1 check digit appended.
        assert_eq!(modules(Symbology::Itf14, "1234567890123").unwrap(), bits);
        assert!(modules(Symbology::Itf14, "12345678901230").is_err());
        assert!(modules(Symbology::Itf14, "1234567890123x").is_err());
    }

    #[test]
    fn codabar_matches_known_pattern_and_frames_data() {
        assert_eq!(
            bit_string(&modules(Symbology::Codabar, "A1234B").unwrap()),
            "1011001001010101100101010010110110010101010110100101010010011"
        );
        assert_eq!(
            modules(Symbology::Codabar, "1234").unwrap(),
            modules(Symbology::Codabar, "A1234A").unwrap()
        );
        assert!(modules(Symbology::Codabar, "1234G").is_err());
    }

    #[test]
    fn pdf417_renders_as_a_matrix_not_1d_bits() {
        let err = modules(Symbology::Pdf417, "anything").unwrap_err();
        assert!(err.to_string().contains("2D symbol"), "{err}");

        let element = BarcodeElement {
            x_mm: 1.0,
            y_mm: 1.0,
            w_mm: 30.0,
            h_mm: 12.0,
            rotation: 0,
            sym: Symbology::Pdf417,
            data: "HELLO".to_string(),
        };
        let mut canvas = Canvas::new(400, 160);
        draw_barcode(&mut canvas, 0, &element, &BTreeMap::new(), 300).unwrap();
        assert!(
            canvas.luma().iter().any(|&value| value == 0),
            "expected PDF417 ink"
        );
    }

    #[test]
    fn empty_data_is_rejected_with_symbology() {
        let err = modules(Symbology::Ean13, "").unwrap_err();
        assert!(err.to_string().contains("ean13"), "{err}");
        assert!(err.to_string().contains("must not be empty"), "{err}");
    }
}
