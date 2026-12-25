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
    /// Clockwise rotation applied to the rendered raster before printing
    /// (0, 90, 180 or 270; default 0). The document keeps the physical label
    /// orientation, so a label designed landscape (long side horizontal) is
    /// rotated 90 or 270 to fit the print head across its short side.
    #[serde(default)]
    pub print_rotation: u16,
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
    /// Formatted date (today unless a value overrides it).
    Date(DateElement),
    /// Auto-incrementing serial number.
    Serial(SerialElement),
    /// Grid of text cells with optional borders.
    Table(TableElement),
    /// Line or bar chart from comma-separated numbers.
    Graph(GraphElement),
    /// Material swatch box with its name.
    Material(MaterialElement),
    /// Text bound to one entry of the document values.
    Bind(BindElement),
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
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Text to draw, may contain `{key}` placeholders and newlines.
    pub text: String,
    /// Font size in millimetres (cap height scale, like the app's `fontSize`).
    pub font_size_mm: f64,
    /// Shrink `font_size_mm` to fit `w_mm` × `h_mm`, wrapping lines (default
    /// false). The app's "Fit text to box" toggle sets this.
    #[serde(default)]
    pub auto_font_size: bool,
    /// Horizontal alignment inside the box.
    #[serde(default)]
    pub align: TextAlign,
    /// Explicit TrueType/OpenType font file. When absent a system font is used.
    #[serde(default)]
    pub font_path: Option<PathBuf>,
    /// Editor font family name (e.g. "Microsoft JhengHei"). A hint for font
    /// discovery when `font_path` is absent; `font_path` selects the exact face.
    #[serde(default)]
    pub font_family: Option<String>,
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
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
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
    /// UPC-A (11 digits, or 12 with the check digit). Encoded as EAN-13 with
    /// a leading zero, which has the same check digit and module layout.
    Upca,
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
            Self::Upca => "upca",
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
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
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
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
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
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Path to a PNG image (relative paths are resolved from the process cwd).
    pub path: PathBuf,
}

fn default_font_size_mm() -> f64 {
    2.5
}

fn default_date_format() -> String {
    "yyyy-MM-dd".to_string()
}

fn default_serial_start() -> f64 {
    1.0
}

fn default_serial_step() -> f64 {
    1.0
}

fn default_serial_pad() -> u8 {
    3
}

fn default_true() -> bool {
    true
}

fn default_radius_mm() -> f64 {
    1.0
}

/// Date element: a formatted date, today by default.
///
/// `format` uses the `yyyy`, `yy`, `MM`, `dd`, `HH`, `mm` and `ss` tokens;
/// `value_key` names a values entry holding the date (`YYYY-MM-DD` or
/// `YYYY-MM-DD HH:MM[:SS]`) so printed output is deterministic.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Alignment box width in mm (0 = no box).
    #[serde(default)]
    pub w_mm: f64,
    /// Alignment box height in mm (reserved).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Format string, default `yyyy-MM-dd`.
    #[serde(default = "default_date_format")]
    pub format: String,
    /// Values key with the date; today (UTC) when absent.
    #[serde(default)]
    pub value_key: Option<String>,
    /// Font size in millimetres.
    #[serde(default = "default_font_size_mm")]
    pub font_size_mm: f64,
    /// Horizontal alignment.
    #[serde(default)]
    pub align: TextAlign,
}

/// One broken-down date, local calendar fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateParts {
    year: i32,
    month: u32,
    day: u32,
    hours: u32,
    minutes: u32,
    seconds: u32,
}

