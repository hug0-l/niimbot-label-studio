//! Public geometry and packing API.

use niimbot_render::{mm_to_px, px_to_mm, row_stride, Rendered};

#[test]
fn mm_to_px_rounds_like_the_native_renderer() {
    assert_eq!(mm_to_px(12.0, 300), 142);
    assert_eq!(mm_to_px(10.0, 300), 118);
    assert_eq!(mm_to_px(25.4, 203), 203);
    assert_eq!(mm_to_px(30.0, 203), 240);
    assert_eq!(mm_to_px(6.0, 300), 71);
}

#[test]
fn mm_to_px_clamps_degenerate_values() {
    assert_eq!(mm_to_px(0.0, 300), 0);
    assert_eq!(mm_to_px(-2.0, 300), 0);
    assert_eq!(mm_to_px(f64::NAN, 300), 0);
    assert_eq!(mm_to_px(2.0, 0), 0);
}

#[test]
fn px_to_mm_is_the_inverse() {
    assert!((px_to_mm(203, 203) - 25.4).abs() < 1e-9);
    assert_eq!(px_to_mm(5, 0), 0.0);
}

#[test]
fn stride_is_ceil_width_over_8() {
    assert_eq!(row_stride(0), 0);
    assert_eq!(row_stride(1), 1);
    assert_eq!(row_stride(8), 1);
    assert_eq!(row_stride(9), 2);
    assert_eq!(row_stride(142), 18);
}

#[test]
fn packing_is_msb_first_with_ink_equal_one() {
    // Width 10 -> stride 2. Dots: x=0 and x=9 of row 0, x=1 of row 1.
    let data = [0b1000_0000, 0b0100_0000, 0b0100_0000, 0b0000_0000];
    let rendered = Rendered::from_packed(10, 2, &data).unwrap();
    assert_eq!(rendered.rows.len(), 2);
    assert_eq!(rendered.row_stride(), 2);
    assert!(rendered.pixel(0, 0));
    assert!(!rendered.pixel(1, 0));
    assert!(rendered.pixel(9, 0));
    assert!(rendered.pixel(1, 1));
    assert!(!rendered.pixel(0, 1));
    assert_eq!(rendered.ink_count(), 3);
    assert_eq!(rendered.packed(), data);
}

#[test]
fn from_packed_rejects_wrong_length() {
    assert!(Rendered::from_packed(10, 2, &[0u8; 3]).is_err());
    assert!(Rendered::from_packed(0, 2, &[]).is_err());
}

#[test]
fn png_bytes_have_png_signature() {
    let rendered = Rendered::from_packed(8, 1, &[0b1010_1010]).unwrap();
    let png = rendered.to_png_bytes().unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
}
