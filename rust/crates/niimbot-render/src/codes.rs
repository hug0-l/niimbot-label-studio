//! Machine-readable code elements: QR, 1D barcode and Data Matrix.

use std::collections::BTreeMap;

use barcoders::sym::{code128::Code128, code39::Code39, ean13::EAN13, ean8::EAN8, tf::TF};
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

/// Encode a 1D barcode into its module bit string.
fn encode_1d(index: usize, sym: Symbology, data: &str) -> Result<Vec<u8>, RenderError> {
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
        Symbology::Ean13 => EAN13::new(data).map_err(context)?.encode(),
        Symbology::Ean8 => EAN8::new(data).map_err(context)?.encode(),
        Symbology::Code39 => Code39::new(data).map_err(context)?.encode(),
        Symbology::Itf => TF::interleaved(data).map_err(context)?.encode(),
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
    if data.is_empty() {
        return Ok(());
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
