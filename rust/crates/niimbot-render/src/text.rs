//! Text drawing with a real TrueType font (fontdue).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fontdue::{Font, FontSettings, LineMetrics, Metrics};

use crate::document::{resolve_placeholders, TextAlign, TextElement};
use crate::error::RenderError;
use crate::geometry::{mm_to_px, Rect};
use crate::raster::Canvas;

/// Environment variable that overrides font discovery.
pub const FONT_ENV: &str = "NIIMBOT_RENDER_FONT";
/// Environment variable that overrides the CJK fallback font.
pub const CJK_FONT_ENV: &str = "NIIMBOT_RENDER_CJK_FONT";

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

/// CJK-capable fallback fonts, used for characters the primary font lacks
/// (e.g. Chinese text rendered with Arial). `fontdue` parses face 0 of a TTC.
fn cjk_font_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(path) = std::env::var_os(CJK_FONT_ENV) {
        out.push(PathBuf::from(path));
    }
    #[cfg(target_os = "windows")]
    {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let fonts = PathBuf::from(windir).join("Fonts");
        for name in [
            "msjh.ttc",     // Microsoft JhengHei (Traditional Chinese)
            "msyh.ttc",     // Microsoft YaHei (Simplified Chinese)
            "mingliu.ttc",  // MingLiU
            "simsun.ttc",   // SimSun
            "msjhbd.ttc",   // Microsoft JhengHei Bold
        ] {
            out.push(fonts.join(name));
        }
    }
    #[cfg(target_os = "macos")]
    {
        for path in [
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/Supplemental/Songti.ttc",
            "/Library/Fonts/Arial Unicode.ttf",
        ] {
            out.push(PathBuf::from(path));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for path in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        ] {
            out.push(PathBuf::from(path));
        }
    }
    out
}

fn discover_cjk_font() -> Option<PathBuf> {
    cjk_font_candidates()
        .into_iter()
        .find(|path| path.is_file())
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
    fonts: HashMap<PathBuf, Rc<Font>>,
    system: Option<PathBuf>,
    discovery_done: bool,
    cjk: Option<PathBuf>,
    cjk_done: bool,
}

impl FontCache {
    pub(crate) fn new() -> Self {
        Self {
            fonts: HashMap::new(),
            system: None,
            discovery_done: false,
            cjk: None,
            cjk_done: false,
        }
    }

    fn system_font(&mut self) -> Option<PathBuf> {
        if !self.discovery_done {
            self.system = discover_system_font();
            self.discovery_done = true;
        }
        self.system.clone()
    }

    fn cjk_path(&mut self) -> Option<PathBuf> {
        if !self.cjk_done {
            self.cjk = discover_cjk_font();
            self.cjk_done = true;
        }
        self.cjk.clone()
    }

    fn load(&mut self, path: &Path) -> Result<Rc<Font>, RenderError> {
        if let Some(font) = self.fonts.get(path) {
            return Ok(Rc::clone(font));
        }
        let bytes = std::fs::read(path)
            .map_err(|e| RenderError::Font(format!("cannot read font {}: {e}", path.display())))?;
        let font = Font::from_bytes(bytes.as_slice(), FontSettings::default())
            .map_err(|e| RenderError::Font(format!("cannot parse font {}: {e}", path.display())))?;
        let font = Rc::new(font);
        self.fonts.insert(path.to_path_buf(), Rc::clone(&font));
        Ok(font)
    }

    /// Map common editor font family names to installed font files, so a
    /// family chosen without an explicit `font_path` still selects that face.
    fn family_font_candidates(family: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let key = family.trim().to_ascii_lowercase();
        if key.is_empty() {
            return out;
        }
        #[cfg(target_os = "windows")]
        {
            let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
            let fonts = PathBuf::from(windir).join("Fonts");
            let names: &[&str] = match key.as_str() {
                "arial" => &["arial.ttf"],
                "segoe ui" => &["segoeui.ttf"],
                "microsoft jhenghei" => &["msjh.ttc", "msjhbd.ttc"],
                "microsoft yahei" => &["msyh.ttc"],
                "noto sans tc" => &["NotoSansTC-Regular.ttf", "NotoSansTC-VF.ttf"],
                "tahoma" => &["tahoma.ttf"],
                "calibri" => &["calibri.ttf"],
                "times new roman" => &["times.ttf"],
                "courier new" => &["cour.ttf"],
                "mingliu" => &["mingliu.ttc"],
                "simsun" => &["simsun.ttc"],
                _ => &[],
            };
            for name in names {
                out.push(fonts.join(name));
            }
        }
        #[cfg(target_os = "macos")]
        {
            let names: &[&str] = match key.as_str() {
                "arial" => &[
                    "/System/Library/Fonts/Supplemental/Arial.ttf",
                    "/Library/Fonts/Arial.ttf",
                ],
                "pingfang tc" | "pingfang sc" => &["/System/Library/Fonts/PingFang.ttc"],
                "helvetica" => &["/System/Library/Fonts/Helvetica.ttc"],
                "noto sans tc" => &["/Library/Fonts/NotoSansTC-Regular.ttf"],
                _ => &[],
            };
            out.extend(names.iter().map(PathBuf::from));
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let names: &[&str] = match key.as_str() {
                "noto sans tc" | "noto sans" => &[
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                ],
                "dejavu sans" => &[
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/TTF/DejaVuSans.ttf",
                ],
                "liberation sans" => &[
                    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                ],
                _ => &[],
            };
            out.extend(names.iter().map(PathBuf::from));
        }
        out
    }

