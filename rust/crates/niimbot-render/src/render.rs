//! Orchestration: document -> canvas -> packed 1-bit or 16-level raster.

use std::path::Path;

use crate::codes;
use crate::document::{Document, Element, DEFAULT_DPI};
use crate::elements;
use crate::error::RenderError;
use crate::geometry::mm_to_px;
use crate::gray::{self, GrayRendered};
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
    Ok(prepare_canvas(doc, dpi, false)?.to_rendered())
}

/// Render a document to the 16-level grayscale path at its own resolution.
pub fn render_gray(doc: &Document) -> Result<GrayRendered, RenderError> {
    render_gray_with_dpi(doc, doc.effective_dpi())
}

/// Render a document to the 16-level grayscale path at an explicit resolution.
pub fn render_gray_with_dpi(doc: &Document, dpi: u32) -> Result<GrayRendered, RenderError> {
    let canvas = prepare_canvas(doc, dpi, true)?;
    gray::quantize_luminance(canvas.width(), canvas.height(), canvas.luma())
}

/// Render and write the PNG preview to `path`.
pub fn render_to_png(doc: &Document, path: impl AsRef<Path>) -> Result<Rendered, RenderError> {
    let rendered = render(doc)?;
    rendered.write_png(path)?;
    Ok(rendered)
}

/// Validate the document geometry and draw every element.
///
/// `gray` selects the 16-level composition rules (images pasted as luminance
/// instead of thresholded); text, codes and shapes are identical.
fn prepare_canvas(doc: &Document, dpi: u32, gray: bool) -> Result<Canvas, RenderError> {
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
    if u64::from(width_px) * u64::from(height_px) > MAX_DOTS {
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
            Element::Image(el) => {
                if gray {
                    image_element::draw_image_gray(&mut canvas, index, el, dpi)?
                } else {
                    image_element::draw_image(&mut canvas, index, el, dpi)?
                }
            }
            Element::Date(el) => {
                elements::draw_date(&mut canvas, &mut fonts, index, el, &doc.values, dpi)?
            }
            Element::Serial(el) => elements::draw_serial(&mut canvas, &mut fonts, index, el, dpi)?,
            Element::Table(el) => {
                elements::draw_table(&mut canvas, &mut fonts, index, el, &doc.values, dpi)?
            }
            Element::Graph(el) => elements::draw_graph(&mut canvas, index, el, dpi)?,
            Element::Material(el) => {
                elements::draw_material(&mut canvas, &mut fonts, index, el, &doc.values, dpi)?
            }
            Element::Bind(el) => {
                elements::draw_bind(&mut canvas, &mut fonts, index, el, &doc.values, dpi)?
            }
        }
    }
    Ok(canvas)
}

/// The default resolution used when a document has no `dpi` field.
pub const fn default_dpi() -> u32 {
    DEFAULT_DPI
}
