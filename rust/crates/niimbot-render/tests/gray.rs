//! Grayscale (16-level) render path: quantization, packing and row payloads.

use niimbot_render::{
    quantize_luminance, render_gray, Document, GrayRendered, GRAY_KERNEL, GRAY_LEVELS,
};

/// QR-only document: no font discovery, so this runs on any host.
const QR_TEMPLATE: &str = r#"{
  "version": 1,
  "width_mm": 12.0,
  "height_mm": 10.0,
  "dpi": 300,
  "values": { "value": "NIIM-001" },
  "elements": [
    { "type": "qr", "x_mm": 1.2, "y_mm": 1.2, "w_mm": 9.6, "h_mm": 7.6,
      "data": "{value}", "ec": "M" }
  ]
}"#;

#[test]
fn quantization_of_known_luminance_values() {
    // 1x1 rasters have no neighbours, so error diffusion cannot change them.
    let level = |luma: u8| {
        quantize_luminance(1, 1, &[luma])
            .expect("1x1 raster")
            .levels[0]
    };
    assert_eq!(level(255), 0, "white: ink 0");
    assert_eq!(level(0), 15, "black: ink 255");
    assert_eq!(level(239), 1, "ink 16 -> level 1");
    assert_eq!(level(223), 2, "ink 32 -> level 2");
    assert_eq!(level(128), 8, "ink 127 -> 7.94 -> level 8");
    assert_eq!(level(247), 1, "ink 8 is half a step and rounds away from 0");
}

#[test]
fn kernel_conserves_error() {
    let sum: u32 = GRAY_KERNEL.iter().map(|&k| u32::from(k)).sum();
    assert_eq!(sum, 16, "weights are out of 16");
    assert_eq!(GRAY_KERNEL, [5, 2, 6, 3]);
    assert_eq!(GRAY_LEVELS, 16);
}

#[test]
fn full_document_produces_non_empty_levels() {
    let doc = Document::from_json_str(QR_TEMPLATE).expect("document");
    let gray = render_gray(&doc).expect("gray render");
    assert_eq!((gray.width_px, gray.height_px), (142, 118));
    assert_eq!(gray.levels.len(), 142 * 118);
    assert!(gray.ink_count() > 0, "the QR modules must carry ink");
    assert!(gray.levels.iter().any(|&level| level > 0));
    assert!(gray.levels.iter().all(|&level| level <= 15));
    // The top-left margin is paper.
    assert_eq!(gray.level(0, 0), 0);
    // Data rows become 0x86 payloads.
    let payloads = gray.row_payloads().expect("payloads");
    assert!(payloads.iter().any(|row| !row.blank && row.payload[0] == 0x86));
}

#[test]
fn all_blank_document_produces_blank_runs() {
    let doc = Document::from_json_str(
        r#"{"version": 1, "width_mm": 12.0, "height_mm": 10.0, "dpi": 300, "elements": []}"#,
    )
    .expect("document");
    let gray = render_gray(&doc).expect("gray render");
    assert_eq!((gray.width_px, gray.height_px), (142, 118));
    assert!(gray.levels.iter().all(|&level| level == 0));
    assert_eq!(gray.ink_count(), 0);

    let payloads = gray.row_payloads().expect("payloads");
    assert_eq!(payloads.len(), 1, "one blank run covers the page");
    assert!(payloads[0].blank);
    assert_eq!(payloads[0].row, 0);
    assert_eq!(payloads[0].repeat, 118);
    assert_eq!(payloads[0].payload, vec![0x84, 0x00, 0x00, 118, 0x00]);
}

#[test]
fn packing_uses_high_nibble_first() {
    let gray = GrayRendered {
        width_px: 3,
        height_px: 2,
        levels: vec![1, 2, 3, 4, 5, 6],
    };
    assert_eq!(gray.row_bytes(), 2);
    assert_eq!(gray.packed(), vec![0x12, 0x30, 0x45, 0x60]);
    // The odd last nibble is padded with 0.
    assert_eq!(gray.row(1), &[4, 5, 6]);
}

#[test]
fn preview_expands_levels_through_the_lut() {
    let gray = GrayRendered {
        width_px: 2,
        height_px: 1,
        levels: vec![0, 15],
    };
    let image = gray.to_gray_image();
    assert_eq!(image.get_pixel(0, 0)[0], 0);
    assert_eq!(image.get_pixel(1, 0)[0], 255);
    assert!(!gray.to_png_bytes().expect("png").is_empty());
}

#[test]
fn quantize_rejects_mismatched_buffers() {
    assert!(quantize_luminance(0, 1, &[]).is_err());
    assert!(quantize_luminance(2, 2, &[0, 0, 0]).is_err());
}
