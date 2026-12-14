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
    let size_px = mm_to_px(element.font_size_mm, dpi) as f32;
    if size_px < 1.0 {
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
    let line_metrics = font.horizontal_line_metrics(size_px).ok_or_else(|| {
        RenderError::element(index, "text", "font has no horizontal line metrics")
    })?;
    let line_height = line_metrics.ascent - line_metrics.descent + line_metrics.line_gap;

    for (line_no, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        let line_width: f32 = line
            .chars()
            .map(|ch| font.metrics(ch, size_px).advance_width)
            .sum();
        let offset = match element.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (rect.w as f32 - line_width) / 2.0,
            TextAlign::Right => rect.w as f32 - line_width,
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
}