/// Parse `YYYY-MM-DD` or `YYYY-MM-DD HH:MM[:SS]` (a `T` separator works too).
fn parse_date_parts(source: &str) -> Option<DateParts> {
    let source = source.trim();
    let date = source.get(..10)?;
    let mut fields = date.split('-');
    let year: i32 = fields.next()?.parse().ok()?;
    let month: u32 = fields.next()?.parse().ok()?;
    let day: u32 = fields.next()?.parse().ok()?;
    if fields.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut parts = DateParts {
        year,
        month,
        day,
        hours: 0,
        minutes: 0,
        seconds: 0,
    };
    let time = source[10..].trim_start_matches(['T', ' ']);
    if !time.is_empty() {
        let mut fields = time.split(':');
        parts.hours = fields.next()?.parse().ok()?;
        parts.minutes = fields.next().unwrap_or("0").parse().ok()?;
        parts.seconds = fields.next().unwrap_or("0").parse().ok()?;
        if fields.next().is_some() || parts.hours > 23 || parts.minutes > 59 || parts.seconds > 59 {
            return None;
        }
    }
    Some(parts)
}

/// Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        (year + i64::from(month <= 2)) as i32,
        month as u32,
        day as u32,
    )
}

/// Today's date in UTC (the renderer has no timezone database).
fn today_parts() -> DateParts {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    DateParts {
        year,
        month,
        day,
        hours: 0,
        minutes: 0,
        seconds: 0,
    }
}

/// Replace the date tokens left to right; other characters are copied.
fn format_date(format: &str, parts: DateParts) -> String {
    let tokens: [(&str, String); 7] = [
        ("yyyy", parts.year.to_string()),
        ("yy", format!("{:02}", parts.year.rem_euclid(100))),
        ("MM", format!("{:02}", parts.month)),
        ("dd", format!("{:02}", parts.day)),
        ("HH", format!("{:02}", parts.hours)),
        ("mm", format!("{:02}", parts.minutes)),
        ("ss", format!("{:02}", parts.seconds)),
    ];
    let mut out = String::with_capacity(format.len());
    let mut rest = format;
    while !rest.is_empty() {
        match tokens.iter().find(|(name, _)| rest.starts_with(name)) {
            Some((name, value)) => {
                out.push_str(value);
                rest = &rest[name.len()..];
            }
            None => {
                let ch = rest.chars().next().expect("rest is not empty");
                out.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
    }
    out
}

impl DateElement {
    /// The formatted date: `value_key` when it resolves, today (UTC) otherwise.
    pub fn text(&self, values: &BTreeMap<String, String>) -> String {
        let parts = self
            .value_key
            .as_ref()
            .and_then(|key| values.get(key))
            .and_then(|source| parse_date_parts(source))
            .unwrap_or_else(today_parts);
        format_date(&self.format, parts)
    }
}

/// Serial number element: `prefix` + padded number + `suffix`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Alignment box width in mm (0 = no box).
    #[serde(default)]
    pub w_mm: f64,
    /// Alignment box height in mm (reserved).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// First number of the series.
    #[serde(default = "default_serial_start")]
    pub start: f64,
    /// Increment between labels of a batch.
    #[serde(default = "default_serial_step")]
    pub step: f64,
    /// Zero-pad width (0 = no padding).
    #[serde(default = "default_serial_pad")]
    pub pad: u8,
    /// Text before the number.
    #[serde(default)]
    pub prefix: String,
    /// Text after the number.
    #[serde(default)]
    pub suffix: String,
    /// Font size in millimetres.
    #[serde(default = "default_font_size_mm")]
    pub font_size_mm: f64,
    /// Horizontal alignment.
    #[serde(default)]
    pub align: TextAlign,
}

/// Plain number text: integers without a decimal part, others trimmed.
pub fn number_text(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value.fract() == 0.0 {
        return format!("{}", value as i64);
    }
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Zero-pad a number to `pad` digits (the sign stays in front).
pub fn pad_number(value: f64, pad: u8) -> String {
    let text = number_text(value);
    let pad = pad as usize;
    if pad == 0 || text.len() >= pad {
        return text;
    }
    match text.strip_prefix('-') {
        Some(rest) => format!("-{rest:0>pad$}"),
        None => format!("{text:0>pad$}"),
    }
}

impl SerialElement {
    /// The serial text for one label of the series (`index` starts at 0).
    pub fn text(&self, index: usize) -> String {
        let value = self.start + self.step * index as f64;
        format!(
            "{}{}{}",
            self.prefix,
            pad_number(value, self.pad),
            self.suffix
        )
    }
}

/// Table element: a grid of text cells with optional borders.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    #[serde(default)]
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Row-major cell text; rows may have different lengths.
    #[serde(default)]
    pub cells: Vec<Vec<String>>,
    /// Draw the cell borders.
    #[serde(default = "default_true")]
    pub border: bool,
    /// Font size in millimetres.
    #[serde(default = "default_font_size_mm")]
    pub font_size_mm: f64,
}

impl TableElement {
    /// (rows, widest row) of the cell matrix.
    pub fn dimensions(&self) -> (usize, usize) {
        (
            self.cells.len(),
            self.cells.iter().map(Vec::len).max().unwrap_or(0),
        )
    }
}

/// Graph style: connected line or filled bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphKind {
    /// Polyline through the points.
    Line,
    /// One bar per point.
    #[default]
    Bar,
}

