//! Millimetre <-> dot geometry and row sizing.
//!
//! The conversion matches the verified native renderer:
//! `dots = round(mm * dpi / 25.4)`.

/// Millimetres per inch.
pub const MM_PER_INCH: f64 = 25.4;

/// Convert millimetres to dots at `dpi`, rounding half away from zero.
///
/// Non-finite or non-positive results are clamped to 0. The verified native
/// renderer also caps the input at 5000 mm; that limit is irrelevant for label
/// sizes and is not enforced here.
///
/// ```
/// assert_eq!(niimbot_render::mm_to_px(12.0, 300), 142);
/// assert_eq!(niimbot_render::mm_to_px(10.0, 300), 118);
/// assert_eq!(niimbot_render::mm_to_px(25.4, 203), 203);
/// ```
pub fn mm_to_px(mm: f64, dpi: u32) -> u32 {
    let px = (mm * dpi as f64 / MM_PER_INCH).round();
    if px.is_finite() && px > 0.0 {
        px as u32
    } else {
        0
    }
}

/// Internal signed variant used for element positions (may be negative).
pub(crate) fn mm_to_px_i64(mm: f64, dpi: u32) -> i64 {
    let px = (mm * dpi as f64 / MM_PER_INCH).round();
    if px.is_finite() {
        px as i64
    } else {
        0
    }
}

/// Convert dots back to millimetres.
pub fn px_to_mm(px: u32, dpi: u32) -> f64 {
    if dpi == 0 {
        0.0
    } else {
        px as f64 * MM_PER_INCH / dpi as f64
    }
}

/// Bytes per packed row: `ceil(width_px / 8)`.
pub fn row_stride(width_px: u32) -> usize {
    (width_px as usize).div_ceil(8)
}

/// A rectangle in dots, top-left origin.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Rect {
    pub(crate) fn new(x_mm: f64, y_mm: f64, w_mm: f64, h_mm: f64, dpi: u32) -> Self {
        Self {
            x: mm_to_px_i64(x_mm, dpi),
            y: mm_to_px_i64(y_mm, dpi),
            w: mm_to_px_i64(w_mm, dpi),
            h: mm_to_px_i64(h_mm, dpi),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mm_to_px_matches_native_rounding() {
        // 12 mm at 300 dpi = 141.732 -> 142
        assert_eq!(mm_to_px(12.0, 300), 142);
        // 10 mm at 300 dpi = 118.110 -> 118
        assert_eq!(mm_to_px(10.0, 300), 118);
        // 25.4 mm at 203 dpi = exactly 203
        assert_eq!(mm_to_px(25.4, 203), 203);
        // 30 mm at 203 dpi = 239.76 -> 240 (matches the reference renderer)
        assert_eq!(mm_to_px(30.0, 203), 240);
        // 6 mm at 300 dpi = 70.87 -> 71 (matches the reference renderer)
        assert_eq!(mm_to_px(6.0, 300), 71);
    }

    #[test]
    fn mm_to_px_clamps_degenerate_input() {
        assert_eq!(mm_to_px(0.0, 300), 0);
        assert_eq!(mm_to_px(-5.0, 300), 0);
        assert_eq!(mm_to_px(f64::NAN, 300), 0);
        assert_eq!(mm_to_px(1.0, 0), 0);
    }

    #[test]
    fn px_to_mm_roundtrip() {
        assert!((px_to_mm(203, 203) - 25.4).abs() < 1e-9);
        assert_eq!(px_to_mm(100, 0), 0.0);
    }

    #[test]
    fn stride_is_ceil_div_8() {
        assert_eq!(row_stride(0), 0);
        assert_eq!(row_stride(1), 1);
        assert_eq!(row_stride(8), 1);
        assert_eq!(row_stride(9), 2);
        assert_eq!(row_stride(142), 18);
        assert_eq!(row_stride(240), 30);
    }
}
