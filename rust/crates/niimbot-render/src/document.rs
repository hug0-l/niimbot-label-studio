//! The label document model: the JSON schema consumed by [`crate::render`].
//!
//! All coordinates and sizes are millimetres with a top-left origin. Every
//! string field (`text`, `data`) supports `{key}` placeholders that are
//! resolved from the document's `values` map; unknown keys stay literal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::RenderError;

/// Default resolution when the document does not carry a `dpi` field.
///
/// 300 dpi is the D11 Pro / D110 class head; pass 203 for D11/D110-class
/// 203 dpi printers (or set `"dpi": 203` in the document).
pub const DEFAULT_DPI: u32 = 300;

/// Schema version this crate was written against.
pub const SCHEMA_VERSION: u32 = 1;

fn default_version() -> u32 {
    SCHEMA_VERSION
}

/// A complete label document.
///
/// ```json
/// {
///   "version": 1, "width_mm": 12.0, "height_mm": 10.0, "dpi": 300,
///   "values": {"value": "NIIM-001"},
///   "elements": [ ... ]
/// }
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Schema version; currently informational (only version 1 is defined).
    #[serde(default = "default_version")]
    pub version: u32,
    /// Label width in millimetres.
    pub width_mm: f64,
    /// Label height in millimetres.
    pub height_mm: f64,
    /// Target resolution. Defaults to [`DEFAULT_DPI`] when absent.
    #[serde(default)]
    pub dpi: Option<u32>,
    /// Values substituted into `{key}` placeholders.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// Draw order: first element is drawn first (bottom), later ones on top.
    #[serde(default)]
    pub elements: Vec<Element>,
}

impl Document {
    /// Parse a document from JSON text.
    pub fn from_json_str(json: &str) -> Result<Self, RenderError> {
        Ok(serde_json::from_str(json)?)
    }

    /// Read and parse a document from a JSON file.
    pub fn from_json_file(path: impl AsRef<Path>) -> Result<Self, RenderError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_json_str(&text)
    }

    /// Resolution to use: the document's `dpi`, or [`DEFAULT_DPI`].
    pub fn effective_dpi(&self) -> u32 {
        self.dpi.unwrap_or(DEFAULT_DPI)
    }
}

/// One drawable element. The `type` tag selects the variant.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Element {
    /// Text rendered with a TrueType font.
    Text(TextElement),
    /// QR code.
    Qr(QrElement),
    /// 1D barcode.
    Barcode(BarcodeElement),
    /// Data Matrix (ECC 200).
    Datamatrix(DataMatrixElement),
    /// Raster image, thresholded to 1 bit.
    Image(ImageElement),
}

/// Horizontal text alignment inside the element box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    /// Anchor at the left edge of the box.
    #[default]
    Left,
    /// Centre inside the box.
    Center,
    /// Anchor at the right edge of the box.
    Right,
}

/// Text element.
///
/// `w_mm`/`h_mm` are the alignment box (default 0); `font_path` overrides the
/// automatically discovered system font.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Alignment box width in mm (0 = no box).
    #[serde(default)]
    pub w_mm: f64,
    /// Alignment box height in mm (reserved; vertical alignment is top).
    #[serde(default)]
    pub h_mm: f64,
    /// Text to draw, may contain `{key}` placeholders and newlines.
    pub text: String,
    /// Font size in millimetres (cap height scale, like the app's `fontSize`).
    pub font_size_mm: f64,
    /// Horizontal alignment inside the box.
    #[serde(default)]
    pub align: TextAlign,
    /// Explicit TrueType/OpenType font file. When absent a system font is used.
    #[serde(default)]
    pub font_path: Option<PathBuf>,
}

/// QR error-correction level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum EcLevel {
    /// 7 % recovery.
    L,
    /// 15 % recovery (default).
    #[default]
    M,
    /// 25 % recovery.
    Q,
    /// 30 % recovery.
    H,
}

