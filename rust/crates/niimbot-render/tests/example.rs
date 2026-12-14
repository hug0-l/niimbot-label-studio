//! The full example document from the specification.

use niimbot_render::{render, Document, Rendered};

const EXAMPLE: &str = include_str!("../examples/example.json");

#[test]
fn example_document_renders_to_142x118() {
    let doc = Document::from_json_str(EXAMPLE).unwrap();
    assert_eq!(doc.effective_dpi(), 300);
    let rendered = render(&doc).unwrap();
    assert_eq!(rendered.width_px, 142);
    assert_eq!(rendered.height_px, 118);
    assert_eq!(rendered.row_stride(), 18);
    assert_eq!(rendered.rows.len(), 118);
    assert_eq!(rendered.packed().len(), 18 * 118);
    assert!(rendered.ink_count() > 0, "the label must contain ink");

    // The packed buffer round-trips.
    let roundtrip = Rendered::from_packed(142, 118, &rendered.packed()).unwrap();
    assert_eq!(roundtrip, rendered);
}

#[test]
fn example_uses_300_dpi_by_default_when_dpi_is_missing() {
    let without_dpi = EXAMPLE.replace("\"dpi\": 300,", "");
    let doc = Document::from_json_str(&without_dpi).unwrap();
    assert_eq!(doc.dpi, None);
    assert_eq!(doc.effective_dpi(), 300);
    assert_eq!(render(&doc).unwrap().width_px, 142);
}

#[test]
fn dpi_override_changes_the_raster() {
    let doc = Document::from_json_str(EXAMPLE).unwrap();
    let rendered = niimbot_render::render_with_dpi(&doc, 203).unwrap();
    // 12 mm at 203 dpi = 95.9 -> 96; 10 mm = 79.9 -> 80.
    assert_eq!((rendered.width_px, rendered.height_px), (96, 80));
    assert_eq!(rendered.row_stride(), 12);
}

#[test]
fn invalid_document_sizes_are_rejected() {
    for json in [
        r#"{"width_mm": 0, "height_mm": 10, "elements": []}"#,
        r#"{"width_mm": 10, "height_mm": -1, "elements": []}"#,
        r#"{"width_mm": 10, "height_mm": 10, "dpi": 0, "elements": []}"#,
    ] {
        let doc = Document::from_json_str(json).unwrap();
        assert!(render(&doc).is_err(), "{json} should be rejected");
    }
}