    fn discover_family_font(family: &str) -> Option<PathBuf> {
        Self::family_font_candidates(family)
            .into_iter()
            .find(|path| path.is_file())
    }

    /// Primary font plus, when the text needs glyphs the primary font lacks
    /// (CJK, symbols), a CJK-capable fallback face.
    fn font_set(
        &mut self,
        requested: Option<&Path>,
        family: Option<&str>,
        text: &str,
    ) -> Result<FontSet, RenderError> {
        let path = match requested {
            Some(path) => path.to_path_buf(),
            None => family
                .and_then(Self::discover_family_font)
                .or_else(|| self.system_font())
                .ok_or_else(|| {
                    let searched = font_candidates()
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    RenderError::NoFont { searched }
                })?,
        };
        let primary = self.load(&path)?;
        let missing = text
            .chars()
            .any(|ch| !ch.is_control() && !ch.is_whitespace() && !primary.has_glyph(ch));
        let fallback = if missing {
            match self.cjk_path() {
                Some(cjk_path) if cjk_path != path => self.load(&cjk_path).ok(),
                _ => None,
            }
        } else {
            None
        };
        Ok(FontSet { primary, fallback })
    }
}

/// Per-character font dispatch: the primary face when it has the glyph,
/// otherwise the CJK fallback face.
pub struct FontSet {
    primary: Rc<Font>,
    fallback: Option<Rc<Font>>,
}

impl FontSet {
    fn for_char(&self, ch: char) -> &Font {
        if self.primary.has_glyph(ch) {
            return &self.primary;
        }
        if let Some(fallback) = &self.fallback {
            if fallback.has_glyph(ch) {
                return fallback;
            }
        }
        &self.primary
    }
}

/// Metrics and rasterization for either a single [`Font`] or a [`FontSet`].
pub trait GlyphFont {
    fn metrics(&self, ch: char, px: f32) -> Metrics;
    fn rasterize(&self, ch: char, px: f32) -> (Metrics, Vec<u8>);
    fn horizontal_line_metrics(&self, px: f32) -> Option<LineMetrics>;
}

impl GlyphFont for Font {
    fn metrics(&self, ch: char, px: f32) -> Metrics {
        Font::metrics(self, ch, px)
    }

    fn rasterize(&self, ch: char, px: f32) -> (Metrics, Vec<u8>) {
        Font::rasterize(self, ch, px)
    }

    fn horizontal_line_metrics(&self, px: f32) -> Option<LineMetrics> {
        Font::horizontal_line_metrics(self, px)
    }
}

impl GlyphFont for FontSet {
    fn metrics(&self, ch: char, px: f32) -> Metrics {
        self.for_char(ch).metrics(ch, px)
    }

    fn rasterize(&self, ch: char, px: f32) -> (Metrics, Vec<u8>) {
        self.for_char(ch).rasterize(ch, px)
    }

    fn horizontal_line_metrics(&self, px: f32) -> Option<LineMetrics> {
        self.primary.horizontal_line_metrics(px)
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
/// `lineHeight` (1.15) for every text element, so the preview and the printed
/// raster wrap and space lines alike — auto-fitted and fixed-size text.
pub const FIT_LINE_HEIGHT: f32 = 1.15;

/// Binary search iterations for the auto font size (sub-dot precision).
const FIT_ITERATIONS: usize = 24;

/// Advance width of one line at `size_px`.
fn line_width<F: GlyphFont + ?Sized>(font: &F, line: &str, size_px: f32) -> f32 {
    line.chars()
        .map(|ch| font.metrics(ch, size_px).advance_width)
        .sum()
}

/// Greedy word wrap of one paragraph (no `\n`): break at spaces, then by
/// character for overlong words.
fn wrap_paragraph<F: GlyphFont + ?Sized>(
    font: &F,
    paragraph: &str,
    max_width: f32,
    size_px: f32,
) -> Vec<String> {
    if paragraph.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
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
    out
}

/// Greedy word wrap: break at spaces, then by character for overlong words.
/// Explicit `\n` paragraphs are always kept.
pub fn wrap_text<F: GlyphFont + ?Sized>(
    font: &F,
    text: &str,
    max_width: f32,
    size_px: f32,
) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        out.extend(wrap_paragraph(font, paragraph, max_width, size_px));
    }
    out
}

