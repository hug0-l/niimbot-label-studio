//! End-to-end tests through the CLI library against the virtual printer.
//!
//! The full mock print job drives the same functions the `niimbot` binary
//! calls: render the document, connect + status, print, then inspect the
//! virtual printer's row store and command log.

use clap::Parser;
use niimbot_cli::{
    batch_to_target, connect_and_status, image_to_gray, image_to_rendered, load_template,
    print_batch, print_gray_rendered, print_rendered, read_values, render_batch,
    render_gray_template, render_gray_to_files, render_template, render_to_files, run, Cli,
    JobOptions, TargetArgs,
};
use niimbot_render::Document;
use niimbot_transport::{MockTransport, PrinterSession};

/// QR-only template: no font discovery, so the test runs on any host.
const TEMPLATE: &str = r#"{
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

fn template_doc() -> Document {
    Document::from_json_str(TEMPLATE).expect("template parses")
}

#[tokio::test]
async fn mock_print_job_covers_the_full_flow() {
    let rendered = render_template(&template_doc(), Some(300)).expect("render");
    assert_eq!((rendered.width_px, rendered.height_px), (142, 118));

    let mut session = PrinterSession::new(MockTransport::default_printer());
    let status = connect_and_status(&mut session).await.expect("connect");
    assert_eq!(status.protocol_version.raw(), 302);
    assert_eq!(status.max_send_size, 244);

    let options = JobOptions {
        copies: 2,
        density: Some(3),
        speed: None,
    };
    print_rendered(&mut session, &rendered, &options)
        .await
        .expect("print");

    let printer = session.into_transport().into_printer();
    assert!(printer.print_started);
    assert_eq!(printer.page_rows, rendered.height_px as u16);
    assert_eq!(printer.page_cols, rendered.width_px as u16);
    assert_eq!(printer.rows.len(), rendered.height_px as usize);

    // Every non-blank row reached the printer unchanged (blank runs are
    // collapsed into 0x84 frames, which the mock expands with its own
    // page-width padding).
    for (index, row) in rendered.rows.iter().enumerate() {
        if row.iter().any(|&byte| byte != 0) {
            assert_eq!(
                printer.rows.get(&(index as u16)),
                Some(row),
                "row {index} differs"
            );
        }
    }

    let commands: Vec<&str> = printer.log.iter().map(String::as_str).collect();
    assert_eq!(
        commands
            .iter()
            .filter(|line| line.starts_with("cmd=0x01"))
            .count(),
        1,
        "one PrintStart per job"
    );
    assert!(commands.contains(&"cmd=0x21 len=1"), "density was sent");
    assert!(commands.contains(&"cmd=0xf3 len=0"), "PrintEnd was polled");
}

#[tokio::test]
async fn batch_prints_one_label_per_csv_row() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");
    let csv = dir.path().join("values.csv");
    std::fs::write(&csv, "value,extra\nA-001,one\nA-002,two\nA-003,three\n").expect("write csv");

    let doc = load_template(&template).expect("load template");
    let rows = read_values(&csv, None).expect("read csv");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].values["value"], "A-001");
    assert_eq!(rows[0].values["extra"], "one");

    let items = render_batch(&doc, &rows, Some(300)).expect("render batch");
    assert_eq!(items.len(), 3);

    let (mut session, _status) = niimbot_cli::mock_session().await.expect("session");
    print_batch(&mut session, &items, &JobOptions::default())
        .await
        .expect("print batch");

    let printer = session.into_transport().into_printer();
    let starts = printer
        .log
        .iter()
        .filter(|line| line.starts_with("cmd=0x01"))
        .count();
    assert_eq!(starts, 3, "one print job per CSV row");
}

#[test]
fn column_selection_maps_to_value() {
    let dir = tempfile::tempdir().expect("temp dir");
    let csv = dir.path().join("values.csv");
    std::fs::write(&csv, "name,qty\nWidget,2\nGadget,5\n").expect("write csv");

    let rows = read_values(&csv, Some("A")).expect("read column A");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].values["value"], "Widget");
    assert_eq!(rows[1].values["value"], "Gadget");

    let rows = read_values(&csv, Some("qty")).expect("read by header");
    assert_eq!(rows[0].values["value"], "2");
}

#[test]
fn render_writes_png_and_bin() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");
    let prefix = dir.path().join("out").join("label");

    let out = render_to_files(&template, &prefix, Some(203)).expect("render to files");
    assert!(out.png.exists());
    assert!(out.bin.exists());
    assert_eq!(out.dpi, 203);
    let packed = std::fs::read(&out.bin).expect("read bin");
    assert_eq!(packed.len(), out.rendered.packed().len());
}

