//! Generated content elements: date, serial, table, graph, material and bind.
//!
//! Text-bearing elements reuse the text renderer ([`crate::text`]), so they get
//! the same font discovery, alignment and multiline handling as a plain text
//! element. Shapes are drawn directly on the raster canvas.

use std::collections::BTreeMap;

use crate::document::{
    resolve_placeholders, BindElement, DateElement, GraphElement, GraphKind, MaterialElement,
    SerialElement, TableElement, TextAlign, TextElement,
};
use crate::error::RenderError;
use crate::geometry::{mm_to_px_i64, Rect};
use crate::raster::Canvas;
use crate::text::{self, FontCache};

/// Geometry shared by shape elements; errors when the box is degenerate.
fn element_rect(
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

/// Draw generated text with the shared text renderer.
#[allow(clippy::too_many_arguments)]
fn draw_text_like(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    kind: &'static str,
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
    text: &str,
    font_size_mm: f64,
    align: TextAlign,
    dpi: u32,
) -> Result<(), RenderError> {
    if text.is_empty() {
        return Ok(());
    }
    if !font_size_mm.is_finite() || font_size_mm <= 0.0 {
        return Err(RenderError::element(
            index,
            kind,
            "font_size_mm must be a positive number",
        ));
    }
    let element = TextElement {
        x_mm,
        y_mm,
        w_mm,
        h_mm,
        rotation: 0,
        text: text.to_string(),
        font_size_mm,
        auto_font_size: false,
        align,
        font_path: None,
        font_family: None,
    };
    text::draw_text_str(canvas, fonts, index, &element, text, dpi)
}

/// Draw a date element.
pub(crate) fn draw_date(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &DateElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let text = element.text(values);
    draw_text_like(
        canvas,
        fonts,
        index,
        "date",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        &text,
        element.font_size_mm,
        element.align,
        dpi,
    )
}

/// Draw a serial number element.
pub(crate) fn draw_serial(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &SerialElement,
    dpi: u32,
) -> Result<(), RenderError> {
    let text = element.text(0);
    draw_text_like(
        canvas,
        fonts,
        index,
        "serial",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        &text,
        element.font_size_mm,
        element.align,
        dpi,
    )
}

/// Draw a value-bound text element.
pub(crate) fn draw_bind(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &BindElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let text = element.text(values);
    draw_text_like(
        canvas,
        fonts,
        index,
        "bind",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        &text,
        element.font_size_mm,
        element.align,
        dpi,
    )
}

/// Draw a table: borders on the cell grid, then each cell's text.
pub(crate) fn draw_table(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &TableElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = element_rect(
        index,
        "table",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let (rows, cols) = element.dimensions();
    if rows == 0 || cols == 0 {
        return Ok(());
    }

    if element.border {
        for row in 0..=rows {
            let y = rect.y + (row as f64 * rect.h as f64 / rows as f64).round() as i64;
            canvas.fill_rect(rect.x, y, rect.w, 1);
        }
        for col in 0..=cols {
            let x = rect.x + (col as f64 * rect.w as f64 / cols as f64).round() as i64;
            canvas.fill_rect(x, rect.y, 1, rect.h);
        }
    }

    let cell_w_mm = element.w_mm / cols as f64;
    let cell_h_mm = element.h_mm / rows as f64;
    let pad_mm = 0.3_f64.min(cell_w_mm / 4.0);
    let font_size = element.font_size_mm.min(cell_h_mm * 0.8);
    for (row, cells) in element.cells.iter().enumerate() {
        for (col, raw) in cells.iter().enumerate() {
            let cell = resolve_placeholders(raw, values);
            if cell.is_empty() {
                continue;
            }
            draw_text_like(
                canvas,
                fonts,
                index,
                "table",
                element.x_mm + col as f64 * cell_w_mm + pad_mm,
                element.y_mm + row as f64 * cell_h_mm + pad_mm,
                (cell_w_mm - pad_mm * 2.0).max(0.1),
                (cell_h_mm - pad_mm * 2.0).max(0.1),
                &cell,
                font_size.max(0.1),
                TextAlign::Left,
                dpi,
            )?;
        }
    }
    Ok(())
}

/// Draw a line or bar graph scaled to the box, with a baseline.
pub(crate) fn draw_graph(
    canvas: &mut Canvas,
    index: usize,
    element: &GraphElement,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = element_rect(
        index,
        "graph",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let numbers = element
        .numbers()
        .map_err(|message| RenderError::element(index, "graph", message))?;
    if numbers.is_empty() {
        return Ok(());
    }
    let max = numbers
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        .max(0.0);
    let scale = if max > 0.0 { rect.h as f64 / max } else { 0.0 };
    let bottom = rect.y + rect.h;

    // Baseline: the zero axis of the chart.
    canvas.fill_rect(rect.x, bottom - 1, rect.w, 1);

    match element.kind {
        GraphKind::Bar => {
            let slot = rect.w as f64 / numbers.len() as f64;
            let bar_w = (slot * 0.8).max(1.0) as i64;
            for (i, value) in numbers.iter().enumerate() {
                let h = (value.max(0.0) * scale).round() as i64;
                if h <= 0 {
                    continue;
                }
                let x = rect.x + (i as f64 * slot + (slot - bar_w as f64) / 2.0).round() as i64;
                canvas.fill_rect(x, bottom - h, bar_w, h);
            }
        }
        GraphKind::Line => {
            let slot = rect.w as f64 / numbers.len() as f64;
            let point = |i: usize, value: f64| {
                (
                    rect.x as f64 + slot * (i as f64 + 0.5),
                    bottom as f64 - value.max(0.0) * scale,
                )
            };
            let mut previous = point(0, numbers[0]);
            if numbers.len() == 1 {
                // A single point has no segment: draw a dot.
                canvas.fill_rect(previous.0.round() as i64, previous.1.round() as i64, 2, 2);
            }
            for (i, value) in numbers.iter().enumerate().skip(1) {
                let next = point(i, *value);
                let steps = ((next.0 - previous.0).abs().round() as i64).max(1);
                for step in 0..=steps {
                    let t = step as f64 / steps as f64;
                    let x = previous.0 + (next.0 - previous.0) * t;
                    let y = previous.1 + (next.1 - previous.1) * t;
                    canvas.fill_rect(x.round() as i64, y.round() as i64, 2, 2);
                }
                previous = next;
            }
        }
    }
    Ok(())
}

/// Draw a material swatch: rounded box, filled or outlined. The outline form
/// also draws the material name (a filled swatch is solid black).
pub(crate) fn draw_material(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &MaterialElement,
    values: &BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = element_rect(
        index,
        "material",
        element.x_mm,
        element.y_mm,
        element.w_mm,
        element.h_mm,
        dpi,
    )?;
    let radius = mm_to_px_i64(element.radius_mm, dpi).clamp(0, rect.w.min(rect.h) / 2);
    if element.fill {
        // A rounded rectangle from a horizontal band plus two side blocks.
        canvas.fill_rect(rect.x + radius, rect.y, rect.w - 2 * radius, rect.h);
        canvas.fill_rect(rect.x, rect.y + radius, rect.w, rect.h - 2 * radius);
        return Ok(());
    }

    let thickness = mm_to_px_i64(0.2, dpi).max(1);
    canvas.fill_rect(rect.x + radius, rect.y, rect.w - 2 * radius, thickness);
    canvas.fill_rect(
        rect.x + radius,
        rect.y + rect.h - thickness,
        rect.w - 2 * radius,
        thickness,
    );
    canvas.fill_rect(rect.x, rect.y + radius, thickness, rect.h - 2 * radius);
    canvas.fill_rect(
        rect.x + rect.w - thickness,
        rect.y + radius,
        thickness,
        rect.h - 2 * radius,
    );

    let text = resolve_placeholders(&element.material, values);
    let pad_mm = 0.5_f64.min(element.w_mm / 4.0);
    draw_text_like(
        canvas,
        fonts,
        index,
        "material",
        element.x_mm + pad_mm,
        element.y_mm + pad_mm,
        (element.w_mm - pad_mm * 2.0).max(0.1),
        (element.h_mm - pad_mm * 2.0).max(0.1),
        &text,
        element.font_size_mm,
        TextAlign::Center,
        dpi,
    )
}
