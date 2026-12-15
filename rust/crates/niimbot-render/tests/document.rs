//! Document parsing strictness and placeholder resolution.

use std::collections::BTreeMap;

use niimbot_render::{resolve_placeholders, Document, Element};

#[test]
fn parses_a_minimal_document() {
    let doc = Document::from_json_str(
        r#"{"width_mm": 12.0, "height_mm": 10.0, "elements": [
             {"type": "qr", "x_mm": 1, "y_mm": 1, "w_mm": 5, "h_mm": 5, "data": "hi"}
           ]}"#,
    )
    .unwrap();
    assert_eq!(doc.version, 1);
    assert_eq!(doc.dpi, None);
    assert_eq!(doc.effective_dpi(), 300);
    assert_eq!(doc.elements.len(), 1);
    assert!(matches!(doc.elements[0], Element::Qr(_)));
}

#[test]
fn print_rotation_is_optional_and_backward_compatible() {
    // Documents written before the field existed still parse (default 0).
    let legacy = Document::from_json_str(r#"{"width_mm": 12, "height_mm": 10}"#).unwrap();
    assert_eq!(legacy.print_rotation, 0);
    // The field is part of the schema: an explicit value is kept.
    let rotated =
        Document::from_json_str(r#"{"width_mm": 40, "height_mm": 12, "print_rotation": 90}"#)
            .unwrap();
    assert_eq!(rotated.print_rotation, 90);
    // deny_unknown_fields still rejects typos next to the new field.
    let err = Document::from_json_str(r#"{"width_mm": 12, "height_mm": 10, "print_rotaton": 90}"#)
        .unwrap_err();
    assert!(err.to_string().contains("unknown field"), "{err}");
}

#[test]
fn unknown_element_type_is_rejected() {
    let err = Document::from_json_str(
        r#"{"width_mm": 10, "height_mm": 10, "elements": [{"type": "hologram"}]}"#,
    )
    .unwrap_err();
    let message = err.to_string();
    assert!(message.contains("unknown variant"), "{message}");
}

#[test]
fn unknown_field_is_rejected() {
    let err = Document::from_json_str(
        r#"{"width_mm": 10, "height_mm": 10, "elements": [
             {"type": "qr", "x_mm": 1, "y_mm": 1, "w_mm": 5, "h_mm": 5, "data": "hi", "typo": 1}
           ]}"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("unknown field"), "{err}");
}

#[test]
fn missing_required_field_is_rejected() {
    let err = Document::from_json_str(
        r#"{"width_mm": 10, "height_mm": 10, "elements": [
             {"type": "qr", "x_mm": 1, "y_mm": 1, "w_mm": 5, "h_mm": 5}
           ]}"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("missing field `data`"), "{err}");
}

#[test]
fn bad_enum_value_is_rejected() {
    let err = Document::from_json_str(
        r#"{"width_mm": 10, "height_mm": 10, "elements": [
             {"type": "barcode", "x_mm": 1, "y_mm": 1, "w_mm": 5, "h_mm": 5,
              "sym": "qr-like", "data": "hi"}
           ]}"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("unknown variant"), "{err}");
}

#[test]
fn placeholder_resolution() {
    let values = BTreeMap::from([
        ("value".to_string(), "NIIM-001".to_string()),
        ("empty".to_string(), String::new()),
    ]);
    assert_eq!(resolve_placeholders("{value}", &values), "NIIM-001");
    assert_eq!(
        resolve_placeholders("{value}-{value}", &values),
        "NIIM-001-NIIM-001"
    );
    // Unknown keys stay literal, unclosed braces are untouched.
    assert_eq!(
        resolve_placeholders("{value}/{missing}", &values),
        "NIIM-001/{missing}"
    );
    assert_eq!(resolve_placeholders("{value", &values), "{value");
    assert_eq!(resolve_placeholders("plain", &values), "plain");
    assert_eq!(resolve_placeholders("{empty}x", &values), "x");
}
