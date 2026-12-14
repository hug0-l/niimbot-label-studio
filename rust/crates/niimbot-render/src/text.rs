//! Text drawing with a real TrueType font (fontdue).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fontdue::{Font, FontSettings};

use crate::document::{resolve_placeholders, TextAlign, TextElement};
use crate::error::RenderError;
use crate::geometry::{mm_to_px, Rect};
use crate::raster::Canvas;

/// Environment variable that overrides font discovery.
pub const FONT_ENV: &str = "NIIMBOT_RENDER_FONT";

/// Candidate system font paths, in preference order.
fn font_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(path) = std::env::var_os(FONT_ENV) {
        out.push(PathBuf::from(path));
    }
    #[cfg(target_os = "windows")]
    {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let fonts = PathBuf::from(windir).join("Fonts");
        for name in ["arial.ttf", "segoeui.ttf", "tahoma.ttf", "calibri.ttf"] {
            out.push(fonts.join(name));
        }
    }
    #[cfg(target_os = "macos")]
    {
        for path in [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/Library/Fonts/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ] {
            out.push(PathBuf::from(path));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for path in [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        ] {
            out.push(PathBuf::from(path));
        }
    }
    out
}

/// Lazily discovered system font.
fn discover_system_font() -> Option<PathBuf> {
    let candidates = font_candidates();
    for path in &candidates {
        if path.is_file() {
            return Some(path.clone());
        }
    }
    None
}

/// Cached font faces for one render pass.
pub(crate) struct FontCache {
    fonts: HashMap<PathBuf, Font>,
    system: Option<PathBuf>,
    discovery_done: bool,
}

impl FontCache {
    pub(crate) fn new() -> Self {
        Self {
            fonts: HashMap::new(),
            system: None,
            discovery_done: false,
        }
    }

    fn system_font(&mut self) -> Option<PathBuf> {
        if !self.discovery_done {
            self.system = discover_system_font();
            self.discovery_done = true;
        }
        self.system.clone()
    }

    fn load(&mut self, path: &Path) -> Result<&Font, RenderError> {
        if !self.fonts.contains_key(path) {
            let bytes = std::fs::read(path).map_err(|e| {
                RenderError::Font(format!("cannot read font {}: {e}", path.display()))
            })?;
            let font =
                Font::from_bytes(bytes.as_slice(), FontSettings::default()).map_err(|e| {
                    RenderError::Font(format!("cannot parse font {}: {e}", path.display()))
                })?;
            self.fonts.insert(path.to_path_buf(), font);
        }
        Ok(self.fonts.get(path).expect("font was just inserted"))
    }

    /// Font for an element: explicit `font_path`, else the system font.
    fn font_for(&mut self, requested: Option<&Path>) -> Result<&Font, RenderError> {
        match requested {
            Some(path) => self.load(path),
            None => match self.system_font() {
                Some(path) => self.load(&path),
                None => {
                    let searched = font_candidates()
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    Err(RenderError::NoFont { searched })
                }
            },
        }
    }
}

/// Draw a text element.
pub(crate) fn draw_text(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &TextElement,
    values: &std::collections::BTreeMap<String, String>,
    dpi: u32,
) -> Result<(), RenderError> {
    let text = resolve_placeholders(&element.text, values);
    draw_text_str(canvas, fonts, index, element, &text, dpi)
}

/// Smallest size auto fitting will pick, in dots.
pub const MIN_FIT_SIZE_PX: f32 = 1.0;

/// Smallest size the editor picks, in millimetres (its UI minimum).
pub const MIN_FIT_FONT_MM: f32 = 0.8;

/// Line height as a multiple of the font size. Matches the editor's Konva
/// `lineHeight`, so the preview and the printed raster wrap and fit alike.
pub const FIT_LINE_HEIGHT: f32 = 1.15;

/// Binary search iterations for the auto font size (sub-dot precision).
const FIT_ITERATIONS: usize = 24;

/// Advance width of one line at `size_px`.
fn line_width(font: &Font, line: &str, size_px: f32) -> f32 {
    line.chars()
        .map(|ch| font.metrics(ch, size_px).advance_width)
        .sum()
}

/// Greedy word wrap: break at spaces, then by character for overlong words.
/// Explicit `\n` paragraphs are always kept.
pub fn wrap_text(font: &Font, text: &str, max_width: f32, size_px: f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if line_width(font, &candidate, size_px) <= max_width {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if word.is_empty() {
                continue;
            }
            if line_width(font, word, size_px) <= max_width {
                line = word.to_string();
                continue;
            }
            // The word alone is too wide: fill lines character by character.
            let mut chunk = String::new();
            for ch in word.chars() {
                let mut next = chunk.clone();
                next.push(ch);
                if !chunk.is_empty() && line_width(font, &next, size_px) > max_width {
                    out.push(std::mem::take(&mut chunk));
                    chunk.push(ch);
                } else {
                    chunk = next;
                }
            }
            line = chunk;
        }
        out.push(line);
    }
    out
}

