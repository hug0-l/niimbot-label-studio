//! Image element: decode, fit preserving aspect, threshold to 1 bit.

use crate::document::ImageElement;
use crate::error::RenderError;
use crate::geometry::Rect;
use crate::raster::Canvas;

/// Draw an image element.
///
/// A path that does not exist is skipped (the label still renders); a file
/// that exists but cannot be decoded is an error.
pub(crate) fn draw_image(
    canvas: &mut Canvas,
    index: usize,
    element: &ImageElement,
    dpi: u32,
) -> Result<(), RenderError> {
    let rect = Rect::new(element.x_mm, element.y_mm, element.w_mm, element.h_mm, dpi);
    if rect.w <= 0 || rect.h <= 0 {
        return Err(RenderError::element(
            index,
            "image",
            format!(
                "w_mm and h_mm must be at least one dot at {dpi} dpi (got {}x{} dots)",
                rect.w, rect.h
            ),
        ));
    }
    if !element.path.is_file() {
        // Missing assets are skipped, matching the reference renderer: a GUI
        // preview should not fail just because an optional logo is absent.
        return Ok(());
    }
    let img = image::open(&element.path).map_err(|e| {
        RenderError::element(
            index,
            "image",
            format!("cannot decode {}: {e}", element.path.display()),
        )
    })?;
    let rgba = img.to_rgba8();
    let (iw, ih) = rgba.dimensions();
    if iw == 0 || ih == 0 {
        return Ok(());
    }
    // Composite over white and convert to luminance.
    let luma = image::GrayImage::from_fn(iw, ih, |x, y| {
        let p = rgba.get_pixel(x, y);
        let alpha = p[3] as f32 / 255.0;
        let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        image::Luma([(l * alpha + 255.0 * (1.0 - alpha)).round() as u8])
    });
    let scale = f64::min(rect.w as f64 / iw as f64, rect.h as f64 / ih as f64);
    let tw = ((iw as f64 * scale).round() as i64).max(1);
    let th = ((ih as f64 * scale).round() as i64).max(1);
    let ox = rect.x + (rect.w - tw) / 2;
    let oy = rect.y + (rect.h - th) / 2;
    let resized = image::imageops::resize(
        &luma,
        tw as u32,
        th as u32,
        image::imageops::FilterType::Triangle,
    );
    for (x, y, p) in resized.enumerate_pixels() {
        if p[0] < 128 {
            canvas.fill_rect(ox + x as i64, oy + y as i64, 1, 1);
        }
    }
    Ok(())
}