/// QR code element. The code is scaled to the smaller box side and centred.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QrElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    pub h_mm: f64,
    /// Payload, may contain `{key}` placeholders.
    pub data: String,
    /// Error-correction level, default M.
    #[serde(default)]
    pub ec: EcLevel,
}

/// Supported 1D symbologies.
///
/// The canonical JSON names are the lowercase variant names (`gs1128`,
/// `upce`, `code93`, `itf14`, ...); the GS1-style spellings (`gs1-128`,
/// `gs1_128`, `upc-e`, `code-93`, `itf-14`) are accepted as aliases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Symbology {
    /// Code 128 (full ASCII).
    Code128,
    /// GS1-128 (Code 128 with FNC1). Accepts GS1 AI notation such as
    /// `(01)12345678901231(10)ABC`.
    #[serde(rename = "gs1128", alias = "gs1-128", alias = "gs1_128")]
    Gs1128,
    /// EAN-13 (12 or 13 digits).
    Ean13,
    /// EAN-8 (7 or 8 digits).
    Ean8,
    /// UPC-E (6 digits, or 7/8 digits with the check digit).
    #[serde(rename = "upce", alias = "upc-e")]
    Upce,
    /// Code 39.
    Code39,
    /// Code 93 (the C and K checksums are appended automatically).
    #[serde(rename = "code93", alias = "code-93")]
    Code93,
    /// Interleaved 2 of 5.
    Itf,
    /// ITF-14 (13 or 14 digits; the GS1 check digit is verified or appended).
    #[serde(rename = "itf14", alias = "itf-14")]
    Itf14,
    /// Codabar (start/stop A-D are added when missing).
    Codabar,
    /// PDF417. Declared for schema compatibility; not encoded yet.
    Pdf417,
}

impl Symbology {
    /// Stable name used in error messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Code128 => "code128",
            Self::Gs1128 => "gs1_128",
            Self::Ean13 => "ean13",
            Self::Ean8 => "ean8",
            Self::Upce => "upce",
            Self::Code39 => "code39",
            Self::Code93 => "code93",
            Self::Itf => "itf",
            Self::Itf14 => "itf14",
            Self::Codabar => "codabar",
            Self::Pdf417 => "pdf417",
        }
    }
}

/// 1D barcode element. Bars fill the whole box height.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarcodeElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    pub h_mm: f64,
    /// Symbology.
    pub sym: Symbology,
    /// Payload, may contain `{key}` placeholders.
    pub data: String,
}

/// Data Matrix element. The symbol is scaled into the box preserving aspect.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataMatrixElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    pub h_mm: f64,
    /// Payload, may contain `{key}` placeholders.
    pub data: String,
}

/// Image element. The image is scaled into the box preserving aspect and
/// thresholded to 1 bit. A missing file is skipped (it does not fail the
/// render); an existing but undecodable file is an error.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    pub h_mm: f64,
    /// Path to a PNG image (relative paths are resolved from the process cwd).
    pub path: PathBuf,
}

/// Resolve `{key}` placeholders from `values`.
///
/// Unknown keys are left literal (`{other}` stays `{other}`), an unclosed
/// brace is left untouched, and every occurrence is replaced.
///
/// ```
/// use std::collections::BTreeMap;
/// use niimbot_render::resolve_placeholders;
///
/// let values = BTreeMap::from([("value".to_string(), "NIIM-001".to_string())]);
/// assert_eq!(resolve_placeholders("{value}/{missing}", &values), "NIIM-001/{missing}");
/// ```
pub fn resolve_placeholders(template: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let key = &after[..close];
                if let Some(value) = values.get(key) {
                    out.push_str(value);
                    rest = &after[close + 1..];
                    continue;
                }
                // Unknown key: keep the brace and keep scanning after it, so
                // the rest of `{key}` is copied verbatim.
                out.push('{');
                rest = after;
            }
            None => {
                // No closing brace: emit the rest verbatim.
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
