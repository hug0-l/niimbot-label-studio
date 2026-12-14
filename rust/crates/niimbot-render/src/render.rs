//! Orchestration: document -> canvas -> packed 1-bit raster.

use std::path::Path;

use crate::codes;
use crate::document::{Document, Element, DEFAULT_DPI};
use crate::error::RenderError;
use crate::geometry::mm_to_px;
use crate::image_element;
use crate::raster::{Canvas, Rendered};
use crate::text::{self, FontCache};

/// Upper bound on the raster size (dots) to fail fast instead of exhausting
/// memory on a malformed document.
const MAX_DOTS: u64 = 100_000_000;

/// Render a document at its own resolution ([`Document::effective_dpi`]).
pub fn render(doc: &Document) -> Result<Rendered, RenderError> {
    render_with_dpi(doc, doc.effective_dpi())
}

/// Render a document at an explicit resolution, overriding `dpi`.
pub fn render_with_dpi(doc: &Document, dpi: u32) -> Result<Rendered, RenderError> {
    if !doc.width_mm.is_finite() || doc.width_mm <= 0.0 {
        return Err(RenderError::InvalidDocument(
            "width_mm must be a positive number".into(),
        ));
    }
    if !doc.height_mm.is_finite() || doc.height_mm <= 0.0 {
        return Err(RenderError::InvalidDocument(
            "height_mm must be a positive number".into(),
        ));
    }
    if dpi == 0 {
        return Err(RenderError::InvalidDocument("dpi must be > 0".into()));
    }
    let width_px = mm_to_px(doc.width_mm, dpi);
    let height_px = mm_to_px(doc.height_mm, dpi);
    if width_px == 0 || height_px == 0 {
        return Err(RenderError::InvalidDocument(format!(
            "label {}x{} mm at {dpi} dpi is smaller than one dot",
            doc.width_mm, doc.height_mm
        )));
    }
    if width_px as u64 * height_px as u64 > MAX_DOTS {
        return Err(RenderError::InvalidDocument(format!(
            "raster {width_px}x{height_px} dots exceeds the {MAX_DOTS} dot limit"
        )));
    }

    let mut canvas = Canvas::new(width_px, height_px);
    let mut fonts = FontCache::new();
    for (index, element) in doc.elements.iter().enumerate() {
        match element {
            Element::Text(el) => {
                text::draw_text(&mut canvas, &mut fonts, index, el, &doc.values, dpi)?
            }
            Element::Qr(el) => codes::draw_qr(&mut canvas, index, el, &doc.values, dpi)?,
            Element::Barcode(el) => codes::draw_barcode(&mut canvas, index, el, &doc.values, dpi)?,
            Element::Datamatrix(el) => {
                codes::draw_datamatrix(&mut canvas, index, el, &doc.values, dpi)?
            }
            Element::Image(el) => image_element::draw_image(&mut canvas, index, el, dpi)?,
        }
    }
    Ok(canvas.to_rendered())
}

/// Render and write the PNG preview to `path`.
pub fn render_to_png(doc: &Document, path: impl AsRef<Path>) -> Result<Rendered, RenderError> {
    let rendered = render(doc)?;
    rendered.write_png(path)?;
    Ok(rendered)
}

/// The default resolution used when a document has no `dpi` field.
pub const fn default_dpi() -> u32 {
    DEFAULT_DPI
}