/// Largest font size (px) at which `text`, wrapped into the box, still fits.
///
/// The box is in dots. The search runs between one dot ([`MIN_FIT_SIZE_PX`])
/// and `max_size`, so the minimum is always respected; a non-positive box
/// keeps `max_size`. The algorithm (greedy wrap + binary search) is shared
/// with the editor's `fitText`.
pub fn fit_font_size(text: &str, box_w_px: f32, box_h_px: f32, max_size: f32, font: &Font) -> u32 {
    let max_size = max_size.max(MIN_FIT_SIZE_PX);
    let keep_max = || max_size.floor().max(MIN_FIT_SIZE_PX) as u32;
    if text.is_empty()
        || !box_w_px.is_finite()
        || !box_h_px.is_finite()
        || box_w_px <= 0.0
        || box_h_px <= 0.0
    {
        return keep_max();
    }
    let fits = |size: f32| {
        let lines = wrap_text(font, text, box_w_px, size);
        let height = lines.len() as f32 * size * FIT_LINE_HEIGHT;
        height <= box_h_px
            && lines
                .iter()
                .all(|line| line_width(font, line, size) <= box_w_px)
    };
    if fits(max_size) {
        return keep_max();
    }
    let mut low = MIN_FIT_SIZE_PX;
    let mut high = max_size;
    for _ in 0..FIT_ITERATIONS {
        let mid = (low + high) / 2.0;
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    low.floor().max(MIN_FIT_SIZE_PX) as u32
}

/// Fitting as the editor does it: [`fit_font_size`], but never below the
/// editor's 0.8 mm minimum (unless the configured size is already smaller).
fn fit_editor_size(
    text: &str,
    box_w_px: f32,
    box_h_px: f32,
    max_size: f32,
    dpi: u32,
    font: &Font,
) -> u32 {
    let min_px = (mm_to_px(MIN_FIT_FONT_MM as f64, dpi) as f32).min(max_size);
    (fit_font_size(text, box_w_px, box_h_px, max_size, font) as f32)
        .max(min_px)
        .floor() as u32
}

/// Draw already-resolved text with a text element's geometry and font.
pub(crate) fn draw_text_str(
    canvas: &mut Canvas,
    fonts: &mut FontCache,
    index: usize,
    element: &TextElement,
    text: &str,
    dpi: u32,
) -> Result<(), RenderError> {
    if text.is_empty() {
        return Ok(());
    }
    if !element.font_size_mm.is_finite() || element.font_size_mm <= 0.0 {
        return Err(RenderError::element(
            index,
            "text",
            "font_size_mm must be a positive number",
        ));
    }
    let requested_px = mm_to_px(element.font_size_mm, dpi) as f32;
    if requested_px < 1.0 {
        return Err(RenderError::element(
            index,
            "text",
            format!(
                "font_size_mm {} is smaller than one dot at {dpi} dpi",
                element.font_size_mm
            ),
        ));
    }

    let rect = Rect::new(element.x_mm, element.y_mm, element.w_mm, element.h_mm, dpi);

    let font = fonts.font_for(element.font_path.as_deref())?;
    // Fit inside the box when enabled, then wrap with the same greedy
    // algorithm as the editor preview.
    let auto = element.auto_font_size && rect.w > 0 && rect.h > 0;
    let size_px = if auto {
        fit_editor_size(text, rect.w as f32, rect.h as f32, requested_px, dpi, font) as f32
    } else {
        requested_px
    };
    let lines: Vec<String> = if auto {
        wrap_text(font, text, rect.w as f32, size_px)
    } else {
        text.split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect()
    };

    let line_metrics = font.horizontal_line_metrics(size_px).ok_or_else(|| {
        RenderError::element(index, "text", "font has no horizontal line metrics")
    })?;
    let line_height = if auto {
        size_px * FIT_LINE_HEIGHT
    } else {
        line_metrics.ascent - line_metrics.descent + line_metrics.line_gap
    };

    for (line_no, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let width = line_width(font, line, size_px);
        let offset = match element.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (rect.w as f32 - width) / 2.0,
            TextAlign::Right => rect.w as f32 - width,
        };
        let baseline = rect.y as f32 + line_metrics.ascent + line_no as f32 * line_height;
        let mut pen = rect.x as f32 + offset;
        for ch in line.chars() {
            let (metrics, bitmap) = font.rasterize(ch, size_px);
            if metrics.width > 0 && metrics.height > 0 {
                let gx = pen.round() as i64 + metrics.xmin as i64;
                let gy = baseline.round() as i64 - metrics.ymin as i64 - metrics.height as i64;
                for row in 0..metrics.height {
                    for col in 0..metrics.width {
                        let coverage = bitmap[row * metrics.width + col];
                        if coverage > 0 {
                            canvas.blend(gx + col as i64, gy + row as i64, coverage);
                        }
                    }
                }
            }
            pen += metrics.advance_width;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_system_font_on_this_host() {
        // The example-document test needs a font; fail loudly here if the host
        // has none so the cause is obvious.
        assert!(
            discover_system_font().is_some(),
            "no system font found; set {FONT_ENV}"
        );
    }

    /// A real font for the fitting tests (the host always has one, see above).
    fn test_font() -> Font {
        let path = discover_system_font().expect("no system font found");
        let bytes = std::fs::read(&path).expect("font file readable");
        Font::from_bytes(bytes.as_slice(), FontSettings::default()).expect("font parses")
    }

    #[test]
    fn fit_keeps_the_max_size_for_short_text() {
        let font = test_font();
        assert_eq!(fit_font_size("Hi", 400.0, 120.0, 30.0, &font), 30);
    }

    #[test]
    fn fit_shrinks_long_text_and_respects_the_minimum() {
        let font = test_font();
        let long = "The quick brown fox jumps over the lazy dog ".repeat(6);
        let shrunk = fit_font_size(&long, 120.0, 40.0, 30.0, &font);
        assert!(shrunk < 30, "expected a smaller size, got {shrunk}");
        assert!(shrunk >= MIN_FIT_SIZE_PX as u32);
        let tiny = fit_font_size(&long, 1.0, 1.0, 30.0, &font);
        assert_eq!(tiny, MIN_FIT_SIZE_PX as u32);
    }

    #[test]
    fn fit_grows_with_the_box() {
        let font = test_font();
        let text = "Serial number 0001";
        let sizes: Vec<u32> = [60.0, 120.0, 240.0]
            .iter()
            .map(|width| fit_font_size(text, *width, 48.0, 24.0, &font))
            .collect();
        assert!(sizes[0] <= sizes[1] && sizes[1] <= sizes[2]);
        assert_eq!(sizes[2], 24, "wide box keeps the maximum");
    }

    #[test]
    fn editor_fit_never_goes_below_the_ui_minimum() {
        let font = test_font();
        let long = "x".repeat(500);
        // 0.8 mm at 300 dpi is 9 dots; the tiny box cannot fit even that.
        assert_eq!(fit_editor_size(&long, 10.0, 10.0, 30.0, 300, &font), 9);
        // A configured size below the minimum is respected as the cap.
        assert_eq!(fit_editor_size(&long, 10.0, 10.0, 4.0, 300, &font), 4);
    }

    #[test]
    fn wrap_breaks_overlong_words() {
        let font = test_font();
        let lines = wrap_text(&font, "supercalifragilistic", 20.0, 10.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| !line.is_empty()));
    }

    #[test]
    fn wrap_keeps_explicit_lines() {
        let font = test_font();
        assert_eq!(wrap_text(&font, "a\nb", 100.0, 10.0), vec!["a", "b"]);
    }

    #[test]
    fn auto_font_size_renders_inside_the_box() {
        // End-to-end through the document renderer: the fitted text must not
        // spill past the element box.
        let path = discover_system_font().expect("no system font found");
        let json = format!(
            r#"{{
                "width_mm": 30, "height_mm": 20, "dpi": 300,
                "elements": [{{
                    "type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 10, "h_mm": 6,
                    "text": "A rather long caption that must shrink",
                    "font_size_mm": 6, "auto_font_size": true,
                    "font_path": {}
                }}]
            }}"#,
            serde_json::to_string(&path).unwrap()
        );
        let doc = crate::document::Document::from_json_str(&json).unwrap();
        let rendered = crate::render::render(&doc).unwrap();
        let right = crate::geometry::mm_to_px(11.0, 300);
        let bottom = crate::geometry::mm_to_px(8.0, 300);
        let mut outside = 0;
        let mut inside = 0;
        for y in 0..rendered.height_px {
            for x in 0..rendered.width_px {
                if !rendered.pixel(x, y) {
                    continue;
                }
                if x >= right || y >= bottom {
                    outside += 1;
                } else {
                    inside += 1;
                }
            }
        }
        assert_eq!(outside, 0, "auto-fitted text spills out of the box");
        assert!(inside > 0, "auto-fitted text draws nothing");
    }
}
