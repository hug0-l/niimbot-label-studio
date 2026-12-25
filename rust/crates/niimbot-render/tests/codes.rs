//! Structural smoke tests for QR, 1D barcode and Data Matrix elements.

use niimbot_render::{Document, RenderError, Rendered};

fn render_json(json: &str) -> Rendered {
    let doc = Document::from_json_str(json).unwrap();
    niimbot_render::render(&doc).unwrap()
}

/// Inclusive bounding box of black dots: (x0, y0, x1, y1).
fn ink_bbox(rendered: &Rendered) -> (u32, u32, u32, u32) {
    let mut x0 = u32::MAX;
    let mut y0 = u32::MAX;
    let mut x1 = 0;
    let mut y1 = 0;
    for y in 0..rendered.height_px {
        for x in 0..rendered.width_px {
            if rendered.pixel(x, y) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    assert!(x0 != u32::MAX, "nothing was drawn");
    (x0, y0, x1, y1)
}

#[test]
fn qr_has_finder_patterns_and_fills_its_box() {
    // 20x20 mm at 300 dpi; QR box 1..19 mm -> 12..225 px, side 213 px.
    let rendered = render_json(
        r#"{"width_mm": 20, "height_mm": 20, "dpi": 300, "elements": [
             {"type": "qr", "x_mm": 1, "y_mm": 1, "w_mm": 18, "h_mm": 18,
              "data": "TEST", "ec": "M"}
           ]}"#,
    );
    assert_eq!((rendered.width_px, rendered.height_px), (236, 236));
    let (x0, y0, x1, y1) = ink_bbox(&rendered);
    assert_eq!((x0, y0, x1, y1), (12, 12, 224, 224));

    // "TEST" with EC M is a version-1 QR code: 21 modules.
    let n = 21usize;
    let side = 213.0f64;
    let module = side / n as f64;
    let center = |m: usize| ((m as f64 + 0.5) * module).round() as u32;

    // Top-left finder: row 0 is dark for 7 modules, module 7 is the separator.
    for m in 0..7 {
        assert!(
            rendered.pixel(12 + center(m), 12 + center(0)),
            "finder top row module {m} should be dark"
        );
    }
    assert!(!rendered.pixel(12 + center(7), 12 + center(0)));
    // Row 1 of the finder: dark ring, white inside, dark ring.
    assert!(rendered.pixel(12 + center(0), 12 + center(1)));
    assert!(!rendered.pixel(12 + center(1), 12 + center(1)));
    assert!(rendered.pixel(12 + center(6), 12 + center(1)));
    // 3x3 dark centre.
    assert!(rendered.pixel(12 + center(3), 12 + center(3)));
    // Top-right and bottom-left finders exist as well.
    assert!(rendered.pixel(12 + center(n - 1), 12 + center(0)));
    assert!(rendered.pixel(12 + center(0), 12 + center(n - 1)));
}

#[test]
fn code128_barcode_has_full_height_bars() {
    // 30x10 mm at 300 dpi; bar box 2..27 x 2..8 mm -> 24..318 x 24..94 px.
    let rendered = render_json(
        r#"{"width_mm": 30, "height_mm": 10, "dpi": 300, "elements": [
             {"type": "barcode", "x_mm": 2, "y_mm": 2, "w_mm": 25, "h_mm": 6,
              "sym": "code128", "data": "NIIM-001"}
           ]}"#,
    );
    assert!(rendered.ink_count() > 0);
    let (x0, y0, x1, y1) = ink_bbox(&rendered);
    assert_eq!((x0, y0), (24, 24));
    assert!(x1 < 24 + 295, "bars must stay inside the box");
    assert_eq!(y1, 24 + 71 - 1, "bars must fill the box height");

    // Every column is either fully inked (a bar) or empty, and the pattern
    // alternates many times.
    let mut transitions = 0;
    let mut previous: Option<bool> = None;
    let mut bars = 0;
    for x in 24..24 + 295 {
        let inked = (24..24 + 71).all(|y| rendered.pixel(x, y));
        if inked {
            bars += 1;
            for y in 24..24 + 71 {
                assert!(rendered.pixel(x, y), "bar column {x} must be full height");
            }
        } else {
            assert!(
                (24..24 + 71).all(|y| !rendered.pixel(x, y)),
                "column {x} must be empty outside a bar"
            );
        }
        if let Some(prev) = previous {
            if prev != inked {
                transitions += 1;
            }
        }
        previous = Some(inked);
    }
    assert!(bars > 20, "expected many bar columns, got {bars}");
    assert!(
        transitions > 20,
        "expected many transitions, got {transitions}"
    );
    // Code 128 starts with a bar.
    assert!(rendered.pixel(24, 24));
}

#[test]
fn datamatrix_has_solid_l_border_and_clock_track() {
    // 15x15 mm at 300 dpi; symbol box 1..11 mm -> 12..130 px.
    let rendered = render_json(
        r#"{"width_mm": 15, "height_mm": 15, "dpi": 300, "elements": [
             {"type": "datamatrix", "x_mm": 1, "y_mm": 1, "w_mm": 10, "h_mm": 10,
              "data": "NIIM-001"}
           ]}"#,
    );
    assert!(rendered.ink_count() > 0);
    let (x0, y0, x1, y1) = ink_bbox(&rendered);
    assert_eq!(
        x1 - x0,
        y1 - y0,
        "a square Data Matrix must keep its aspect ratio"
    );
    // Left column and bottom row are the solid "L" border.
    for y in y0..=y1 {
        assert!(rendered.pixel(x0, y), "left border must be solid at y={y}");
    }
    for x in x0..=x1 {
        assert!(
            rendered.pixel(x, y1),
            "bottom border must be solid at x={x}"
        );
    }
    // Top row is the alternating clock track.
    let dark = (x0..=x1).filter(|&x| rendered.pixel(x, y0)).count();
    let light = (x0..=x1).filter(|&x| !rendered.pixel(x, y0)).count();
    assert!(dark > 0 && light > 0, "top clock track must alternate");
}

