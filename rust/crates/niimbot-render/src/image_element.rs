//! Image element: decode, fit preserving aspect, then threshold to 1 bit or
//! paste as grayscale luminance.

use image::GrayImage;

use crate::document::ImageElement;
use crate::error::RenderError;
use crate::geometry::Rect;
use crate::raster::Canvas;

/// Decode an image element and scale it into its box.
///
/// Returns the resized 8-bit luminance image and its top-left dot, or `None`
/// when the element has no usable pixels. A path that does not exist is
/// skipped (the label still renders); a file that exists but cannot be decoded
/// is an error.
fn prepare_image(
    index: usize,
    element: &ImageElement,
    dpi: u32,
) -> Result<Option<(GrayImage, i64, i64)>, RenderError> {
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
        return Ok(None);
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
        return Ok(None);
    }
    // Composite over white and convert to luminance.
    let luma = GrayImage::from_fn(iw, ih, |x, y| {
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
    Ok(Some((resized, ox, oy)))
}

/// Draw an image element, thresholded to 1-bit ink.
pub(crate) fn draw_image(
    canvas: &mut Canvas,
    index: usize,
    element: &ImageElement,
    dpi: u32,
) -> Result<(), RenderError> {
    if let Some((resized, ox, oy)) = prepare_image(index, element, dpi)? {
        for (x, y, p) in resized.enumerate_pixels() {
            if p[0] < 128 {
                canvas.fill_rect(ox + x as i64, oy + y as i64, 1, 1);
            }
        }
    }
    Ok(())
}

/// Draw an image element as grayscale luminance (the 16-level path).
///
/// Pixels only ever darken the canvas, so an image never erases text or codes
/// drawn before it.
pub(crate) fn draw_image_gray(
    canvas: &mut Canvas,
    index: usize,
    element: &ImageElement,
    dpi: u32,
) -> Result<(), RenderError> {
    if let Some((resized, ox, oy)) = prepare_image(index, element, dpi)? {
        for (x, y, p) in resized.enumerate_pixels() {
            canvas.blend_luma(ox + x as i64, oy + y as i64, p[0]);
        }
    }
    Ok(())
}