/// Graph element: a line or bar chart from comma-separated numbers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    #[serde(default)]
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Chart style, default bar.
    #[serde(default)]
    pub kind: GraphKind,
    /// Comma-separated numbers.
    #[serde(default)]
    pub points: String,
}

impl GraphElement {
    /// Parse `points`; the first bad token is reported.
    pub fn numbers(&self) -> Result<Vec<f64>, String> {
        let mut out = Vec::new();
        for token in self.points.split(',') {
            let text = token.trim();
            if text.is_empty() {
                continue;
            }
            let value: f64 = text
                .parse()
                .map_err(|_| format!("{text:?} is not a number"))?;
            if !value.is_finite() {
                return Err(format!("{text:?} is not a finite number"));
            }
            out.push(value);
        }
        Ok(out)
    }
}

/// Material element: a swatch box labelled with a material name.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Box width in mm (must be > 0).
    #[serde(default)]
    pub w_mm: f64,
    /// Box height in mm (must be > 0).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Material name, may contain `{key}` placeholders.
    #[serde(default)]
    pub material: String,
    /// Fill the box instead of drawing only its outline.
    #[serde(default)]
    pub fill: bool,
    /// Corner radius in millimetres.
    #[serde(default = "default_radius_mm")]
    pub radius_mm: f64,
    /// Font size of the label in millimetres.
    #[serde(default = "default_font_size_mm")]
    pub font_size_mm: f64,
}

/// Value-bound text element: draws one entry of the document values.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindElement {
    /// Left edge in mm.
    pub x_mm: f64,
    /// Top edge in mm.
    pub y_mm: f64,
    /// Alignment box width in mm (0 = no box).
    #[serde(default)]
    pub w_mm: f64,
    /// Alignment box height in mm (reserved).
    #[serde(default)]
    pub h_mm: f64,
    /// Clockwise rotation of the element around its centre in degrees
    /// (0, 90, 180 or 270; default 0).
    #[serde(default)]
    pub rotation: u16,
    /// Values key to display.
    #[serde(default)]
    pub key: String,
    /// Font size in millimetres.
    #[serde(default = "default_font_size_mm")]
    pub font_size_mm: f64,
    /// Horizontal alignment.
    #[serde(default)]
    pub align: TextAlign,
}

impl BindElement {
    /// The bound value, or an empty string for a missing key.
    pub fn text(&self, values: &BTreeMap<String, String>) -> String {
        values.get(&self.key).cloned().unwrap_or_default()
    }
}