/// Render one barcode in a 40x10 mm box and check it draws full-height bars
/// starting at the box origin.
fn assert_barcode_renders(sym: &str, data: &str) {
    let json = format!(
        r#"{{"width_mm": 40, "height_mm": 10, "dpi": 300, "elements": [
             {{"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 38, "h_mm": 6,
               "sym": "{sym}", "data": "{data}"}}
           ]}}"#
    );
    let rendered = render_json(&json);
    assert!(rendered.ink_count() > 0, "{sym} drew nothing");
    let (x0, y0, x1, y1) = ink_bbox(&rendered);
    assert_eq!((x0, y0), (12, 12), "{sym} must start at the box origin");
    assert!(x1 < 12 + 449, "{sym} must stay inside the box");
    assert_eq!(y1, 12 + 71 - 1, "{sym} bars must fill the box height");
}

#[test]
fn gs1_128_renders_ai_string() {
    assert_barcode_renders("gs1_128", "(01)12345678901231(10)ABC");
    // The GS1-style spelling is an alias of the same symbology.
    assert_barcode_renders("gs1-128", "(01)12345678901231(10)ABC");
}

#[test]
fn code93_renders_known_value() {
    assert_barcode_renders("code93", "TEST93");
    assert_barcode_renders("code-93", "TEST93");
}

#[test]
fn upce_renders_known_value() {
    assert_barcode_renders("upce", "04252614");
    assert_barcode_renders("upc-e", "04252614");
}

#[test]
fn codabar_renders_known_value() {
    assert_barcode_renders("codabar", "A40156B");
}

#[test]
fn itf14_renders_known_value() {
    assert_barcode_renders("itf14", "12345678901231");
    assert_barcode_renders("itf-14", "12345678901231");
}

#[test]
fn pdf417_renders_a_stacked_symbol() {
    // 20 x 10 mm at 300 dpi; box 1..19 mm x 1..9 mm -> 12..225 x 12..106 px.
    let rendered = render_json(
        r#"{"width_mm": 20, "height_mm": 10, "dpi": 300, "elements": [
             {"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 18, "h_mm": 8,
              "sym": "pdf417", "data": "PDF417 HELLO 1234567890"}
           ]}"#,
    );
    assert_eq!((rendered.width_px, rendered.height_px), (236, 118));
    let (x0, y0, x1, y1) = ink_bbox(&rendered);
    assert!(x0 >= 11 && x1 <= 226, "inside the box: {x0}..{x1}");
    assert!(y0 >= 11 && y1 <= 107, "inside the box: {y0}..{y1}");
    assert!(x1 - x0 >= 150, "symbol width {}", x1 - x0);
    assert!(y1 - y0 >= 40, "symbol height {}", y1 - y0);
}

#[test]
fn pdf417_rejects_too_much_data() {
    let data = "A".repeat(4000);
    let doc = Document::from_json_str(&format!(
        r#"{{"width_mm": 20, "height_mm": 10, "elements": [
             {{"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 18, "h_mm": 8,
               "sym": "pdf417", "data": "{data}"}}
           ]}}"#
    ))
    .unwrap();
    let err = niimbot_render::render(&doc).unwrap_err();
    assert!(err.to_string().contains("pdf417"), "{err}");
}

#[test]
fn upce_rejects_a_bad_check_digit() {
    let doc = Document::from_json_str(
        r#"{"width_mm": 20, "height_mm": 10, "elements": [
             {"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 15, "h_mm": 5,
              "sym": "upce", "data": "04252615"}
           ]}"#,
    )
    .unwrap();
    let err = niimbot_render::render(&doc).unwrap_err();
    assert!(err.to_string().contains("upce"), "{err}");
    assert!(err.to_string().contains("check digit"), "{err}");
}

#[test]
fn empty_barcode_data_is_rejected() {
    let doc = Document::from_json_str(
        r#"{"width_mm": 20, "height_mm": 10, "elements": [
             {"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 15, "h_mm": 5,
              "sym": "code128", "data": ""}
           ]}"#,
    )
    .unwrap();
    let err = niimbot_render::render(&doc).unwrap_err();
    assert!(err.to_string().contains("code128"), "{err}");
    assert!(err.to_string().contains("must not be empty"), "{err}");
}

#[test]
fn invalid_barcode_data_reports_the_element() {
    let doc = Document::from_json_str(
        r#"{"width_mm": 20, "height_mm": 10, "elements": [
             {"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 15, "h_mm": 5,
              "sym": "ean13", "data": "not-a-number"}
           ]}"#,
    )
    .unwrap();
    match niimbot_render::render(&doc) {
        Err(RenderError::Element {
            index,
            kind,
            message,
        }) => {
            assert_eq!(index, 0);
            assert_eq!(kind, "barcode");
            assert!(message.contains("ean13"), "{message}");
        }
        other => panic!("expected an element error, got {other:?}"),
    }
}

#[test]
fn degenerate_code_box_is_an_error() {
    let doc = Document::from_json_str(
        r#"{"width_mm": 20, "height_mm": 10, "elements": [
             {"type": "qr", "x_mm": 1, "y_mm": 1, "w_mm": 0, "h_mm": 5, "data": "x"}
           ]}"#,
    )
    .unwrap();
    let err = niimbot_render::render(&doc).unwrap_err();
    assert!(err.to_string().contains("w_mm and h_mm"), "{err}");
}