/// Wrap text into a fixed-width box like the editor (Konva `wrap="word"` plus
/// its fixed-height rule).
///
/// Konva wraps a long paragraph completely — even past the box height — but
/// once the lines already placed reach `max_height`, it stops at the next
/// paragraph boundary (later `\n` paragraphs are not drawn). `max_height`
/// `None` disables that cut.
pub fn wrap_text_box<F: GlyphFont + ?Sized>(
    font: &F,
    text: &str,
    max_width: f32,
    size_px: f32,
    max_height: Option<f32>,
) -> Vec<String> {
    let mut out = Vec::new();
    let line_height = size_px * FIT_LINE_HEIGHT;
    for (index, paragraph) in text.split('\n').enumerate() {
        if index > 0 {
            if let Some(limit) = max_height {
                if (out.len() as f32 + 1.0) * line_height > limit {
                    break;
                }
            }
        }
        out.extend(wrap_paragraph(font, paragraph, max_width, size_px));
    }
    out
}

/// Largest font size (px) at which `text`, wrapped into the box, still fits.
///
/// The box is in dots. The search runs between one dot ([`MIN_FIT_SIZE_PX`])
/// and `max_size`, so the minimum is always respected; a non-positive box
/// keeps `max_size`. The algorithm (greedy wrap + binary search) is shared
/// with the editor's `fitText`.
pub fn fit_font_size<F: GlyphFont + ?Sized>(
    text: &str,
    box_w_px: f32,
    box_h_px: f32,
    max_size: f32,
    font: &F,
) -> u32 {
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
fn fit_editor_size<F: GlyphFont + ?Sized>(
    text: &str,
    box_w_px: f32,
    box_h_px: f32,
    max_size: f32,
    dpi: u32,
    font: &F,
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

    let font = fonts.font_set(
        element.font_path.as_deref(),
        element.font_family.as_deref(),
        text,
    )?;
    // Fit inside the box when enabled, then wrap with the same greedy
    // algorithm as the editor preview (Konva `wrap="word"` wraps fixed-size
    // text too). Lines use the editor's 1.15 line height in both modes.
    let auto = element.auto_font_size && rect.w > 0 && rect.h > 0;
    let size_px = if auto {
        fit_editor_size(text, rect.w as f32, rect.h as f32, requested_px, dpi, &font) as f32
    } else {
        requested_px
    };
    let lines: Vec<String> = if rect.w > 0 {
        wrap_text_box(
            &font,
            text,
            rect.w as f32,
            size_px,
            (rect.h > 0).then(|| rect.h as f32),
        )
    } else {
        text.split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect()
    };

    let line_metrics = font.horizontal_line_metrics(size_px).ok_or_else(|| {
        RenderError::element(index, "text", "font has no horizontal line metrics")
    })?;
    let line_height = size_px * FIT_LINE_HEIGHT;

    for (line_no, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let width = line_width(&font, line, size_px);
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
    fn wrap_text_box_drops_paragraphs_past_the_box_height() {
        let font = test_font();
        // Line height is 1.15 * 10 = 11.5 px; a 25 px box holds two lines, so
        // the third explicit paragraph is dropped (Konva's fixed-height rule).
        let lines = wrap_text_box(&font, "one\ntwo\nthree", 400.0, 10.0, Some(25.0));
        assert_eq!(lines, vec!["one", "two"]);
        // Without a height limit every paragraph stays.
        assert_eq!(wrap_text_box(&font, "one\ntwo\nthree", 400.0, 10.0, None).len(), 3);
    }

    #[test]
    fn fixed_size_text_wraps_inside_the_box_like_the_editor() {
        // Non-auto text used to print as a single unwrapped line that ran off
        // the label; it must wrap at the box width like Konva `wrap="word"`.
        let path = discover_system_font().expect("no system font found");
        let json = format!(
            r#"{{
                "width_mm": 40, "height_mm": 12, "dpi": 300,
                "elements": [{{
                    "type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 18, "h_mm": 8,
                    "text": "The quick brown fox jumps over the lazy dog",
                    "font_size_mm": 2.4, "font_path": {}
                }}]
            }}"#,
            serde_json::to_string(&path).unwrap()
        );
        let doc = crate::document::Document::from_json_str(&json).unwrap();
        let rendered = crate::render::render(&doc).unwrap();
        let right = crate::geometry::mm_to_px(19.0, 300) + 1; // glyph bearings
        let mut outside = 0;
        let mut rows = std::collections::BTreeSet::new();
        for y in 0..rendered.height_px {
            for x in 0..rendered.width_px {
                if rendered.pixel(x, y) {
                    if x > right {
                        outside += 1;
                    }
                    rows.insert(y);
                }
            }
        }
        assert_eq!(outside, 0, "fixed-size text runs past the box width");
        assert!(
            rows.len() > 40,
            "expected several wrapped lines, ink rows {}",
            rows.len()
        );
    }

    #[test]
    fn fixed_size_line_spacing_is_the_editor_line_height() {
        // Two explicit lines at size S sit 1.15 * S dots apart (Konva lineHeight).
        let path = discover_system_font().expect("no system font found");
        let json = format!(
            r#"{{
                "width_mm": 20, "height_mm": 12, "dpi": 300,
                "elements": [{{
                    "type": "text", "x_mm": 1, "y_mm": 1, "w_mm": 18, "h_mm": 10,
                    "text": "AA\nAA", "font_size_mm": 2.54, "font_path": {}
                }}]
            }}"#,
            serde_json::to_string(&path).unwrap()
        );
        let doc = crate::document::Document::from_json_str(&json).unwrap();
        let rendered = crate::render::render(&doc).unwrap();
        // 2.54 mm at 300 dpi = 30 px; line height = 30 * 1.15 = 34.5 px.
        let ink_rows: Vec<usize> = rendered
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.iter().any(|byte| *byte != 0))
            .map(|(y, _)| y)
            .collect();
        assert!(!ink_rows.is_empty(), "the two lines drew nothing");
        let mut bands: Vec<(usize, usize)> = Vec::new();
        let mut start = ink_rows[0];
        let mut prev = ink_rows[0];
        for &y in &ink_rows[1..] {
            if y > prev + 1 {
                bands.push((start, prev));
                start = y;
            }
            prev = y;
        }
        bands.push((start, prev));
        assert_eq!(bands.len(), 2, "expected two line bands, got {bands:?}");
        let delta = bands[1].0 as f64 - bands[0].0 as f64;
        assert!(
            (delta - 34.5).abs() <= 1.5,
            "line spacing {delta} is not 1.15 * 30 px"
        );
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

    #[test]
    fn cjk_characters_fall_back_to_a_cjk_font() {
        if discover_cjk_font().is_none() {
            eprintln!("skipping CJK fallback test: no CJK system font installed");
            return;
        }
        let mut cache = FontCache::new();
        let text = "購買日 2026-12-14";
        let set = cache.font_set(None, None, text).unwrap();
        let primary_path = discover_system_font().expect("system font");
        let primary = cache.load(&primary_path).unwrap();
        if !primary.has_glyph('購') {
            assert!(
                set.fallback.is_some(),
                "system font lacks CJK glyphs, so a CJK fallback face is required"
            );
        }
        let mut canvas = Canvas::new(300, 80);
        let element = TextElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 20.0,
            h_mm: 5.0,
            rotation: 0,
            text: text.to_string(),
            font_size_mm: 2.6,
            auto_font_size: false,
            align: TextAlign::Left,
            font_path: None,
            font_family: None,
        };
        draw_text_str(&mut canvas, &mut cache, 0, &element, text, 300).unwrap();
        let dark = canvas.luma().iter().filter(|&&v| v < 128).count();
        assert!(dark > 100, "CJK text drew only {dark} dark dots");
    }

    #[test]
    fn parses_font_family_and_renders_chinese_from_document_json() {
        let json = r#"{
            "version": 1, "width_mm": 30, "height_mm": 12, "dpi": 300,
            "values": {"product": "無線吸塵器"},
            "elements": [{
                "type": "text", "x_mm": 1, "y_mm": 0.8, "w_mm": 20, "h_mm": 3,
                "text": "{product}", "font_size_mm": 2.6, "align": "left",
                "font_family": "Microsoft JhengHei"
            }]
        }"#;
        let doc = crate::Document::from_json_str(json).expect("font_family is accepted");
        let rendered = crate::render(&doc).unwrap();
        let dark: usize = rendered
            .rows
            .iter()
            .map(|row| row.iter().map(|b| b.count_ones() as usize).sum::<usize>())
            .sum();
        assert!(dark > 100, "Chinese label drew only {dark} dark dots");
    }
}
