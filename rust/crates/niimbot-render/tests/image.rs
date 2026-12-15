//! Image element: aspect fit, thresholding, and missing-file behaviour.

use std::path::PathBuf;

use niimbot_render::{render, Document, Element, ImageElement, Rendered};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "niimbot-render-test-{}-{name}.png",
        std::process::id()
    ))
}

fn image_doc(path: PathBuf) -> Document {
    Document {
        version: 1,
        width_mm: 10.0,
        height_mm: 10.0,
        dpi: Some(300),
        values: Default::default(),
        elements: vec![Element::Image(ImageElement {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 10.0,
            h_mm: 5.0,
            rotation: 0,
            path,
        })],
        print_rotation: 0,
    }
}

fn ink_bbox(rendered: &Rendered) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for y in 0..rendered.height_px {
        for x in 0..rendered.width_px {
            if rendered.pixel(x, y) {
                found = Some(match found {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
    }
    found
}

#[test]
fn image_is_fit_preserving_aspect_and_thresholded() {
    // Source: 8x8, left half black. Written through the crate's own PNG
    // encoder so this test needs no extra dependency.
    let path = temp_path("half");
    let source = Rendered::from_packed(8, 8, &[0xF0; 8]).unwrap();
    std::fs::write(&path, source.to_png_bytes().unwrap()).unwrap();

    let rendered = render(&image_doc(path.clone())).unwrap();
    let _ = std::fs::remove_file(&path);

    // Box is 118x59 dots; the square source is scaled to 59x59 and centred.
    let (x0, y0, x1, y1) = ink_bbox(&rendered).expect("image must draw ink");
    assert_eq!(y0, 0);
    assert_eq!(y1, 58);
    assert!((28..=30).contains(&x0), "centred square starts at x={x0}");
    let width = x1 - x0 + 1;
    let height = y1 - y0 + 1;
    let ratio = width as f64 / height as f64;
    assert!(
        (0.4..=0.6).contains(&ratio),
        "only the black half should be inked (ratio {ratio})"
    );
}

#[test]
fn missing_image_is_skipped() {
    let rendered = render(&image_doc(temp_path("does-not-exist"))).unwrap();
    assert_eq!(rendered.ink_count(), 0);
    assert_eq!((rendered.width_px, rendered.height_px), (118, 118));
}

#[test]
fn undecodable_image_is_an_error() {
    let path = temp_path("garbage");
    std::fs::write(&path, b"this is not a png").unwrap();
    let result = render(&image_doc(path.clone()));
    let _ = std::fs::remove_file(&path);
    let err = result.unwrap_err();
    assert!(err.to_string().contains("element #0 (image)"), "{err}");
}
