//! End-to-end tests through the CLI library against the virtual printer.
//!
//! The full mock print job drives the same functions the `niimbot` binary
//! calls: render the document, connect + status, print, then inspect the
//! virtual printer's row store and command log.

use clap::Parser;
use niimbot_cli::{
    batch_to_target, check_firmware_compat, connect_and_status, image_to_gray, image_to_rendered,
    load_template, plan_firmware, print_batch, print_gray_rendered, print_rendered, read_values,
    render_batch, render_gray_template, render_gray_to_files, render_template, render_to_files,
    run, Cli, JobOptions, TargetArgs,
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
    // The printer column count is byte-aligned (142 px -> 144 columns).
    assert_eq!(
        printer.page_cols,
        rendered.width_px.next_multiple_of(8) as u16
    );
    assert_eq!(printer.rows.len(), rendered.height_px as usize);

    // Every row, blank ones included, is sent as a 0x85 frame and stored
    // unchanged by the mock.
    for (index, row) in rendered.rows.iter().enumerate() {
        assert_eq!(
            printer.rows.get(&(index as u16)),
            Some(row),
            "row {index} differs"
        );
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
    assert!(commands.contains(&"cmd=0xf3 len=1"), "PrintEnd was sent");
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

/// Build a valid plain `0x18` firmware image for tests.
fn test_firmware(version: u16, model: u16, payload_len: usize) -> Vec<u8> {
    use niimbot_protocol::crc32;
    let payload: Vec<u8> = (0..payload_len).map(|i| (i * 17 + 11) as u8).collect();
    let mut data = vec![0u8; 0x1C];
    data[0] = 0x18;
    data[1..4].copy_from_slice(&[0x12, 0x34, 0x56]);
    data[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    data[8..12].copy_from_slice(&crc32(&payload).to_le_bytes());
    data[0x14..0x16].copy_from_slice(&version.to_le_bytes());
    data[0x16..0x18].copy_from_slice(&model.to_le_bytes());
    let mut header = data[..0x18].to_vec();
    header[1..4].fill(0);
    let header_crc = crc32(&header);
    data[0x18..0x1C].copy_from_slice(&header_crc.to_le_bytes());
    data.extend_from_slice(&payload);
    data
}

#[test]
fn firmware_plan_validates_header_and_chunking() {
    let image = test_firmware(428, 528, 450);
    let plan = plan_firmware(&image).expect("valid firmware");
    assert_eq!(plan.version_raw, 428);
    assert_eq!((plan.major, plan.minor), (4, 28));
    assert_eq!(plan.model_id, 528);
    assert_eq!(plan.payload_len, 450);
    assert_eq!(plan.total_len, 450 + 0x1C);
    assert_eq!(plan.chunks, 3);
    assert_eq!(plan.whole_crc32, niimbot_protocol::crc32(&image));

    // Flip a payload byte: payload CRC must fail.
    let mut corrupt = image.clone();
    corrupt[0x1C] ^= 0xFF;
    assert!(plan_firmware(&corrupt).is_err());
}

#[test]
fn firmware_guard_accepts_d11_family_and_blocks_unsafe_flashes() {
    let plan = plan_firmware(&test_firmware(428, 528, 100)).expect("plan");

    // D11 Pro reports 531; 4.28 image header uses shared family id 528.
    assert!(check_firmware_compat(&plan, Some(531), Some((4, 27)), false).is_ok());
    assert!(check_firmware_compat(&plan, Some(528), Some((4, 27)), false).is_ok());

    // Wrong model, same/older version, major mismatch, unknown identity.
    assert!(check_firmware_compat(&plan, Some(500), Some((4, 27)), false).is_err());
    assert!(check_firmware_compat(&plan, Some(531), Some((4, 28)), false).is_err());
    assert!(check_firmware_compat(&plan, Some(531), Some((5, 1)), false).is_err());
    assert!(check_firmware_compat(&plan, None, None, false).is_err());

    // --force downgrades those to warnings/fatal only at printer level.
    assert!(check_firmware_compat(&plan, Some(531), Some((4, 28)), true).is_ok());
    assert!(check_firmware_compat(&plan, None, None, true).is_ok());
}

#[tokio::test]
async fn cli_firmware_dry_run_and_mock_flash() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("fw.bin");
    std::fs::write(&file, test_firmware(428, 528, 450)).expect("write firmware");

    // Dry run: no target needed and nothing is written.
    let cli = Cli::try_parse_from([
        "niimbot",
        "firmware",
        "--file",
        file.to_str().expect("path"),
    ])
    .expect("parse dry-run");
    run(cli).await.expect("dry run");

    // Explicit --flash against the mock D11 Pro (model 531, fw 4.27 -> 4.28).
    let cli = Cli::try_parse_from([
        "niimbot",
        "firmware",
        "--file",
        file.to_str().expect("path"),
        "--flash",
        "--mock",
    ])
    .expect("parse mock flash");
    run(cli).await.expect("mock flash");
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
        port: None,
    };
    batch_to_target(&target, &items, &JobOptions::default())
        .await
        .expect("batch to mock");
}

#[tokio::test]
async fn mock_info_and_control_commands_run() {
    let cases: Vec<Vec<&str>> = vec![
        vec!["niimbot", "rfid", "--mock"],
        vec!["niimbot", "times", "--mock"],
        vec!["niimbot", "sound", "--mock"],
        vec!["niimbot", "sound", "--mock", "--name", "bt", "--off"],
        vec!["niimbot", "pause", "--mock"],
        vec!["niimbot", "resume", "--mock"],
        vec!["niimbot", "cancel", "--mock"],
        vec!["niimbot", "auto-shutdown", "2", "--mock"],
        vec!["niimbot", "printer-reset", "--mock"],
    ];
    for args in cases {
        let cli = Cli::try_parse_from(&args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
        run(cli).await.unwrap_or_else(|e| panic!("{args:?}: {e}"));
    }
}

// ---------------------------------------------------------------------------
// R5 software path: USB-CDC console unlock, firmware patch, RFID tag payload
// ---------------------------------------------------------------------------

use niimbot_transport::console::{ConsoleError, ConsoleLink, CONSOLE_COMMAND_TIMEOUT};

/// Fake console link recording the lines it is asked to send.
struct FakeConsole {
    reply: String,
    sent: Vec<String>,
}

impl FakeConsole {
    fn new(reply: &str) -> Self {
        Self {
            reply: reply.to_string(),
            sent: Vec::new(),
        }
    }
}

impl ConsoleLink for FakeConsole {
    fn send_command(
        &mut self,
        line: &str,
        _timeout: std::time::Duration,
    ) -> Result<String, ConsoleError> {
        self.sent.push(line.to_string());
        Ok(self.reply.clone())
    }

    fn describe(&self) -> String {
        "fake console".to_string()
    }
}

/// Live ciphertext vector from the Python tool:
/// `rfid_tag_tool.py make 58 186 1 PC0IB17312001558 08152233 "88 1d 25 9b a3 1e 10 80"`.
const TAG_CIPHER_HEX: &str = "bba6bc698f71881c4bf4a06f7d9953580f138fc6a584569b0b8d65b54abbe4afeabebae8bb22ebc90a5e73cf078f5e9feabebae8bb22ebc9eabebae8bb22ebc9e28efbd6e5c7630c4d7cfdb68a543737eabebae8bb22ebc937b3ef45ce9926bceabebae8bb22ebc9eabebae8bb22ebc9f59a3ee72ed10bf1";
const TAG_CIPHER_RESET_HEX: &str = "742fc763e017dbf9f7091cc8b14955b80f138fc6a584569b0b8d65b54abbe4afeabebae8bb22ebc90a5e73cf078f5e9feabebae8bb22ebc9eabebae8bb22ebc9e28efbd6e5c7630c4d7cfdb68a543737eabebae8bb22ebc937b3ef45ce9926bceabebae8bb22ebc9eabebae8bb22ebc95ef525db54dc3d01";

#[tokio::test]
async fn unlock_with_session_builds_the_live_line_and_parses_the_reply() {
    let printer = niimbot_mock::MockPrinter::new().with_console_identity(531, "IB27010469", (4, 1));
    let mut session = PrinterSession::new(MockTransport::new(printer));
    connect_and_status(&mut session).await.expect("connect");
    let mut console = FakeConsole::new("#20001:1*38#");
    let outcome =
        niimbot_cli::unlock_with_session_on(&mut session, &mut console, CONSOLE_COMMAND_TIMEOUT)
            .await
            .expect("unlock");
    assert_eq!(outcome.line, "#20001 V04.01,D11_Pro-IB27010469*");
    assert_eq!(console.sent, vec![outcome.line.clone()]);
    assert_eq!(outcome.reply, "#20001:1*38#");
    assert!(outcome.accepted);
}

#[tokio::test]
async fn unlock_reply_zero_is_reported_as_rejected() {
    let printer = niimbot_mock::MockPrinter::new().with_console_identity(531, "IB27010469", (4, 1));
    let mut session = PrinterSession::new(MockTransport::new(printer));
    connect_and_status(&mut session).await.expect("connect");
    let mut console = FakeConsole::new("#20001:0*39#");
    let err = niimbot_cli::unlock_with_session_on(&mut session, &mut console, CONSOLE_COMMAND_TIMEOUT)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("#20001:0"), "{err}");
}

#[test]
fn send_unlock_line_rejects_bad_checksum_and_other_replies() {
    let line = "#20001 V04.01,D11_Pro-IB27010469*";
    let timeout = std::time::Duration::from_millis(10);
    let mut bad_sum = FakeConsole::new("#20001:1*00#");
    assert!(niimbot_cli::send_unlock_line(&mut bad_sum, line, timeout).is_err());
    let mut not_a_reply = FakeConsole::new("rfid read success");
    assert!(niimbot_cli::send_unlock_line(&mut not_a_reply, line, timeout).is_err());
    let mut ok = FakeConsole::new("#20001:1*38#");
    let outcome = niimbot_cli::send_unlock_line(&mut ok, line, timeout).expect("parsed");
    assert!(outcome.accepted);
}

#[tokio::test]
async fn cli_unlock_dry_run_and_print_console_port_parse() {
    let cli = Cli::try_parse_from([
        "niimbot",
        "unlock",
        "--name",
        "D11_Pro-IB27010469",
        "--dry-run",
    ])
    .expect("parse unlock");
    run(cli).await.expect("run unlock dry run");

    let cli = Cli::try_parse_from([
        "niimbot",
        "unlock",
        "--name",
        "D11_Pro-IB27010469",
        "--hw-version",
        "04.01",
        "--dry-run",
    ])
    .expect("parse unlock with hw version");
    run(cli).await.expect("run unlock dry run 2");

    // --console-port is accepted by the print commands.
    let cli = Cli::try_parse_from([
        "niimbot",
        "print",
        "--template",
        "x.json",
        "--console-port",
        "COM5",
    ])
    .expect("parse print --console-port");
    match cli.command {
        niimbot_cli::Command::Print(args) => assert_eq!(args.console_port.as_deref(), Some("COM5")),
        other => panic!("expected Print, got {other:?}"),
    }
}

#[test]
fn rfid_warnings_cover_at_limit_and_over_limit() {
    let mut info = niimbot_protocol::payload::RfidInfo {
        uuid: [0u8; 8],
        barcode: String::new(),
        serial: String::new(),
        limit: 186,
        used: 58,
        label_type: 1,
    };
    assert!(niimbot_cli::rfid_warnings(&info).is_empty());
    info.used = 185;
    assert!(niimbot_cli::rfid_warnings(&info).is_empty());
    info.used = 186;
    let warnings = niimbot_cli::rfid_warnings(&info);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("used 186 == limit 186"));
    info.used = 200;
    let warnings = niimbot_cli::rfid_warnings(&info);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("used 200 > limit 186"));
    assert!(warnings[0].contains("0xDB 14"));
}

