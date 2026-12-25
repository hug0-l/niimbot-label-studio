//! NIIMBOT label rendering.
//!
//! Turns a millimetre-based JSON label document into the printer's 1-bit
//! bitmap: packed rows, MSB first, `ceil(width_px / 8)` bytes per row, 1 = a
//! black dot.
//!
//! The geometry matches the verified native renderer
//! (`analysis/label_design.md`): `dots = round(mm * dpi / 25.4)`.
//!
//! # Example
//!
//! ```
//! use niimbot_render::{render, Document};
//!
//! let json = r#"{
//!   "version": 1, "width_mm": 12.0, "height_mm": 10.0, "dpi": 300,
//!   "values": {"value": "NIIM-001"},
//!   "elements": [
//!     {"type": "qr", "x_mm": 1.2, "y_mm": 3.2, "w_mm": 9.6, "h_mm": 6.4,
//!      "data": "{value}", "ec": "M"}
//!   ]
//! }"#;
//! let doc = Document::from_json_str(json)?;
//! let rendered = render(&doc)?;
//! assert_eq!((rendered.width_px, rendered.height_px), (142, 118));
//! assert_eq!(rendered.rows.len(), 118);
//! assert!(rendered.ink_count() > 0);
//! # Ok::<(), niimbot_render::RenderError>(())
//! ```
//!
//! # Supported elements
//!
//! * `text` - real TrueType font (fontdue), `font_path` or a discovered system
//!   font, horizontal alignment, multiline text.
//! * `qr` - QR code with L/M/Q/H error correction.
//! * `barcode` - code128, gs1_128, ean13, ean8, upce, code39, code93, itf,
//!   itf14, codabar and the stacked 2D pdf417.
//! * `datamatrix` - Data Matrix ECC 200.
//! * `image` - PNG, fit into the box preserving aspect and thresholded.
//! * `date` - formatted date, today unless a `value_key` overrides it.
//! * `serial` - zero-padded serial number with prefix/suffix.
//! * `table` - cell grid with optional borders.
//! * `graph` - line or bar chart from comma-separated numbers.
//! * `material` - material swatch box with its name.
//! * `bind` - text bound to one entry of `values`.
//!
//! `{key}` placeholders in `text`/`data` come from the document's `values`
//! map; unknown keys are left literal.
//!
//! # 16-level grayscale
//!
//! [`render_gray`] composes the same document on an 8-bit luminance canvas and
//! quantizes it to the printer's 4-bit "V16" levels with error diffusion
//! ([`gray::quantize_luminance`]). [`GrayRendered`] packs two dots per byte and
//! splits into `0x8d` row payloads.

#![forbid(unsafe_code)]

mod codes;
mod elements;
mod error;
mod image_element;
mod pdf417;
mod pdf417_tables;
mod text;

pub mod document;
pub mod geometry;
pub mod gray;
pub mod raster;
pub mod render;

pub use document::{
    number_text, pad_number, resolve_placeholders, BarcodeElement, BindElement, DataMatrixElement,
    DateElement, Document, EcLevel, Element, GraphElement, GraphKind, ImageElement,
    MaterialElement, QrElement, SerialElement, Symbology, TableElement, TextAlign, TextElement,
    DEFAULT_DPI, SCHEMA_VERSION,
};
pub use error::RenderError;
pub use geometry::{mm_to_px, px_to_mm, row_stride, MM_PER_INCH};
pub use gray::{
    pack_levels, quantize_luminance, GrayRendered, GrayRowPayload, GRAY_KERNEL, GRAY_LEVELS,
};
pub use raster::Rendered;
pub use render::{
    default_dpi, render, render_gray, render_gray_with_dpi, render_to_png, render_with_dpi,
};