#[test]
fn image_input_becomes_packed_rows() {
    let dir = tempfile::tempdir().expect("temp dir");
    let png = dir.path().join("label.png");
    // 10x3 grayscale image: left half black, right half white.
    let image = image::GrayImage::from_fn(10, 3, |x, _| image::Luma([if x < 5 { 0 } else { 255 }]));
    image.save(&png).expect("save png");

    let rendered = image_to_rendered(&png).expect("convert");
    assert_eq!((rendered.width_px, rendered.height_px), (10, 3));
    assert_eq!(rendered.row_stride(), 2);
    assert_eq!(rendered.rows[0], vec![0b1111_1000, 0b0000_0000]);

    let gray = image_to_gray(&png).expect("gray convert");
    assert_eq!((gray.width_px, gray.height_px), (10, 3));
    assert_eq!(gray.level(0, 0), 15, "black pixel");
    assert_eq!(gray.level(9, 0), 0, "white pixel");
}

#[test]
fn render_gray_writes_v16_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");
    let prefix = dir.path().join("out").join("label");

    let out = render_gray_to_files(&template, &prefix, Some(300)).expect("render gray to files");
    assert!(out.png.exists());
    assert!(out.bin.exists());
    assert_eq!(out.dpi, 300);
    assert_eq!(
        std::fs::read(&out.bin).expect("read v16 bin"),
        out.gray.packed()
    );
    assert!(out.gray.ink_count() > 0);
}

#[tokio::test]
async fn mock_print_of_gray_rows() {
    let doc = template_doc();
    let gray = render_gray_template(&doc, Some(300)).expect("gray render");
    assert_eq!((gray.width_px, gray.height_px), (142, 118));

    let mut session = PrinterSession::new(MockTransport::default_printer());
    connect_and_status(&mut session).await.expect("connect");
    print_gray_rendered(&mut session, &gray, &JobOptions::default())
        .await
        .expect("gray print");

    let printer = session.into_transport().into_printer();
    assert!(printer.print_started);
    assert_eq!(printer.page_rows, gray.height_px as u16);
    assert_eq!(printer.page_cols, gray.width_px as u16);
    assert!(
        printer.log.iter().any(|line| line.starts_with("cmd=0x8d")),
        "gray rows were sent as 0x8d frames"
    );
    // Every row (data rows decoded from runs, blank rows expanded) matches.
    for y in 0..gray.height_px {
        assert_eq!(
            printer.gray_rows.get(&(y as u16)).map(Vec::as_slice),
            Some(gray.row(y)),
            "gray row {y}"
        );
    }
}

#[tokio::test]
async fn cli_dispatch_renders_and_prints_gray() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");
    let prefix = dir.path().join("label");

    let cli = Cli::try_parse_from([
        "niimbot",
        "render",
        "--template",
        template.to_str().expect("utf-8 path"),
        "--out",
        prefix.to_str().expect("utf-8 path"),
        "--gray",
    ])
    .expect("parse render");
    run(cli).await.expect("run render");
    assert!(dir.path().join("label.v16.bin").exists());
    assert!(dir.path().join("label.v16.png").exists());

    let cli = Cli::try_parse_from([
        "niimbot",
        "print",
        "--template",
        template.to_str().expect("utf-8 path"),
        "--gray",
    ])
    .expect("parse print");
    run(cli).await.expect("run print");
}

#[tokio::test]
async fn cli_dispatch_prints_against_the_mock() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");

    let cli = Cli::try_parse_from([
        "niimbot",
        "print",
        "--template",
        template.to_str().expect("utf-8 path"),
        "--copies",
        "2",
        "--density",
        "3",
    ])
    .expect("parse");
    run(cli).await.expect("run");
}

#[tokio::test]
async fn batch_target_prints_through_the_cli_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let template = dir.path().join("label.json");
    std::fs::write(&template, TEMPLATE).expect("write template");
    let csv = dir.path().join("values.csv");
    std::fs::write(&csv, "value\nA-1\nA-2\n").expect("write csv");

    let doc = load_template(&template).expect("load");
    let rows = read_values(&csv, None).expect("read");
    let items = render_batch(&doc, &rows, None).expect("render");
    let target = TargetArgs {
        mock: true,
        address: None,
    };
    batch_to_target(&target, &items, &JobOptions::default())
        .await
        .expect("batch to mock");
}