/// Resolve `{key}` placeholders from `values`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_roundtrip_from_epoch_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(10_957), (2000, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        // 2024 is a leap year: 2024-02-29 is day 19782.
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn date_parts_parse_iso_forms() {
        let parts = parse_date_parts("2026-12-14").unwrap();
        assert_eq!((parts.year, parts.month, parts.day), (2026, 12, 14));
        assert_eq!((parts.hours, parts.minutes, parts.seconds), (0, 0, 0));
        let with_time = parse_date_parts("2026-01-02 03:04:05").unwrap();
        assert_eq!(
            (with_time.hours, with_time.minutes, with_time.seconds),
            (3, 4, 5)
        );
        assert_eq!(parse_date_parts("2026-01-02T03:04").unwrap().minutes, 4);
        // Malformed input falls back to today at the call site.
        assert!(parse_date_parts("14/12/2026").is_none());
        assert!(parse_date_parts("2026-13-01").is_none());
        assert!(parse_date_parts("2026-01-01 25:00").is_none());
        assert!(parse_date_parts("short").is_none());
    }

    #[test]
    fn date_tokens_replace_left_to_right() {
        let parts = DateParts {
            year: 2026,
            month: 3,
            day: 7,
            hours: 9,
            minutes: 5,
            seconds: 2,
        };
        assert_eq!(format_date("yyyy-MM-dd", parts), "2026-03-07");
        assert_eq!(format_date("dd.MM.yy", parts), "07.03.26");
        assert_eq!(format_date("HH:mm:ss", parts), "09:05:02");
        // Unknown characters (and longer words) are copied verbatim.
        assert_eq!(format_date("yyyy/MM/dd ?", parts), "2026/03/07 ?");
    }

    #[test]
    fn date_element_uses_value_override_or_today() {
        let values = BTreeMap::from([("d".to_string(), "2020-05-06".to_string())]);
        let element = DateElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 0.0,
            h_mm: 0.0,
            rotation: 0,
            format: "yyyy-MM-dd".to_string(),
            value_key: Some("d".to_string()),
            font_size_mm: 2.5,
            align: TextAlign::Left,
        };
        assert_eq!(element.text(&values), "2020-05-06");
        let without_key = DateElement {
            value_key: None,
            ..element.clone()
        };
        assert_eq!(without_key.text(&values).len(), 10, "today is yyyy-MM-dd");
    }

    #[test]
    fn serial_numbers_pad_and_step() {
        assert_eq!(number_text(3.0), "3");
        assert_eq!(number_text(1.5), "1.5");
        assert_eq!(number_text(1.0 / 3.0), "0.333333");
        assert_eq!(pad_number(7.0, 3), "007");
        assert_eq!(pad_number(-7.0, 3), "-007");
        assert_eq!(pad_number(1234.0, 3), "1234");
        assert_eq!(pad_number(7.0, 0), "7");

        let serial = SerialElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 0.0,
            h_mm: 0.0,
            rotation: 0,
            start: 10.0,
            step: 2.0,
            pad: 4,
            prefix: "SN-".to_string(),
            suffix: "A".to_string(),
            font_size_mm: 2.5,
            align: TextAlign::Left,
        };
        assert_eq!(serial.text(0), "SN-0010A");
        assert_eq!(serial.text(3), "SN-0016A");
    }

    #[test]
    fn graph_numbers_skip_empty_tokens_and_report_bad_ones() {
        let graph = |points: &str| GraphElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 10.0,
            h_mm: 10.0,
            rotation: 0,
            kind: GraphKind::Bar,
            points: points.to_string(),
        };
        assert_eq!(graph("1, 2,, 3").numbers().unwrap(), vec![1.0, 2.0, 3.0]);
        assert!(graph("1, x").numbers().unwrap_err().contains("\"x\""));
        assert!(graph("1, NaN").numbers().is_err());
    }

    #[test]
    fn table_dimensions_tolerate_ragged_rows() {
        let table = TableElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 10.0,
            h_mm: 10.0,
            rotation: 0,
            cells: vec![vec!["a".into(), "b".into()], vec!["c".into()]],
            border: true,
            font_size_mm: 2.0,
        };
        assert_eq!(table.dimensions(), (2, 2));
    }
}
