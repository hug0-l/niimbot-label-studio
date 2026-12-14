//! The generated element types: date, serial, table, graph, material and bind.

use niimbot_render::{render, Document, Element};

fn document(elements: &str) -> Document {
    Document::from_json_str(&format!(
        r#"{{"width_mm": 30.0, "height_mm": 20.0, "dpi": 300,
             "values": {{"name": "ACME", "d": "2026-12-14", "price": "10"}},
             "elements": [{elements}]}}"#
    ))
    .unwrap()
}

#[test]
fn new_types_parse_with_defaults() {
    let doc = document(
        r#"{"type": "date", "x_mm": 1, "y_mm": 1},
           {"type": "serial", "x_mm": 1, "y_mm": 5},
           {"type": "table", "x_mm": 1, "y_mm": 8, "w_mm": 20, "h_mm": 6},
           {"type": "graph", "x_mm": 1, "y_mm": 14, "w_mm": 20, "h_mm": 5},
           {"type": "material", "x_mm": 22, "y_mm": 1, "w_mm": 6, "h_mm": 4},
           {"type": "bind", "x_mm": 1, "y_mm": 16, "key": "name"}"#,
    );
    assert_eq!(doc.elements.len(), 6);
    match &doc.elements[0] {
        Element::Date(el) => {
            assert_eq!(el.format, "yyyy-MM-dd");
            assert_eq!(el.font_size_mm, 2.5);
            assert!(el.value_key.is_none());
        }
        other => panic!("expected date, got {other:?}"),
    }
    match &doc.elements[1] {
        Element::Serial(el) => {
            assert_eq!((el.start, el.step, el.pad), (1.0, 1.0, 3));
            assert_eq!(el.prefix, "");
        }
        other => panic!("expected serial, got {other:?}"),
    }
    match &doc.elements[2] {
        Element::Table(el) => {
            assert!(el.border, "borders default on");
            assert!(el.cells.is_empty());
        }
        other => panic!("expected table, got {other:?}"),
    }
    match &doc.elements[3] {
        Element::Graph(el) => assert_eq!(el.kind, niimbot_render::GraphKind::Bar),
        other => panic!("expected graph, got {other:?}"),
    }
    match &doc.elements[4] {
        Element::Material(el) => {
            assert_eq!(el.radius_mm, 1.0);
            assert!(!el.fill);
        }
        other => panic!("expected material, got {other:?}"),
    }
    assert!(matches!(&doc.elements[5], Element::Bind(el) if el.key == "name"));
}

#[test]
fn date_serial_and_bind_draw_ink() {
    let doc = document(
        r#"{"type": "date", "x_mm": 1, "y_mm": 1, "w_mm": 20, "format": "yyyy-MM-dd", "value_key": "d", "font_size_mm": 3},
           {"type": "serial", "x_mm": 1, "y_mm": 5, "start": 7, "pad": 3, "prefix": "SN-", "font_size_mm": 3},
           {"type": "bind", "x_mm": 1, "y_mm": 9, "key": "name", "font_size_mm": 3}"#,
    );
    let rendered = render(&doc).unwrap();
    assert!(rendered.ink_count() > 0);

    // The date with a value override is deterministic.
    let first = render(&doc).unwrap();
    assert_eq!(first, rendered);

    // A bind element with a missing key draws nothing.
    let empty =
        document(r#"{"type": "bind", "x_mm": 1, "y_mm": 1, "key": "nope", "font_size_mm": 3}"#);
    assert_eq!(render(&empty).unwrap().ink_count(), 0);
}

#[test]
fn table_borders_and_text_are_optional() {
    let bordered = document(
        r#"{"type": "table", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 8,
            "cells": [["A", "B"], ["1", "2"]], "border": true, "font_size_mm": 2}"#,
    );
    let border_ink = render(&bordered).unwrap().ink_count();
    assert!(border_ink > 0);

    let no_border = document(
        r#"{"type": "table", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 8,
            "cells": [["", ""], ["", ""]], "border": false}"#,
    );
    assert_eq!(render(&no_border).unwrap().ink_count(), 0, "empty cells");

    let outlined = document(
        r#"{"type": "table", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 8,
            "cells": [["", ""], ["", ""]], "border": true}"#,
    );
    assert!(render(&outlined).unwrap().ink_count() > 0, "grid only");
}

#[test]
fn graph_bars_scale_with_the_values() {
    let small = document(
        r#"{"type": "graph", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 10, "kind": "bar", "points": "1, 10"}"#,
    );
    let large = document(
        r#"{"type": "graph", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 10, "kind": "bar", "points": "10, 10"}"#,
    );
    let small_ink = render(&small).unwrap().ink_count();
    let large_ink = render(&large).unwrap().ink_count();
    assert!(small_ink > 0, "baseline is drawn");
    assert!(large_ink > small_ink, "taller bars mean more ink");

    let line = document(
        r#"{"type": "graph", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 10, "kind": "line", "points": "1, 5, 2, 8"}"#,
    );
    assert!(render(&line).unwrap().ink_count() > 0);
}

#[test]
fn graph_rejects_bad_points_with_the_element_index() {
    let doc = document(
        r#"{"type": "graph", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 10, "points": "1, nope"}"#,
    );
    let err = render(&doc).unwrap_err().to_string();
    assert!(err.contains("element #0 (graph)"), "{err}");
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn material_draws_outline_fill_and_label() {
    let outlined = document(
        r#"{"type": "material", "x_mm": 1, "y_mm": 1, "w_mm": 10, "h_mm": 5, "material": "{name}"}"#,
    );
    let filled = document(
        r#"{"type": "material", "x_mm": 1, "y_mm": 1, "w_mm": 10, "h_mm": 5, "material": "{name}", "fill": true}"#,
    );
    let outline_ink = render(&outlined).unwrap().ink_count();
    let fill_ink = render(&filled).unwrap().ink_count();
    assert!(outline_ink > 0);
    assert!(fill_ink > outline_ink, "a filled swatch covers more dots");
}

#[test]
fn table_cells_resolve_placeholders() {
    // An empty value must blank the cell: unresolved it would draw `{blank}`.
    let doc = Document::from_json_str(
        r#"{"width_mm": 30.0, "height_mm": 20.0, "dpi": 300,
            "values": {"blank": ""},
            "elements": [{"type": "table", "x_mm": 1, "y_mm": 1, "w_mm": 20, "h_mm": 8,
                          "cells": [["{blank}"]], "border": false, "font_size_mm": 2}]}"#,
    )
    .unwrap();
    assert_eq!(render(&doc).unwrap().ink_count(), 0);
}

#[test]
fn degenerate_shape_boxes_are_errors() {
    for element in [
        r#"{"type": "table", "x_mm": 1, "y_mm": 1, "w_mm": 0, "h_mm": 5, "cells": [["a"]]}"#,
        r#"{"type": "graph", "x_mm": 1, "y_mm": 1, "w_mm": 5, "h_mm": 0, "points": "1"}"#,
        r#"{"type": "material", "x_mm": 1, "y_mm": 1, "w_mm": 0, "h_mm": 5}"#,
    ] {
        let doc = document(element);
        assert!(render(&doc).is_err(), "{element} should be rejected");
    }
}
