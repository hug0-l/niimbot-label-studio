//! Orchestration: document -> canvas -> packed 1-bit or 16-level raster.

use std::path::Path;

use crate::codes;
use crate::document::{Document, Element, DEFAULT_DPI};
use crate::elements;
use crate::error::RenderError;
use crate::geometry::{mm_to_px, Rect};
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
        let rotation = element.rotation();
        if rotation == 0 {
            draw_element(&mut canvas, &mut fonts, index, element, doc, dpi, gray)?;
        } else {
            draw_rotated(&mut canvas, &mut fonts, index, element, doc, dpi, gray, rotation)?;
        }
    }
    Ok(canvas)
}

impl Element {
    /// Element box in millimetres: `(x, y, w, h)`.
    fn geometry(&self) -> (f64, f64, f64, f64) {
        match self {
            Element::Text(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Qr(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Barcode(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Datamatrix(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Image(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Date(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Serial(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Table(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Graph(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Material(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
            Element::Bind(el) => (el.x_mm, el.y_mm, el.w_mm, el.h_mm),
        }
    }

    /// Clockwise rotation around the box centre in degrees (0/90/180/270).
    fn rotation(&self) -> u16 {
        match self {
            Element::Text(el) => el.rotation,
            Element::Qr(el) => el.rotation,
            Element::Barcode(el) => el.rotation,
            Element::Datamatrix(el) => el.rotation,
            Element::Image(el) => el.rotation,
            Element::Date(el) => el.rotation,
            Element::Serial(el) => el.rotation,
            Element::Table(el) => el.rotation,
            Element::Graph(el) => el.rotation,
            Element::Material(el) => el.rotation,
            Element::Bind(el) => el.rotation,
        }
    }

    fn kind_name(&self) -> &'static str {
        match self {
            Element::Text(_) => "text",
            Element::Qr(_) => "qr",
            Element::Barcode(_) => "barcode",
            Element::Datamatrix(_) => "datamatrix",
            Element::Image(_) => "image",
            Element::Date(_) => "date",
            Element::Serial(_) => "serial",
            Element::Table(_) => "table",
            Element::Graph(_) => "graph",
            Element::Material(_) => "material",
            Element::Bind(_) => "bind",
        }
    }

    /// Copy with the box origin moved to `(x_mm, y_mm)` (for sub-raster rendering).
    fn with_origin(&self, x_mm: f64, y_mm: f64) -> Self {
        let mut cloned = self.clone();
        match &mut cloned {
            Element::Text(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Qr(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Barcode(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Datamatrix(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Image(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Date(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Serial(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Table(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Graph(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Material(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
            Element::Bind(el) => {
                el.x_mm = x_mm;
                el.y_mm = y_mm;
            }
        }
        cloned
    }
}

/// Draw one element unrotated at its own box.
fn draw_element(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &Element,
    doc: &Document,
    dpi: u32,
    gray: bool,
) -> Result<(), RenderError> {
    match element {
        Element::Text(el) => {
            text::draw_text(canvas, fonts, index, el, &doc.values, dpi)?
        }
        Element::Qr(el) => codes::draw_qr(canvas, index, el, &doc.values, dpi)?,
        Element::Barcode(el) => codes::draw_barcode(canvas, index, el, &doc.values, dpi)?,
        Element::Datamatrix(el) => {
            codes::draw_datamatrix(canvas, index, el, &doc.values, dpi)?
        }
        Element::Image(el) => {
            if gray {
                image_element::draw_image_gray(canvas, index, el, dpi)?
            } else {
                image_element::draw_image(canvas, index, el, dpi)?
            }
        }
        Element::Date(el) => {
            elements::draw_date(canvas, fonts, index, el, &doc.values, dpi)?
        }
        Element::Serial(el) => elements::draw_serial(canvas, fonts, index, el, dpi)?,
        Element::Table(el) => {
            elements::draw_table(canvas, fonts, index, el, &doc.values, dpi)?
        }
        Element::Graph(el) => elements::draw_graph(canvas, index, el, dpi)?,
        Element::Material(el) => {
            elements::draw_material(canvas, fonts, index, el, &doc.values, dpi)?
        }
        Element::Bind(el) => {
            elements::draw_bind(canvas, fonts, index, el, &doc.values, dpi)?
        }
    }
    Ok(())
}

/// Draw an element rotated clockwise around the centre of its box.
///
/// The element is rendered unrotated into a private canvas of its box size,
/// then its dots are rotated a quarter turn (nearest-neighbour, crisp dots)
/// and blended into the label canvas centred on the same point. This matches
/// the editor, where the Konva node is rotated around its centre.
#[allow(clippy::too_many_arguments)]
fn draw_rotated(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &Element,
    doc: &Document,
    dpi: u32,
    gray: bool,
    rotation: u16,
) -> Result<(), RenderError> {
    if !matches!(rotation, 90 | 180 | 270) {
        return Err(RenderError::element(
            index,
            element.kind_name(),
            format!("rotation must be 0, 90, 180 or 270 degrees, got {rotation}"),
        ));
    }
    let (x_mm, y_mm, w_mm, h_mm) = element.geometry();
    // Degenerate alignment boxes (e.g. text with w_mm = 0) still need one dot.
    let min_mm = 25.4 / f64::from(dpi.max(1));
    let rect = Rect::new(x_mm, y_mm, w_mm.max(min_mm), h_mm.max(min_mm), dpi);
    let rw = rect.w.max(1);
    let rh = rect.h.max(1);
    if u64::from(rw as u32) * u64::from(rh as u32) > MAX_DOTS {
        return Err(RenderError::element(
            index,
            element.kind_name(),
            format!("element raster {rw}x{rh} dots exceeds the {MAX_DOTS} dot limit"),
        ));
    }
    let mut sub = Canvas::new(rw as u32, rh as u32);
    let shifted = element.with_origin(0.0, 0.0);
    draw_element(&mut sub, fonts, index, &shifted, doc, dpi, gray)?;

    let (sw, sh) = if rotation == 90 || rotation == 270 {
        (rh, rw)
    } else {
        (rw, rh)
    };
    // Keep the box centre fixed: (rect.x + rw/2, rect.y + rh/2).
    let dx = rect.x + (rw - sw) / 2;
    let dy = rect.y + (rh - sh) / 2;
    let source = sub.luma();
    for sy in 0..rh {
        let row = (sy * rw) as usize;
        for sx in 0..rw {
            let luma = source[row + sx as usize];
            if luma == 255 {
                continue;
            }
            let (qx, qy) = match rotation {
                90 => (rh - 1 - sy, sx),
                180 => (rw - 1 - sx, rh - 1 - sy),
                _ => (sy, rw - 1 - sx),
            };
            canvas.blend_luma(dx + qx, dy + qy, luma);
        }
    }
    Ok(())
}

/// The default resolution used when a document has no `dpi` field.
pub const fn default_dpi() -> u32 {
    DEFAULT_DPI
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_element(rotation: &str) -> Document {
        let json = format!(
            r#"{{"version":1,"width_mm":20,"height_mm":20,"dpi":254,"values":{{}},"elements":[{{"type":"material","x_mm":8,"y_mm":8,"w_mm":8,"h_mm":4,{rotation}"material":"","fill":true,"radius_mm":0}}]}}"#
        );
        Document::from_json_str(&json).unwrap()
    }

    #[test]
    fn rotated_material_keeps_its_centre_and_turns_clockwise() {
        // 254 dpi = 10 px/mm. Upright box: x 80..160, y 80..120.
        let upright = render(&doc_with_element("")).unwrap();
        assert!(upright.pixel(100, 100));
        assert!(!upright.pixel(110, 70));

        let turned = render(&doc_with_element(r#""rotation":90,"#)).unwrap();
        // 90 CW: 8x4 mm becomes 4x8 mm centred at (12, 10) mm: x 100..140, y 60..140.
        assert!(turned.pixel(110, 70));
        assert!(turned.pixel(130, 130));
        assert!(!turned.pixel(85, 100));
        assert!(!turned.pixel(150, 100));

        let half = render(&doc_with_element(r#""rotation":180,"#)).unwrap();
        assert!(half.pixel(100, 100));
        assert!(!half.pixel(100, 70));

        let quarter = render(&doc_with_element(r#""rotation":270,"#)).unwrap();
        // 270 CW: same 4x8 mm box as 90, occupying x 100..140, y 60..140.
        assert!(quarter.pixel(110, 70));
        assert!(!quarter.pixel(85, 100));
    }

    #[test]
    fn rotation_round_trips_and_defaults_to_zero() {
        let doc = doc_with_element("");
        assert_eq!(doc.elements[0].rotation(), 0);
        let doc = doc_with_element(r#""rotation":270,"#);
        assert_eq!(doc.elements[0].rotation(), 270);
    }

    #[test]
    fn unsupported_element_rotation_is_an_error() {
        let doc = doc_with_element(r#""rotation":45,"#);
        let err = render(&doc).unwrap_err().to_string();
        assert!(err.contains("rotation must be 0, 90, 180 or 270"), "{err}");
    }
}