/// Synthetic `0x18` image holding the expected patch originals at every patch
/// offset (size/CRC32 fields valid) so `firmware patch` can run offline.
fn patchable_firmware() -> Vec<u8> {
    use niimbot_protocol::crc32;
    use niimbot_protocol::firmware_patch::PATCHES;
    let payload_len = 0x1_8000usize;
    let mut data = vec![0u8; 0x1C + payload_len];
    data[0] = 0x18;
    data[1..4].copy_from_slice(&[0x12, 0x34, 0x56]);
    data[4..8].copy_from_slice(&(payload_len as u32).to_le_bytes());
    data[0x14..0x16].copy_from_slice(&0x01ACu16.to_le_bytes());
    data[0x16..0x18].copy_from_slice(&0x0210u16.to_le_bytes());
    for patch in PATCHES {
        let off = patch.file_offset();
        data[off..off + patch.orig.len()].copy_from_slice(patch.orig);
    }
    let payload_crc = crc32(&data[0x1C..]);
    data[8..12].copy_from_slice(&payload_crc.to_le_bytes());
    let mut header = data[..0x18].to_vec();
    header[1..4].fill(0);
    let header_crc = crc32(&header);
    data[0x18..0x1C].copy_from_slice(&header_crc.to_le_bytes());
    data
}

#[tokio::test]
async fn cli_firmware_patch_builds_and_verifies_offline() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("fw.bin");
    let out = dir.path().join("patched.bin");
    std::fs::write(&input, patchable_firmware()).expect("write image");

    let cli = Cli::try_parse_from([
        "niimbot",
        "firmware",
        "patch",
        "--in",
        input.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--preset",
        "unlock",
    ])
    .expect("parse firmware patch");
    run(cli).await.expect("firmware patch dry run");

    let bytes = std::fs::read(&out).expect("read patched");
    assert!(niimbot_protocol::firmware_patch::validate(&bytes).is_empty());
    assert_eq!(&bytes[0xF248..0xF24A], &[0x00, 0x00]);
    assert_eq!(&bytes[0x14F92..0x14F94], &[0x19, 0xE0]);
    assert_eq!(&bytes[0x17574..0x17576], &[0x09, 0xE0]);
    assert_eq!(&bytes[0x17658..0x1765A], &[0x09, 0xE0]);

    // --bump-version writes 4.29 (0x01AD) + a matching header CRC.
    let out_bumped = dir.path().join("patched_v429.bin");
    let cli = Cli::try_parse_from([
        "niimbot",
        "firmware",
        "patch",
        "--in",
        input.to_str().unwrap(),
        "--out",
        out_bumped.to_str().unwrap(),
        "--bump-version",
    ])
    .expect("parse bumped");
    run(cli).await.expect("firmware patch bumped");
    let bytes = std::fs::read(&out_bumped).expect("read bumped");
    assert!(niimbot_protocol::firmware_patch::validate(&bytes).is_empty());
    assert_eq!(u16::from_le_bytes(bytes[0x14..0x16].try_into().unwrap()), 0x01AD);
}

#[test]
fn cli_binary_firmware_patch_flash_requires_confirmation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("fw.bin");
    let out = dir.path().join("patched.bin");
    std::fs::write(&input, patchable_firmware()).expect("write image");
    let bin = env!("CARGO_BIN_EXE_niimbot");

    // No stdin / no --yes: the flash is refused after the dry-run output.
    let output = std::process::Command::new(bin)
        .args([
            "firmware",
            "patch",
            "--in",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--flash",
            "--mock",
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run niimbot");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("flash not confirmed"), "{stderr}");

    // --yes skips the prompt and flashes to the mock printer.
    let output = std::process::Command::new(bin)
        .args([
            "firmware",
            "patch",
            "--in",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--flash",
            "--mock",
            "--yes",
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run niimbot");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("firmware commit accepted"), "{stdout}");
}

#[test]
fn cli_binary_rfid_tag_matches_the_python_vector() {
    let bin = env!("CARGO_BIN_EXE_niimbot");

    let output = std::process::Command::new(bin)
        .args([
            "rfid-tag",
            "make",
            "--used",
            "58",
            "--limit",
            "186",
            "--type",
            "1",
            "--serial",
            "PC0IB17312001558",
            "--barcode",
            "08152233",
            "--uuid",
            "88 1d 25 9b a3 1e 10 80",
        ])
        .output()
        .expect("run niimbot");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&format!("encrypted: {TAG_CIPHER_HEX}")), "{stdout}");

    let output = std::process::Command::new(bin)
        .args(["rfid-tag", "show", TAG_CIPHER_HEX])
        .output()
        .expect("run niimbot");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("used=58 limit=186 type=1 density=3"), "{stdout}");
    assert!(stdout.contains("crc1_ok=true crc2_ok=true"), "{stdout}");

    let output = std::process::Command::new(bin)
        .args(["rfid-tag", "reset", TAG_CIPHER_HEX, "--new-uuid"])
        .output()
        .expect("run niimbot");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!("new encrypted pages 5..34: {TAG_CIPHER_RESET_HEX}")),
        "{stdout}"
    );
    assert!(stdout.contains("uuid flipped -> 88 1d 25 9b a3 1e 10 81"), "{stdout}");
}
