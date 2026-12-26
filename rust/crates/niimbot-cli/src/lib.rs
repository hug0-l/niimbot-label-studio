//! Library behind the `niimbot` CLI.
//!
//! [`Cli`] holds the clap definitions and [`run`] dispatches them. The
//! operations themselves ([`render_to_files`], [`print_rendered`],
//! [`render_batch`], [`image_to_rendered`], ...) are plain functions, so the
//! integration tests can drive a full print job against the virtual printer
//! without a terminal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use niimbot_mock::MockPrinter;
use niimbot_protocol::opcodes;
pub use niimbot_protocol::firmware::{
    check_compatibility as check_firmware_compat, model_compatible as firmware_model_compatible,
    plan_image as plan_firmware, FirmwarePlan,
};
use niimbot_protocol::{console, firmware_patch, payload::RfidInfo, rfid_tag};
use niimbot_render::{
    quantize_luminance, render, render_gray, render_gray_with_dpi, render_with_dpi, row_stride,
    Document, GrayRendered, Rendered,
};
use niimbot_transport::{
    ConsoleLink, MockTransport, PrintOptions, PrinterSession, PrinterStatus, Transport,
    CONSOLE_COMMAND_TIMEOUT, FIRMWARE_CHUNK_SIZE,
};

#[cfg(feature = "ble")]
use std::time::Duration;

#[cfg(feature = "serial")]
use niimbot_transport::serial::{SerialError, SerialTransport};

// ---------------------------------------------------------------------------
// Command line definition
// ---------------------------------------------------------------------------

/// NIIMBOT label printer tool.
#[derive(Debug, Parser)]
#[command(
    name = "niimbot",
    version,
    about = "Render, print and batch NIIMBOT labels"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Render a label document to a PNG preview and packed rows.
    Render(RenderArgs),
    /// Render a label and print it.
    Print(PrintArgs),
    /// Print one label per row of a CSV/TSV/XLSX file.
    Batch(BatchArgs),
    /// List nearby NIIMBOT printers (requires the `ble` feature).
    Scan(ScanArgs),
    /// Show printer status.
    Status(StatusArgs),
    /// Print a PNG image as a 1-bit label (1 pixel = 1 dot).
    Image(ImageArgs),
    /// Validate (default) or flash a 0x18 firmware image over --port/--address/--mock.
    Firmware(FirmwareArgs),
    /// Set the USB-CDC console `#20001` RFID bypass flag (D11 Pro; per job).
    Unlock(UnlockArgs),
    /// Read the roll RFID tag (`0x1A` -> `0x1B`; D11 Pro 4.28 layout).
    Rfid(RfidArgs),
    /// NTAG213 roll-tag payload tool (TEA + CRC32): show/encrypt/reset/make.
    RfidTag(RfidTagArgs),
    /// Read the RFID success counters (`0x54` -> `0x64`).
    Times(TimesArgs),
    /// Read or change the sound settings (`0x58` -> `0x68`; D11 Pro 4.28).
    Sound(SoundArgs),
    /// Pause the current print job (`0xA6 [01]` -> `0xB6`).
    Pause(SimpleArgs),
    /// Resume a paused print job (`0xA6 [02]` -> `0xB6`).
    Resume(SimpleArgs),
    /// Cancel the current print job (`0xDA` -> `0xD0`).
    Cancel(SimpleArgs),
    /// Set the auto-shutdown time (`0x27 [1..4]` -> `0x37`).
    AutoShutdown(AutoShutdownArgs),
    /// Reset printer settings (`0x28` -> `0x38`; no reboot on 4.28).
    PrinterReset(SimpleArgs),
}

/// Where a command sends its data.
#[derive(Debug, Clone, Args)]
pub struct TargetArgs {
    /// Use the virtual printer (the default when --address/--port are absent).
    #[arg(long, conflicts_with_all = ["address", "port"])]
    pub mock: bool,
    /// BLE address, peripheral id or printer name (requires the `ble` feature).
    #[arg(long, conflicts_with = "port")]
    pub address: Option<String>,
    /// Serial port for classic SPP / USB CDC (e.g. COM11, /dev/ttyACM0).
    #[arg(long)]
    pub port: Option<String>,
}

/// `niimbot render` arguments.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Label document (JSON).
    #[arg(short, long)]
    pub template: PathBuf,
    /// Output prefix; writes <prefix>.png and <prefix>.bin.
    #[arg(short, long)]
    pub out: PathBuf,
    /// Override the document resolution (203 for D11-class, 300 for D11 Pro).
    #[arg(long)]
    pub dpi: Option<u32>,
    /// Also render the 16-level grayscale path (<prefix>.v16.bin and .v16.png).
    #[arg(long)]
    pub gray: bool,
}

/// `niimbot print` arguments.
#[derive(Debug, Args)]
pub struct PrintArgs {
    /// Label document (JSON).
    #[arg(short, long)]
    pub template: PathBuf,
    #[command(flatten)]
    pub target: TargetArgs,
    /// Number of copies.
    #[arg(short = 'n', long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..))]
    pub copies: u16,
    /// Print density (one-way SetDensity before the job).
    #[arg(long)]
    pub density: Option<u8>,
    /// Print speed (switches PrintStart to the 9-byte payload).
    #[arg(long)]
    pub speed: Option<u8>,
    /// Override the document resolution.
    #[arg(long)]
    pub dpi: Option<u32>,
    /// Print the 16-level grayscale path instead of the 1-bit bitmap.
    #[arg(long)]
    pub gray: bool,
    /// USB-CDC console port (e.g. COM5): send the `#20001` RFID unlock line
    /// before the job (`[0x207ec+0xb]` is cleared at PrintEnd, so per job).
    #[arg(long)]
    pub console_port: Option<String>,
}

/// `niimbot batch` arguments.
#[derive(Debug, Args)]
pub struct BatchArgs {
    /// Label document (JSON) with `{key}` placeholders.
    #[arg(short, long)]
    pub template: PathBuf,
    /// CSV/TSV/XLSX file: one label per data row.
    #[arg(short, long)]
    pub csv: PathBuf,
    /// Column used as `{value}` (header name, letter or 1-based index).
    /// Without it every column becomes a placeholder.
    #[arg(long)]
    pub column: Option<String>,
    #[command(flatten)]
    pub target: TargetArgs,
    /// Number of copies per label.
    #[arg(short = 'n', long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..))]
    pub copies: u16,
    /// Print density.
    #[arg(long)]
    pub density: Option<u8>,
    /// Print speed.
    #[arg(long)]
    pub speed: Option<u8>,
    /// Override the document resolution.
    #[arg(long)]
    pub dpi: Option<u32>,
    /// USB-CDC console port (e.g. COM5): send the `#20001` RFID unlock line
    /// before each job (`[0x207ec+0xb]` is cleared at PrintEnd, so per job).
    #[arg(long)]
    pub console_port: Option<String>,
}

/// `niimbot scan` arguments.
#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Scan duration in seconds.
    #[arg(long, default_value_t = 5)]
    pub timeout: u64,
}

/// `niimbot status` arguments.
#[derive(Debug, Args)]
pub struct StatusArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// Print the status as JSON.
    #[arg(long)]
    pub json: bool,
}

/// `niimbot firmware` arguments: flat validate/flash form (`--file … --flash`)
/// or the `patch` subcommand.
#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct FirmwareArgs {
    /// Firmware image (`0x18` signature, plain little-endian header).
    #[arg(short, long)]
    pub file: Option<PathBuf>,
    #[command(flatten)]
    pub target: TargetArgs,
    /// Actually write the image to the printer. Without this flag the command
    /// validates the image and prints the transfer plan only.
    #[arg(long)]
    pub flash: bool,
    /// Bypass the model/version guard (dangerous: a wrong image bricks the printer).
    #[arg(long)]
    pub force: bool,
    #[command(subcommand)]
    pub command: Option<FirmwareCommand>,
}

/// `niimbot firmware <subcommand>`.
#[derive(Debug, Subcommand)]
pub enum FirmwareCommand {
    /// Build a patched image from the R5 patch table (dry-run by default;
    /// `--flash` writes it to the printer after confirmation).
    Patch(FirmwarePatchArgs),
}

/// `niimbot firmware patch` arguments.
#[derive(Debug, Args)]
pub struct FirmwarePatchArgs {
    /// Source firmware image (plain `0x18` container, D11 Pro 4.28).
    /// Default: `local/firmware/D11_Pro_4.28.bin` (or `../local/firmware/...`
    /// when run from the `rust/` directory).
    #[arg(long = "in")]
    pub input: Option<PathBuf>,
    /// Output path (default: `<input>_rfid_<preset>[_vNNN].bin` next to the input).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Patch preset: unlock (default), unlock_all, limit_only, nowrite, errorword.
    #[arg(long, default_value = firmware_patch::DEFAULT_PRESET)]
    pub preset: String,
    /// Extra patch name (repeatable): no_bit19_verify, no_bit19_account,
    /// no_bit19_sync, no_tag_writeback, ignore_errorword.
    #[arg(long = "patch", value_name = "NAME")]
    pub patches: Vec<String>,
    /// Use only the --patch entries and ignore the preset.
    #[arg(long)]
    pub only: bool,
    /// Write version +1 (e.g. 4.29) in case the printer refuses an equal-version flash.
    #[arg(long)]
    pub bump_version: bool,
    /// List the patches and presets, then exit.
    #[arg(long)]
    pub list: bool,
    /// Flash the patched image to the printer after building (asks for confirmation).
    #[arg(long)]
    pub flash: bool,
    /// Skip the interactive flash confirmation (non-interactive use).
    #[arg(long)]
    pub yes: bool,
    /// Bypass the model/version guard when flashing.
    #[arg(long)]
    pub force: bool,
    #[command(flatten)]
    pub target: TargetArgs,
}

/// `niimbot unlock` arguments (USB-CDC console `#20001` RFID bypass flag).
#[derive(Debug, Args)]
pub struct UnlockArgs {
    /// USB-CDC debug console port (e.g. COM5, USB VID:PID 3513:0001).
    #[arg(long)]
    pub console_port: Option<String>,
    /// Device name for `#20001 V04.01,<name>*` (default: `<model prefix><serial>`
    /// read from the printer over the SPP target).
    #[arg(long)]
    pub name: Option<String>,
    /// Hardware version for the `V04.01` prefix (default: `PrinterInfo 0x0c`,
    /// or `04.01` when --name is given without --port).
    #[arg(long, value_parser = parse_hw_version_arg)]
    pub hw_version: Option<(u8, u8)>,
    /// Print the console line only; do not open the console port.
    #[arg(long)]
    pub dry_run: bool,
    /// Reply timeout in milliseconds.
    #[arg(long, default_value_t = 3000)]
    pub timeout_ms: u64,
    #[command(flatten)]
    pub target: TargetArgs,
}

/// `niimbot rfid-tag` arguments (NTAG213 roll-tag payload tool).
#[derive(Debug, Args)]
pub struct RfidTagArgs {
    #[command(subcommand)]
    pub command: RfidTagCommand,
}

/// `niimbot rfid-tag <subcommand>`.
#[derive(Debug, Subcommand)]
pub enum RfidTagCommand {
    /// Decrypt a 240-hex payload (pages 5..34) and print its fields.
    Show(RfidTagHexArgs),
    /// Decrypt a 240-hex payload to the plaintext 120 bytes.
    Decrypt(RfidTagHexArgs),
    /// Encrypt a 120-byte plaintext payload (240 hex) to pages 5..34.
    Encrypt(RfidTagHexArgs),
    /// Decrypt, set `used` (default 0), optionally flip the UUID marker
    /// (--new-uuid), fix CRCs and re-encrypt — 120 bytes ready to write.
    Reset(RfidTagResetArgs),
    /// Build a fresh payload from fields (new/cloned roll tag, valid CRC32s).
    #[command(visible_alias = "clone")]
    Make(RfidTagMakeArgs),
}

/// `niimbot rfid-tag show|decrypt|encrypt` arguments.
#[derive(Debug, Args)]
pub struct RfidTagHexArgs {
    /// 240 hex characters (120 bytes): NTAG213 pages 5..34.
    pub hex: String,
    /// Also write the 120 raw bytes to this file.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `niimbot rfid-tag reset` arguments.
#[derive(Debug, Args)]
pub struct RfidTagResetArgs {
    /// 240 hex characters (120 bytes) read from the tag (encrypted).
    pub hex: String,
    /// New `used` counter value.
    #[arg(long, default_value_t = 0)]
    pub used: u16,
    /// Flip the last payload UUID byte (0x0f) so the printer's history record
    /// lookup misses and a fresh `used = 0` record is created.
    #[arg(long)]
    pub new_uuid: bool,
    /// Also write the new encrypted 120 raw bytes to this file.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `niimbot rfid-tag make` arguments.
#[derive(Debug, Args)]
pub struct RfidTagMakeArgs {
    /// `used` counter (default 0).
    #[arg(long, default_value_t = 0)]
    pub used: u16,
    /// Capacity limit (default 186).
    #[arg(long, default_value_t = 186)]
    pub limit: u16,
    /// Paper type byte (default 1).
    #[arg(long = "type", default_value_t = 1)]
    pub paper_type: u8,
    /// Serial number (up to 15 chars).
    #[arg(long)]
    pub serial: String,
    /// Barcode (up to 12 chars).
    #[arg(long)]
    pub barcode: String,
    /// Payload UUID bytes as hex (e.g. `88 1d 25 9b a3 1e 10 80`).
    #[arg(long)]
    pub uuid: String,
    /// Paper name (default `T14x40`).
    #[arg(long, default_value = "T14x40")]
    pub paper_name: String,
    /// Print density byte (default 3).
    #[arg(long, default_value_t = 3)]
    pub density: u8,
    /// Width in mm (default 14).
    #[arg(long, default_value_t = 14)]
    pub width: u8,
    /// Height in mm (default 40).
    #[arg(long, default_value_t = 40)]
    pub height: u8,
    /// Print limit byte (default 0).
    #[arg(long, default_value_t = 0)]
    pub print_limit: u8,
    /// Gap in mm (default 2).
    #[arg(long, default_value_t = 2)]
    pub gap: u8,
    /// Also write the encrypted 120 raw bytes to this file.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `niimbot rfid` arguments.
#[derive(Debug, Args)]
pub struct RfidArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// Print the tag info as JSON.
    #[arg(long)]
    pub json: bool,
}

/// `niimbot times` arguments.
#[derive(Debug, Args)]
pub struct TimesArgs {
    #[command(flatten)]
    pub target: TargetArgs,
}

/// `niimbot sound` arguments.
#[derive(Debug, Args)]
pub struct SoundArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// Which sound: `bt` or `power` (omit to read/apply both).
    #[arg(long)]
    pub name: Option<String>,
    /// Turn the sound on.
    #[arg(long, conflicts_with = "off")]
    pub on: bool,
    /// Turn the sound off.
    #[arg(long)]
    pub off: bool,
}

/// `niimbot pause` / `resume` / `cancel` / `printer-reset` arguments.
#[derive(Debug, Args)]
pub struct SimpleArgs {
    #[command(flatten)]
    pub target: TargetArgs,
}

/// `niimbot autoshutdown` arguments.
#[derive(Debug, Args)]
pub struct AutoShutdownArgs {
    /// Auto-shutdown time, 1..4 (D11 Pro 4.28).
    pub value: u8,
    #[command(flatten)]
    pub target: TargetArgs,
}

/// `niimbot image` arguments.
#[derive(Debug, Args)]
pub struct ImageArgs {
    /// Input PNG (1 pixel = 1 dot, thresholded at 128).
    #[arg(short, long)]
    pub input: PathBuf,
    #[command(flatten)]
    pub target: TargetArgs,
    /// Number of copies.
    #[arg(short = 'n', long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..))]
    pub copies: u16,
    /// Print density.
    #[arg(long)]
    pub density: Option<u8>,
    /// Print speed.
    #[arg(long)]
    pub speed: Option<u8>,
    /// Print the 16-level grayscale path instead of the 1-bit bitmap.
    #[arg(long)]
    pub gray: bool,
    /// USB-CDC console port (e.g. COM5): send the `#20001` RFID unlock line
    /// before the job (`[0x207ec+0xb]` is cleared at PrintEnd, so per job).
    #[arg(long)]
    pub console_port: Option<String>,
}

// ---------------------------------------------------------------------------
// Job options
// ---------------------------------------------------------------------------

/// Options shared by every printing command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobOptions {
    /// Number of copies (at least 1).
    pub copies: u16,
    /// Density byte, applied with a one-way SetDensity.
    pub density: Option<u8>,
    /// Speed byte; switches PrintStart to the 9-byte payload.
    pub speed: Option<u8>,
}

impl Default for JobOptions {
    fn default() -> Self {
        Self {
            copies: 1,
            density: None,
            speed: None,
        }
    }
}

impl JobOptions {
    /// Session options derived from these settings.
    pub fn print_options(&self) -> PrintOptions {
        PrintOptions {
            copies: self.copies.max(1),
            print_start_variant: if self.speed.is_some() { 9 } else { 7 },
            speed: self.speed.unwrap_or(0),
            ..PrintOptions::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Load a label document from JSON.
pub fn load_template(path: &Path) -> Result<Document> {
    Document::from_json_file(path)
        .with_context(|| format!("loading label document {}", path.display()))
}

/// Render a document, optionally overriding its resolution.
pub fn render_template(doc: &Document, dpi: Option<u32>) -> Result<Rendered> {
    match dpi {
        Some(dpi) => render_with_dpi(doc, dpi),
        None => render(doc),
    }
    .context("rendering label")
}

/// Result of [`render_to_files`].
#[derive(Debug)]
pub struct RenderOutput {
    /// The rendered raster.
    pub rendered: Rendered,
    /// Resolution used.
    pub dpi: u32,
    /// Written PNG preview.
    pub png: PathBuf,
    /// Written packed rows.
    pub bin: PathBuf,
}

/// Render a document and write `<prefix>.png` and `<prefix>.bin`.
pub fn render_to_files(template: &Path, out: &Path, dpi: Option<u32>) -> Result<RenderOutput> {
    let doc = load_template(template)?;
    let dpi = dpi.unwrap_or_else(|| doc.effective_dpi());
    let rendered = render_template(&doc, Some(dpi))?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    let png = with_suffix(out, ".png");
    let bin = with_suffix(out, ".bin");
    rendered
        .write_png(&png)
        .with_context(|| format!("writing {}", png.display()))?;
    rendered
        .write_bin(&bin)
        .with_context(|| format!("writing {}", bin.display()))?;
    Ok(RenderOutput {
        rendered,
        dpi,
        png,
        bin,
    })
}

fn with_suffix(prefix: &Path, suffix: &str) -> PathBuf {
    let mut name = prefix.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Result of [`render_gray_to_files`].
#[derive(Debug)]
pub struct GrayRenderOutput {
    /// The 16-level raster.
    pub gray: GrayRendered,
    /// Resolution used.
    pub dpi: u32,
    /// Written level*17 preview PNG.
    pub png: PathBuf,
    /// Written packed 4-bit rows.
    pub bin: PathBuf,
}

/// Render a document to the 16-level path, optionally overriding its resolution.
pub fn render_gray_template(doc: &Document, dpi: Option<u32>) -> Result<GrayRendered> {
    match dpi {
        Some(dpi) => render_gray_with_dpi(doc, dpi),
        None => render_gray(doc),
    }
    .context("rendering grayscale label")
}

/// Render a document's grayscale path and write `<prefix>.v16.png` and
/// `<prefix>.v16.bin`.
pub fn render_gray_to_files(
    template: &Path,
    out: &Path,
    dpi: Option<u32>,
) -> Result<GrayRenderOutput> {
    let doc = load_template(template)?;
    let dpi = dpi.unwrap_or_else(|| doc.effective_dpi());
    let gray = render_gray_template(&doc, Some(dpi))?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    let png = with_suffix(out, ".v16.png");
    let bin = with_suffix(out, ".v16.bin");
    gray.write_png(&png)
        .with_context(|| format!("writing {}", png.display()))?;
    gray.write_bin(&bin)
        .with_context(|| format!("writing {}", bin.display()))?;
    Ok(GrayRenderOutput {
        gray,
        dpi,
        png,
        bin,
    })
}

// ---------------------------------------------------------------------------
// Printing
// ---------------------------------------------------------------------------

/// Connect to the printer and read its status.
pub async fn connect_and_status<T: Transport>(
    session: &mut PrinterSession<T>,
) -> Result<PrinterStatus> {
    session.connect().await.context("connect handshake")?;
    session.status().await.context("printer status")
}

/// Print one rendered label on an already connected session.
pub async fn print_rendered<T: Transport>(
    session: &mut PrinterSession<T>,
    rendered: &Rendered,
    options: &JobOptions,
) -> Result<()> {
    if let Some(density) = options.density {
        // One-way: the printer applies it without needing an acknowledgement,
        // and the virtual printer does not answer SetDensity at all.
        session
            .send(opcodes::SET_DENSITY, &[density])
            .await
            .context("setting density")?;
    }
    let width = u16::try_from(rendered.width_px).context("label is wider than 65535 dots")?;
    session
        .print_job(&rendered.rows, width, &options.print_options())
        .await
        .context("print job")
}

/// Print one 16-level raster on an already connected session.
pub async fn print_gray_rendered<T: Transport>(
    session: &mut PrinterSession<T>,
    gray: &GrayRendered,
    options: &JobOptions,
) -> Result<()> {
    if let Some(density) = options.density {
        session
            .send(opcodes::SET_DENSITY, &[density])
            .await
            .context("setting density")?;
    }
    let width = u16::try_from(gray.width_px).context("label is wider than 65535 dots")?;
    // 16-level grayscale is selected by the PrintStart page color (3).
    let mut gray_options = options.print_options();
    gray_options.page_color = 3;
    session
        .print_gray_job(&gray.levels, width, &gray_options)
        .await
        .context("grayscale print job")
}

/// A connected session on the virtual printer, plus its status.
pub async fn mock_session() -> Result<(PrinterSession<MockTransport>, PrinterStatus)> {
    let mut session = PrinterSession::new(MockTransport::default_printer());
    let status = connect_and_status(&mut session).await?;
    Ok((session, status))
}

/// Open a serial port and run the NIIMBOT handshake + status query.
#[cfg(feature = "serial")]
fn serial_error(err: SerialError) -> anyhow::Error {
    anyhow::anyhow!("{err}")
}

#[cfg(feature = "serial")]
pub async fn serial_session(
    port: &str,
) -> Result<(PrinterSession<SerialTransport>, PrinterStatus)> {
    let transport = SerialTransport::open(port).map_err(serial_error)?;
    let mut session = PrinterSession::new(transport);
    let status = connect_and_status(&mut session)
        .await
        .with_context(|| format!("connecting to serial port {port}"))?;
    Ok((session, status))
}

/// Print one label to the selected target.
pub async fn print_to_target(
    target: &TargetArgs,
    rendered: &Rendered,
    options: &JobOptions,
) -> Result<()> {
    match (target.address.as_deref(), target.port.as_deref()) {
        (Some(address), None) => print_on_ble(address, rendered, options).await,
        (None, Some(port)) => print_on_serial(port, rendered, options).await,
        (None, None) => {
            let (mut session, _status) = mock_session().await?;
            print_rendered(&mut session, rendered, options).await
        }
        (Some(_), Some(_)) => bail!("choose either --address or --port, not both"),
    }
}

#[cfg(feature = "ble")]
async fn print_on_ble(address: &str, rendered: &Rendered, options: &JobOptions) -> Result<()> {
    let (mut session, _status) = ble_session(address).await?;
    print_rendered(&mut session, rendered, options).await
}

#[cfg(not(feature = "ble"))]
async fn print_on_ble(_address: &str, _rendered: &Rendered, _options: &JobOptions) -> Result<()> {
    bail!("this build has no BLE support; rebuild with --features ble or pass --mock")
}

#[cfg(feature = "serial")]
async fn print_on_serial(port: &str, rendered: &Rendered, options: &JobOptions) -> Result<()> {
    let (mut session, _status) = serial_session(port).await?;
    print_rendered(&mut session, rendered, options).await
}

#[cfg(not(feature = "serial"))]
async fn print_on_serial(_port: &str, _rendered: &Rendered, _options: &JobOptions) -> Result<()> {
    bail!("this build has no serial support; rebuild with --features serial or pass --mock")
}

/// Print one grayscale label to the selected target.
pub async fn print_gray_to_target(
    target: &TargetArgs,
    gray: &GrayRendered,
    options: &JobOptions,
) -> Result<()> {
    match (target.address.as_deref(), target.port.as_deref()) {
        (Some(address), None) => print_gray_on_ble(address, gray, options).await,
        (None, Some(port)) => print_gray_on_serial(port, gray, options).await,
        (None, None) => {
            let (mut session, _status) = mock_session().await?;
            print_gray_rendered(&mut session, gray, options).await
        }
        (Some(_), Some(_)) => bail!("choose either --address or --port, not both"),
    }
}

#[cfg(feature = "ble")]
async fn print_gray_on_ble(address: &str, gray: &GrayRendered, options: &JobOptions) -> Result<()> {
    let (mut session, _status) = ble_session(address).await?;
    print_gray_rendered(&mut session, gray, options).await
}

#[cfg(not(feature = "ble"))]
async fn print_gray_on_ble(
    _address: &str,
    _gray: &GrayRendered,
    _options: &JobOptions,
) -> Result<()> {
    bail!("this build has no BLE support; rebuild with --features ble or pass --mock")
}

#[cfg(feature = "serial")]
async fn print_gray_on_serial(
    port: &str,
    gray: &GrayRendered,
    options: &JobOptions,
) -> Result<()> {
    let (mut session, _status) = serial_session(port).await?;
    print_gray_rendered(&mut session, gray, options).await
}

#[cfg(not(feature = "serial"))]
async fn print_gray_on_serial(
    _port: &str,
    _gray: &GrayRendered,
    _options: &JobOptions,
) -> Result<()> {
    bail!("this build has no serial support; rebuild with --features serial or pass --mock")
}

// ---------------------------------------------------------------------------
// BLE (feature `ble`)
// ---------------------------------------------------------------------------

/// Connect to a printer by BLE address, peripheral id or advertised name.
#[cfg(feature = "ble")]
pub async fn connect_ble(address: &str) -> Result<niimbot_transport::BtleTransport> {
    use niimbot_transport::ble::{scan, BtleConfig};

    let printers = scan(Duration::from_secs(5)).await.context("BLE scan")?;
    let printer = printers
        .into_iter()
        .find(|printer| {
            printer.address.eq_ignore_ascii_case(address)
                || printer.id.eq_ignore_ascii_case(address)
                || printer.name.eq_ignore_ascii_case(address)
        })
        .with_context(|| format!("no NIIMBOT printer matching {address:?}; run `niimbot scan`"))?;
    printer
        .connect(BtleConfig::default())
        .await
        .context("connecting to printer")
}

/// A connected BLE session, tuned with the printer's own limits.
#[cfg(feature = "ble")]
pub async fn ble_session(
    address: &str,
) -> Result<(
    PrinterSession<niimbot_transport::BtleTransport>,
    PrinterStatus,
)> {
    let mut session = PrinterSession::new(connect_ble(address).await?);
    let status = connect_and_status(&mut session).await?;
    let transport = session.transport_mut();
    transport.set_chunk_size(status.max_send_size as usize);
    transport.set_packet_interval(Duration::from_millis(u64::from(status.packet_interval)));
    Ok((session, status))
}

/// Scan for NIIMBOT printers (requires the `ble` feature).
#[cfg(feature = "ble")]
pub async fn scan_printers(timeout: Duration) -> Result<Vec<niimbot_transport::DiscoveredPrinter>> {
    niimbot_transport::ble::scan(timeout)
        .await
        .context("BLE scan")
}

// ---------------------------------------------------------------------------
// Batch values (CSV / TSV / spreadsheet)
// ---------------------------------------------------------------------------

/// One data row: a display name and the placeholder values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowValues {
    /// Human-readable label name.
    pub name: String,
    /// Placeholder values keyed by column.
    pub values: BTreeMap<String, String>,
}

/// One rendered batch item.
#[derive(Debug)]
pub struct BatchItem {
    /// Label name from the data row.
    pub name: String,
    /// Rendered raster.
    pub rendered: Rendered,
}

/// Read label values from a CSV/TSV or spreadsheet file.
///
/// The first row is the header. Without `column` every column becomes a
/// placeholder value; with `column` (header name, letter or 1-based index)
/// only that column is used and assigned to `{value}`.
pub fn read_values(path: &Path, column: Option<&str>) -> Result<Vec<RowValues>> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let table = match extension.as_str() {
        "csv" => read_delimited(path, b',')?,
        "tsv" => read_delimited(path, b'\t')?,
        "xlsx" | "xls" | "xlsb" | "ods" => read_spreadsheet(path)?,
        other => bail!(
            "unsupported data file extension {other:?} for {}; use .csv, .tsv or .xlsx",
            path.display()
        ),
    };
    rows_from_table(table, column)
}

type Table = (Vec<String>, Vec<Vec<String>>);

fn read_delimited(path: &Path, delimiter: u8) -> Result<Table> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(true)
        .from_path(path)
        .with_context(|| format!("opening {}", path.display()))?;
    let header = reader
        .headers()
        .with_context(|| format!("reading the header of {}", path.display()))?
        .iter()
        .map(|cell| cell.trim().to_string())
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.with_context(|| format!("reading {}", path.display()))?;
        rows.push(record.iter().map(|cell| cell.trim().to_string()).collect());
    }
    Ok((header, rows))
}

fn read_spreadsheet(path: &Path) -> Result<Table> {
    use calamine::{open_workbook_auto, Reader};

    let mut workbook =
        open_workbook_auto(path).with_context(|| format!("opening {}", path.display()))?;
    let range = workbook
        .worksheet_range_at(0)
        .with_context(|| format!("{} has no worksheet", path.display()))?
        .with_context(|| format!("reading the first worksheet of {}", path.display()))?;
    let mut rows = range.rows();
    let header = rows
        .next()
        .map(|row| row.iter().map(cell_string).collect())
        .unwrap_or_default();
    Ok((
        header,
        rows.map(|row| row.iter().map(cell_string).collect())
            .collect(),
    ))
}

fn cell_string(cell: &calamine::Data) -> String {
    cell.to_string().trim().to_string()
}

fn rows_from_table((header, rows): Table, column: Option<&str>) -> Result<Vec<RowValues>> {
    if header.is_empty() {
        bail!("the data file has no header row");
    }
    let selected = column
        .map(|column| column_index(&header, column))
        .transpose()?;
    let mut out = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.iter().all(String::is_empty) {
            continue;
        }
        let mut values = BTreeMap::new();
        let name = match selected {
            Some(column) => {
                let value = row.get(column).cloned().unwrap_or_default();
                if value.is_empty() {
                    continue;
                }
                values.insert("value".to_string(), value.clone());
                value
            }
            None => {
                for (key, value) in header.iter().zip(row) {
                    if !key.is_empty() && !value.is_empty() {
                        values.insert(key.clone(), value.clone());
                    }
                }
                row.iter()
                    .find(|value| !value.is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("row {}", index + 2))
            }
        };
        out.push(RowValues { name, values });
    }
    Ok(out)
}

/// Resolve a column spec: header name, spreadsheet letter or 1-based index.
fn column_index(header: &[String], column: &str) -> Result<usize> {
    if let Some(index) = header
        .iter()
        .position(|name| name.eq_ignore_ascii_case(column))
    {
        return Ok(index);
    }
    if !column.is_empty() && column.chars().all(|ch| ch.is_ascii_alphabetic()) {
        let mut index = 0usize;
        for ch in column.chars() {
            index = index * 26 + (ch.to_ascii_uppercase() as usize - 'A' as usize + 1);
        }
        if index >= 1 && index <= header.len() {
            return Ok(index - 1);
        }
    }
    if let Ok(index) = column.parse::<usize>() {
        if index >= 1 && index <= header.len() {
            return Ok(index - 1);
        }
    }
    bail!(
        "column {column:?} not found; available columns: {}",
        header.join(", ")
    )
}

/// Render one label per row, merging the row values into the document.
pub fn render_batch(
    doc: &Document,
    rows: &[RowValues],
    dpi: Option<u32>,
) -> Result<Vec<BatchItem>> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let mut label = doc.clone();
            for (key, value) in &row.values {
                label.values.insert(key.clone(), value.clone());
            }
            let rendered = render_template(&label, dpi)
                .with_context(|| format!("label {} ({})", index + 1, row.name))?;
            Ok(BatchItem {
                name: row.name.clone(),
                rendered,
            })
        })
        .collect()
}

/// Print every item on one connected session, with progress on stdout.
pub async fn print_batch<T: Transport>(
    session: &mut PrinterSession<T>,
    items: &[BatchItem],
    options: &JobOptions,
) -> Result<()> {
    for (index, item) in items.iter().enumerate() {
        println!(
            "[{}/{}] {} ({}x{} dots)",
            index + 1,
            items.len(),
            item.name,
            item.rendered.width_px,
            item.rendered.height_px
        );
        print_rendered(session, &item.rendered, options)
            .await
            .with_context(|| format!("label {} ({})", index + 1, item.name))?;
    }
    Ok(())
}

/// Print a batch to the selected target.
pub async fn batch_to_target(
    target: &TargetArgs,
    items: &[BatchItem],
    options: &JobOptions,
) -> Result<()> {
    match (target.address.as_deref(), target.port.as_deref()) {
        (Some(address), None) => batch_on_ble(address, items, options).await,
        (None, Some(port)) => batch_on_serial(port, items, options).await,
        (None, None) => {
            let (mut session, _status) = mock_session().await?;
            print_batch(&mut session, items, options).await
        }
        (Some(_), Some(_)) => bail!("choose either --address or --port, not both"),
    }
}

#[cfg(feature = "ble")]
async fn batch_on_ble(address: &str, items: &[BatchItem], options: &JobOptions) -> Result<()> {
    let (mut session, _status) = ble_session(address).await?;
    print_batch(&mut session, items, options).await
}

#[cfg(not(feature = "ble"))]
async fn batch_on_ble(_address: &str, _items: &[BatchItem], _options: &JobOptions) -> Result<()> {
    bail!("this build has no BLE support; rebuild with --features ble or pass --mock")
}

#[cfg(feature = "serial")]
async fn batch_on_serial(port: &str, items: &[BatchItem], options: &JobOptions) -> Result<()> {
    let (mut session, _status) = serial_session(port).await?;
    print_batch(&mut session, items, options).await
}

#[cfg(not(feature = "serial"))]
async fn batch_on_serial(_port: &str, _items: &[BatchItem], _options: &JobOptions) -> Result<()> {
    bail!("this build has no serial support; rebuild with --features serial or pass --mock")
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

/// Decode a PNG and pack it as 1-bit rows (1 pixel = 1 dot, threshold 128).
pub fn image_to_rendered(path: &Path) -> Result<Rendered> {
    let image = image::open(path)
        .with_context(|| format!("decoding {}", path.display()))?
        .to_luma8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        bail!("{} is empty", path.display());
    }
    let stride = row_stride(width);
    let mut rows = Vec::with_capacity(height as usize);
    for y in 0..height {
        let mut row = vec![0u8; stride];
        for x in 0..width {
            if image.get_pixel(x, y)[0] < 128 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        rows.push(row);
    }
    Ok(Rendered {
        width_px: width,
        height_px: height,
        rows,
    })
}

/// Decode a PNG and quantize it to the 16-level path (1 pixel = 1 dot).
pub fn image_to_gray(path: &Path) -> Result<GrayRendered> {
    let image = image::open(path)
        .with_context(|| format!("decoding {}", path.display()))?
        .to_luma8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        bail!("{} is empty", path.display());
    }
    quantize_luminance(width, height, image.as_raw()).context("quantizing image")
}

// ---------------------------------------------------------------------------
// Firmware validation / flashing
// ---------------------------------------------------------------------------

/// Parse a `PrinterInfo 0x08` model-id response (`[VV, 00]` or `[VV, WW]`).
pub fn parse_printer_model_id(data: &[u8]) -> Option<u16> {
    niimbot_protocol::firmware::parse_model_id_response(data)
}

/// Parse a `PrinterInfo 0x09` software-version response on the D11 Pro
/// (`[major, minor]`, e.g. `[4, 27]` -> 4.27).
pub fn parse_printer_software_version(data: &[u8]) -> Option<(u8, u8)> {
    niimbot_protocol::firmware::parse_software_version_response(data)
}

async fn run_firmware_connected<T: Transport>(
    session: &mut PrinterSession<T>,
    status: &PrinterStatus,
    plan: &FirmwarePlan,
    data: &[u8],
    force: bool,
) -> Result<()> {
    println!(
        "connection: protocol {} raw {}, max write {} bytes",
        status.protocol_version, status.protocol_version.raw(), status.max_send_size
    );
    let model = session
        .printer_info(0x08)
        .await
        .ok()
        .and_then(|frame| parse_printer_model_id(&frame.data));
    let version = session
        .printer_info(0x09)
        .await
        .ok()
        .and_then(|frame| parse_printer_software_version(&frame.data));
    println!(
        "printer: model {}, firmware {}",
        model.map_or_else(|| "unknown".to_string(), |m| m.to_string()),
        version.map_or_else(
            || "unknown".to_string(),
            |(major, minor)| format!("{major}.{minor:02}")
        )
    );

    for warning in
        check_firmware_compat(plan, model, version, force).map_err(anyhow::Error::msg)?
    {
        println!("WARNING: {warning}");
    }
    println!(
        "flashing {} bytes ({} chunks, whole-image CRC32 {:08X}) as version {}.{:02} ...",
        data.len(),
        plan.chunks,
        plan.whole_crc32,
        plan.major,
        plan.minor
    );
    session
        .firmware_upgrade(data, plan.major, plan.minor)
        .await
        .context("firmware upgrade")?;
    println!("firmware commit accepted (FirmwareResult 0x9e = 1).");
    println!("The printer may restart or power off; power-cycle it, then verify the version.");
    Ok(())
}

async fn firmware_command(args: FirmwareArgs) -> Result<()> {
    if let Some(FirmwareCommand::Patch(patch_args)) = args.command {
        return firmware_patch_command(patch_args).await;
    }
    let Some(file) = args.file.as_deref() else {
        bail!("--file <IMAGE> is required (or use `niimbot firmware patch ...`)");
    };
    let data = std::fs::read(file)
        .with_context(|| format!("reading firmware image {}", file.display()))?;
    let plan = plan_firmware(&data)?;
    println!("firmware: {}", file.display());
    println!(
        "header: signature 0x18, version {}.{:02} (raw {} / 0x{:04x}), model {} (0x{:04x})",
        plan.major,
        plan.minor,
        plan.version_raw,
        plan.version_raw,
        plan.model_id,
        plan.model_id
    );
    println!(
        "validated: {} bytes total, {} payload bytes, payload CRC32 ok, header CRC32 ok",
        plan.total_len, plan.payload_len
    );
    println!(
        "transfer plan: whole-image CRC32 {:08X}, {} chunk(s) x <= {} bytes",
        plan.whole_crc32, plan.chunks, FIRMWARE_CHUNK_SIZE
    );
    if !args.flash {
        println!("dry run: nothing sent. Re-run with --flash --port COM11 (or --mock) to write it.");
        return Ok(());
    }

    if args.target.mock {
        let printer = MockPrinter::new().with_identity(531, 4, 27);
        let transport = MockTransport::new(printer);
        let mut session = PrinterSession::new(transport);
        let status = connect_and_status(&mut session).await?;
        run_firmware_connected(&mut session, &status, &plan, &data, args.force).await
    } else if let Some(address) = args.target.address.as_deref() {
        let (mut session, status) = ble_session_for_firmware(address).await?;
        run_firmware_connected(&mut session, &status, &plan, &data, args.force).await
    } else if let Some(port) = args.target.port.as_deref() {
        let (mut session, status) = serial_session_for_firmware(port).await?;
        run_firmware_connected(&mut session, &status, &plan, &data, args.force).await
    } else {
        bail!("--flash needs a target: --port COM11, --address <BLE address>, or --mock")
    }
}

#[cfg(feature = "ble")]
async fn ble_session_for_firmware(
    address: &str,
) -> Result<(
    PrinterSession<niimbot_transport::BtleTransport>,
    PrinterStatus,
)> {
    ble_session(address).await
}

#[cfg(not(feature = "ble"))]
async fn ble_session_for_firmware(
    _address: &str,
) -> Result<(
    PrinterSession<niimbot_transport::MockTransport>,
    PrinterStatus,
)> {
    bail!("this build has no BLE support; rebuild with --features ble")
}

#[cfg(feature = "serial")]
async fn serial_session_for_firmware(
    port: &str,
) -> Result<(PrinterSession<SerialTransport>, PrinterStatus)> {
    serial_session(port).await
}

#[cfg(not(feature = "serial"))]
async fn serial_session_for_firmware(
    _port: &str,
) -> Result<(PrinterSession<MockTransport>, PrinterStatus)> {
    bail!("this build has no serial support; rebuild with --features serial")
}

// ---------------------------------------------------------------------------
// Status and scan output
// ---------------------------------------------------------------------------

/// Human-readable printer status.
pub fn format_status(status: &PrinterStatus) -> String {
    format!(
        "protocol {} (raw {}), max send {} bytes, packet interval {} ms, {} status bytes",
        status.protocol_version,
        status.protocol_version.raw(),
        status.max_send_size,
        status.packet_interval,
        status.raw.len()
    )
}

/// Printer status as a JSON object.
pub fn status_json(status: &PrinterStatus) -> serde_json::Value {
    serde_json::json!({
        "protocol_version": status.protocol_version.to_string(),
        "protocol_version_raw": status.protocol_version.raw(),
        "max_send_size": status.max_send_size,
        "packet_interval_ms": status.packet_interval,
        "raw": status.raw,
    })
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// Execute a parsed command line.
pub async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Render(args) => {
            let out = render_to_files(&args.template, &args.out, args.dpi)?;
            println!(
                "{}x{} dots @ {} dpi, {} bytes/row, {} packed bytes",
                out.rendered.width_px,
                out.rendered.height_px,
                out.dpi,
                out.rendered.row_stride(),
                out.rendered.packed().len()
            );
            println!("wrote {} and {}", out.png.display(), out.bin.display());
            if args.gray {
                let gray = render_gray_to_files(&args.template, &args.out, args.dpi)?;
                println!(
                    "{}x{} dots @ {} dpi, {} inked dots, {} packed 4-bit bytes",
                    gray.gray.width_px,
                    gray.gray.height_px,
                    gray.dpi,
                    gray.gray.ink_count(),
                    gray.gray.packed().len()
                );
                println!("wrote {} and {}", gray.png.display(), gray.bin.display());
            }
            Ok(())
        }
        Command::Print(args) => {
            let doc = load_template(&args.template)?;
            let options = JobOptions {
                copies: args.copies,
                density: args.density,
                speed: args.speed,
            };
            if args.gray {
                let gray = render_gray_template(&doc, args.dpi)?;
                print_gray_to_target_with_console(
                    &args.target,
                    args.console_port.as_deref(),
                    &gray,
                    &options,
                )
                .await
            } else {
                let rendered = render_template(&doc, args.dpi)?;
                print_to_target_with_console(
                    &args.target,
                    args.console_port.as_deref(),
                    &rendered,
                    &options,
                )
                .await
            }
        }
        Command::Batch(args) => {
            let doc = load_template(&args.template)?;
            let rows = read_values(&args.csv, args.column.as_deref())?;
            if rows.is_empty() {
                bail!("no data rows in {}", args.csv.display());
            }
            let items = render_batch(&doc, &rows, args.dpi)?;
            let options = JobOptions {
                copies: args.copies,
                density: args.density,
                speed: args.speed,
            };
            println!("{} labels from {}", items.len(), args.csv.display());
            batch_to_target_with_console(
                &args.target,
                args.console_port.as_deref(),
                &items,
                &options,
            )
            .await
        }
        Command::Scan(args) => scan_command(args).await,
        Command::Status(args) => status_command(args).await,
        Command::Image(args) => {
            let options = JobOptions {
                copies: args.copies,
                density: args.density,
                speed: args.speed,
            };
            if args.gray {
                let gray = image_to_gray(&args.input)?;
                print_gray_to_target_with_console(
                    &args.target,
                    args.console_port.as_deref(),
                    &gray,
                    &options,
                )
                .await
            } else {
                let rendered = image_to_rendered(&args.input)?;
                print_to_target_with_console(
                    &args.target,
                    args.console_port.as_deref(),
                    &rendered,
                    &options,
                )
                .await
            }
        }
        Command::Firmware(args) => firmware_command(args).await,
        Command::Unlock(args) => unlock_command(args).await,
        Command::Rfid(args) => rfid_command(args).await,
        Command::RfidTag(args) => rfid_tag_command(args),
        Command::Times(args) => times_command(args).await,
        Command::Sound(args) => sound_command(args).await,
        Command::Pause(args) => pause_command(args, false).await,
        Command::Resume(args) => pause_command(args, true).await,
        Command::Cancel(args) => cancel_command(args).await,
        Command::AutoShutdown(args) => autoshutdown_command(args).await,
        Command::PrinterReset(args) => printer_reset_command(args).await,
    }
}

/// Run an async body with a connected session for whichever target was chosen.
macro_rules! with_target_session {
    ($target:expr, |$session:ident| $body:expr) => {{
        match ($target.address.as_deref(), $target.port.as_deref()) {
            (Some(_), Some(_)) => bail!("choose either --address or --port, not both"),
            (Some(address), None) => {
                #[cfg(feature = "ble")]
                {
                    let (mut $session, _status) = ble_session(address).await?;
                    $body
                }
                #[cfg(not(feature = "ble"))]
                {
                    let _ = address;
                    bail!("this build has no BLE support; rebuild with --features ble or pass --mock")
                }
            }
            (None, Some(port)) => {
                #[cfg(feature = "serial")]
                {
                    let (mut $session, _status) = serial_session(port).await?;
                    $body
                }
                #[cfg(not(feature = "serial"))]
                {
                    let _ = port;
                    bail!("this build has no serial support; rebuild with --features serial or pass --mock")
                }
            }
            (None, None) => {
                let (mut $session, _status) = mock_session().await?;
                $body
            }
        }
    }};
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Warnings for a roll RFID tag (empty when the roll is fresh).
pub fn rfid_warnings(info: &RfidInfo) -> Vec<String> {
    let mut warnings = Vec::new();
    if info.used > info.limit {
        warnings.push(format!(
            "used {} > limit {}: the D11 Pro firmware blocks printing (0xDB 14 WriteRfidFail); \
             options: `niimbot unlock --console-port COM5` before each job, a patched image, or a tag reset",
            info.used, info.limit
        ));
    } else if info.used == info.limit {
        warnings.push(format!(
            "used {} == limit {}: the next print reaches the limit and is blocked (0xDB 14 WriteRfidFail)",
            info.used, info.limit
        ));
    }
    warnings
}

async fn rfid_report<T: Transport>(session: &mut PrinterSession<T>, json: bool) -> Result<()> {
    let info = session.rfid_info().await?;
    let remaining = info.limit.saturating_sub(info.used);
    let warnings = rfid_warnings(&info);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "uuid": hex_bytes(&info.uuid),
                "barcode": info.barcode,
                "serial": info.serial,
                "limit": info.limit,
                "used": info.used,
                "remaining": remaining,
                "label_type": info.label_type,
                "warnings": warnings,
            }))?
        );
    } else {
        println!("rfid: uuid {}  barcode {}", hex_bytes(&info.uuid), info.barcode);
        println!("  serial {}", info.serial);
        println!(
            "  used {} / limit {}  (remaining {})  type {}",
            info.used, info.limit, remaining, info.label_type
        );
        for warning in &warnings {
            println!("  warning: {warning}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// USB-CDC console `#20001` unlock
// ---------------------------------------------------------------------------

/// Parse a `--hw-version` value (`04.01`, `4.1`, `4.01`).
fn parse_hw_version_arg(value: &str) -> Result<(u8, u8), String> {
    let (major, minor) = value
        .split_once('.')
        .ok_or_else(|| format!("expected MAJOR.MINOR (e.g. 04.01), got {value:?}"))?;
    let major: u8 = major
        .parse()
        .map_err(|_| format!("bad hardware major version {major:?}"))?;
    let minor: u8 = minor
        .parse()
        .map_err(|_| format!("bad hardware minor version {minor:?}"))?;
    Ok((major, minor))
}

/// Read the `#20001` identity from the printer: `<model prefix><serial>` and
/// the hardware version (`PrinterInfo 0x08`, `0x0b`, `0x0c`).
pub async fn console_identity_from_session<T: Transport>(
    session: &mut PrinterSession<T>,
) -> Result<(String, (u8, u8))> {
    let model_frame = session
        .printer_info(0x08)
        .await
        .context("PrinterInfo 0x08 (model id)")?;
    let model = parse_printer_model_id(&model_frame.data)
        .with_context(|| format!("unexpected model id reply {:02x?}", model_frame.data))?;
    let serial_frame = session
        .printer_info(0x0b)
        .await
        .context("PrinterInfo 0x0b (serial number)")?;
    let serial = String::from_utf8_lossy(&serial_frame.data)
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_string();
    let hw_frame = session
        .printer_info(0x0c)
        .await
        .context("PrinterInfo 0x0c (hardware version)")?;
    let hw = niimbot_protocol::firmware::parse_hardware_version_response(&hw_frame.data)
        .with_context(|| format!("unexpected hardware version reply {:02x?}", hw_frame.data))?;
    let name = console::console_name(model, &serial)?;
    Ok((name, hw))
}

/// Result of sending the `#20001` unlock line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlockOutcome {
    /// Line sent (without CRLF), e.g. `#20001 V04.01,D11_Pro-IB27010469*`.
    pub line: String,
    /// Reply line received, e.g. `#20001:1*38#`.
    pub reply: String,
    /// `true` for `#20001:1` (flag set), `false` for `#20001:0` (rejected).
    pub accepted: bool,
}

/// Send one `#20001` line through a console link and parse the reply.
pub fn send_unlock_line(
    console: &mut dyn ConsoleLink,
    line: &str,
    timeout: std::time::Duration,
) -> Result<UnlockOutcome> {
    let link = console.describe();
    let reply = console
        .send_command(line, timeout)
        .map_err(anyhow::Error::from)
        .with_context(|| format!("sending {line:?} to {link}"))?;
    let accepted = console::parse_unlock_reply(&reply).with_context(|| {
        format!(
            "unexpected reply from {link}: {reply:?} (expected #20001:1*NN# or #20001:0*NN#)"
        )
    })?;
    Ok(UnlockOutcome {
        line: line.to_string(),
        reply,
        accepted,
    })
}

/// Open the USB-CDC console port (`UsbConsole`), send `line` and return the
/// parsed reply.
pub fn unlock_on_port(
    port: &str,
    line: &str,
    timeout: std::time::Duration,
) -> Result<UnlockOutcome> {
    #[cfg(feature = "serial")]
    {
        let mut console = niimbot_transport::UsbConsole::open(port).map_err(anyhow::Error::from)?;
        send_unlock_line(&mut console, line, timeout)
    }
    #[cfg(not(feature = "serial"))]
    {
        let _ = (port, line, timeout);
        bail!("this build has no serial support; rebuild with --features serial")
    }
}

/// Send the `#20001` unlock line using the identity read from `session`
/// (`PrinterInfo 0x08/0x0b/0x0c`) over any [`ConsoleLink`] (offline-testable
/// with a fake link), then verify the `#20001:1` reply.
pub async fn unlock_with_session_on<T: Transport>(
    session: &mut PrinterSession<T>,
    console: &mut dyn ConsoleLink,
    timeout: std::time::Duration,
) -> Result<UnlockOutcome> {
    let (name, hw) = console_identity_from_session(session)
        .await
        .context("reading the printer identity for #20001 (needs a D11 Pro over SPP)")?;
    let line = console::unlock_line(hw, &name)?;
    let outcome = send_unlock_line(console, &line, timeout)?;
    if !outcome.accepted {
        bail!(
            "the console rejected {line:?} with {:?} (#20001:0); the flag stays unchanged. \
             The device name needs the model prefix (D11_Pro-) and 10 trailing [A-Z0-9] chars, \
             the hardware version must be V04.xx.",
            outcome.reply
        );
    }
    Ok(outcome)
}

/// Open the USB-CDC console port and send the `#20001` unlock line with the
/// identity read from `session`.
pub async fn unlock_with_session<T: Transport>(
    session: &mut PrinterSession<T>,
    console_port: &str,
    timeout: std::time::Duration,
) -> Result<UnlockOutcome> {
    #[cfg(feature = "serial")]
    {
        let mut console =
            niimbot_transport::UsbConsole::open(console_port).map_err(anyhow::Error::from)?;
        unlock_with_session_on(session, &mut console, timeout).await
    }
    #[cfg(not(feature = "serial"))]
    {
        let _ = (session, console_port, timeout);
        bail!("this build has no serial support; rebuild with --features serial")
    }
}

async fn unlock_command(args: UnlockArgs) -> Result<()> {
    let (name, queried_hw) = match args.name.clone() {
        Some(name) => (name, None),
        None => {
            if args.target.address.is_none() && args.target.port.is_none() {
                bail!(
                    "unlock: pass --name D11_Pro-<serial> (and optionally --hw-version 04.01) or a printer \
                     target (--port COM4 / --address ...) so the model prefix and serial can be read"
                );
            }
            let (name, hw) = with_target_session!(&args.target, |session| {
                console_identity_from_session(&mut session).await
            })?;
            (name, Some(hw))
        }
    };
    let hw = args
        .hw_version
        .or(queried_hw)
        .unwrap_or(console::DEFAULT_HW_VERSION);
    let line = console::unlock_line(hw, &name)?;
    if console::name_model_prefix(&name).is_none() {
        println!(
            "warning: device name {name:?} has no model prefix (D11_H-, Fust_H-, D11S_H-, D11_Pro-); \
             #20001 will overwrite the persisted device name with it and the model-code lookup misses"
        );
    }
    println!("console line: {line}");
    if args.dry_run {
        println!("dry run: nothing sent.");
        return Ok(());
    }
    let Some(port) = args.console_port.as_deref() else {
        bail!("--console-port is required (e.g. --console-port COM5); add --dry-run to only print the line");
    };
    let timeout = std::time::Duration::from_millis(args.timeout_ms);
    let outcome = unlock_on_port(port, &line, timeout)?;
    println!("{port}: -> {line}");
    println!("{port}: <- {}", outcome.reply);
    if !outcome.accepted {
        bail!(
            "the console rejected the unlock line ({:?}); check the device name prefix / tail and the \
             hardware version (V04.xx)",
            outcome.reply
        );
    }
    println!(
        "unlock flag set ([0x207ec+0xb] = 1): PrintStart/SetPageSize/PrintQuantity skip the RFID \
         error-word check (0xDB 14) for the next job."
    );
    println!(
        "note: the flag is cleared at PrintEnd and on power-off — send the line before every job \
         (or pass --console-port to print/image/batch)."
    );
    Ok(())
}

/// Print one label, optionally sending the `#20001` console unlock line first
/// (`--console-port`, re-sent before every job because PrintEnd clears it).
pub async fn print_to_target_with_console(
    target: &TargetArgs,
    console_port: Option<&str>,
    rendered: &Rendered,
    options: &JobOptions,
) -> Result<()> {
    match console_port {
        None => print_to_target(target, rendered, options).await,
        Some(port) => {
            with_target_session!(target, |session| {
                let outcome = unlock_with_session(&mut session, port, CONSOLE_COMMAND_TIMEOUT).await?;
                println!("console {port}: -> {}", outcome.line);
                println!("console {port}: <- {}", outcome.reply);
                print_rendered(&mut session, rendered, options).await
            })
        }
    }
}

/// Print one grayscale label, optionally unlocking via the USB-CDC console first.
pub async fn print_gray_to_target_with_console(
    target: &TargetArgs,
    console_port: Option<&str>,
    gray: &GrayRendered,
    options: &JobOptions,
) -> Result<()> {
    match console_port {
        None => print_gray_to_target(target, gray, options).await,
        Some(port) => {
            with_target_session!(target, |session| {
                let outcome = unlock_with_session(&mut session, port, CONSOLE_COMMAND_TIMEOUT).await?;
                println!("console {port}: -> {}", outcome.line);
                println!("console {port}: <- {}", outcome.reply);
                print_gray_rendered(&mut session, gray, options).await
            })
        }
    }
}

/// Print a batch, unlocking via the USB-CDC console before each label.
pub async fn batch_to_target_with_console(
    target: &TargetArgs,
    console_port: Option<&str>,
    items: &[BatchItem],
    options: &JobOptions,
) -> Result<()> {
    match console_port {
        None => batch_to_target(target, items, options).await,
        Some(port) => {
            with_target_session!(target, |session| {
                for (index, item) in items.iter().enumerate() {
                    let outcome =
                        unlock_with_session(&mut session, port, CONSOLE_COMMAND_TIMEOUT).await?;
                    println!(
                        "[{}/{}] console {port}: -> {} <- {}",
                        index + 1,
                        items.len(),
                        outcome.line,
                        outcome.reply
                    );
                    println!(
                        "[{}/{}] {} ({}x{} dots)",
                        index + 1,
                        items.len(),
                        item.name,
                        item.rendered.width_px,
                        item.rendered.height_px
                    );
                    print_rendered(&mut session, &item.rendered, options)
                        .await
                        .with_context(|| format!("label {} ({})", index + 1, item.name))?;
                }
                Ok(())
            })
        }
    }
}

// ---------------------------------------------------------------------------
// Firmware patch subcommand (`niimbot firmware patch`)
// ---------------------------------------------------------------------------

/// Default output path for `firmware patch`: `<stem>_rfid_<preset>[_vNNN].bin`
/// next to the input (`D11_Pro_4.28_rfid_unlock.bin`, matching the manifest in
/// `analysis/d11pro_rfid_patch_image.md`).
pub fn default_patch_output(
    input: &Path,
    preset: &str,
    bump_version: bool,
    result_version_raw: u16,
) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("firmware");
    let mut name = format!("{stem}_rfid_{preset}");
    if bump_version {
        let (major, minor) = niimbot_protocol::firmware::decode_version(result_version_raw);
        name.push_str(&format!("_v{major}{minor:02}"));
    }
    name.push_str(".bin");
    input.with_file_name(name)
}

fn print_firmware_patch_list() {
    println!("patches:");
    for patch in firmware_patch::PATCHES {
        println!(
            "  {:18} VA {:#010x} file {:#06x}  {} -> {}",
            patch.name,
            patch.va,
            patch.file_offset(),
            hex_spaced(patch.orig),
            hex_spaced(patch.new)
        );
        println!("  {:18} {}", "", patch.description);
    }
    println!("presets:");
    for (name, patches) in firmware_patch::PRESETS {
        println!("  {:12} {}", name, patches.join(" + "));
    }
}

/// Ask for explicit confirmation before writing a patched image to a printer
/// (typing `flash` at the prompt, or `--yes`).
fn confirm_flash(yes: bool) -> Result<()> {
    if yes {
        println!("--yes given: skipping the flash confirmation.");
        return Ok(());
    }
    use std::io::Write as _;
    eprint!("This will write the patched image to the printer. Type 'flash' to continue: ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .context("reading the flash confirmation from stdin")?;
    if answer.trim() != "flash" {
        bail!("aborted: flash not confirmed (type 'flash' at the prompt, or pass --yes)");
    }
    Ok(())
}

/// Default D11 Pro 4.28 source image for `firmware patch`: relative to the
/// repository root or to the `rust/` directory.
fn default_firmware_input() -> Option<PathBuf> {
    [
        "local/firmware/D11_Pro_4.28.bin",
        "../local/firmware/D11_Pro_4.28.bin",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
}

async fn firmware_patch_command(args: FirmwarePatchArgs) -> Result<()> {
    if args.list {
        print_firmware_patch_list();
        return Ok(());
    }
    let names = firmware_patch::select_patches(Some(&args.preset), &args.patches, args.only)?;
    let input = match args.input.clone().or_else(default_firmware_input) {
        Some(path) => path,
        None => bail!(
            "no firmware image found: pass --in <D11_Pro_4.28.bin> \
             (defaults tried: local/firmware/D11_Pro_4.28.bin, ../local/firmware/D11_Pro_4.28.bin)"
        ),
    };
    let src = std::fs::read(&input)
        .with_context(|| format!("reading firmware image {}", input.display()))?;
    let patched = firmware_patch::build_patched(&src, &names, args.bump_version)?;
    let plan = plan_firmware(&patched.bytes).context("validating the patched image")?;
    let preset_label = if args.only { "custom" } else { args.preset.as_str() };
    let out = args.out.clone().unwrap_or_else(|| {
        default_patch_output(&input, preset_label, args.bump_version, plan.version_raw)
    });
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    std::fs::write(&out, &patched.bytes)
        .with_context(|| format!("writing {}", out.display()))?;
    println!(
        "wrote {} ({} bytes); patches: {}",
        out.display(),
        patched.bytes.len(),
        names.join(", ")
    );
    println!(
        "source whole-file CRC32 {:08X} -> {:08X}",
        niimbot_protocol::crc32(&src),
        plan.whole_crc32
    );
    let report =
        firmware_patch::verify_patched(&src, &patched.bytes, &patched.applied, args.bump_version);
    print!("{report}");
    if !report.ok {
        bail!("the patched image failed verification (see FAIL lines above)");
    }
    println!(
        "patched image: version {}.{:02} (raw {}), model {} (0x{:04x}), {} payload bytes, {} chunk(s) x <= {} bytes",
        plan.major, plan.minor, plan.version_raw, plan.model_id, plan.model_id,
        plan.payload_len, plan.chunks, FIRMWARE_CHUNK_SIZE
    );
    if !args.flash {
        println!(
            "dry run: nothing sent to a printer. Re-run with --flash --port COM4 [--force] \
             (asks for confirmation) to write it."
        );
        return Ok(());
    }
    confirm_flash(args.yes)?;
    if args.target.mock {
        let printer = MockPrinter::new().with_identity(531, 4, 27);
        let transport = MockTransport::new(printer);
        let mut session = PrinterSession::new(transport);
        let status = connect_and_status(&mut session).await?;
        run_firmware_connected(&mut session, &status, &plan, &patched.bytes, args.force).await
    } else if let Some(address) = args.target.address.as_deref() {
        let (mut session, status) = ble_session_for_firmware(address).await?;
        run_firmware_connected(&mut session, &status, &plan, &patched.bytes, args.force).await
    } else if let Some(port) = args.target.port.as_deref() {
        let (mut session, status) = serial_session_for_firmware(port).await?;
        run_firmware_connected(&mut session, &status, &plan, &patched.bytes, args.force).await
    } else {
        bail!("--flash needs a target: --port COM4, --address <BLE address>, or --mock")
    }
}

// ---------------------------------------------------------------------------
// RFID tag payload tool (`niimbot rfid-tag`)
// ---------------------------------------------------------------------------

fn parse_hex_bytes(text: &str) -> Result<Vec<u8>> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        bail!("odd number of hex digits ({})", clean.len());
    }
    let bytes = clean.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).context("hex input is not ASCII")?;
        out.push(u8::from_str_radix(pair, 16).with_context(|| format!("bad hex byte {pair:?}"))?);
    }
    Ok(out)
}

fn parse_tag_hex(hex: &str) -> Result<[u8; rfid_tag::PAYLOAD_LEN]> {
    let bytes = parse_hex_bytes(hex)?;
    let len = bytes.len();
    bytes.try_into().map_err(|_| {
        anyhow::anyhow!(
            "need 120 bytes (240 hex chars) of NTAG213 pages 5..34, got {len} bytes"
        )
    })
}

fn print_tag_payload(payload: &rfid_tag::TagPayload) {
    println!(
        "used={} limit={} type={} density={}",
        payload.used(),
        payload.limit(),
        payload.paper_type(),
        payload.density()
    );
    println!("uuid={}", hex_spaced(&payload.uuid()));
    println!(
        "serial='{}' barcode='{}'",
        payload.serial(),
        payload.barcode()
    );
    println!(
        "paper='{}' width={} height={} print_limit={} gap={}",
        payload.paper_name(),
        payload.width_mm(),
        payload.height_mm(),
        payload.print_limit(),
        payload.gap_mm()
    );
    println!(
        "crc1_ok={} crc2_ok={} crc1=0x{:08x} crc2=0x{:08x}",
        payload.crc1_ok(),
        payload.crc2_ok(),
        payload.crc1(),
        payload.crc2()
    );
    println!("raw: {}", hex_bytes(payload.as_bytes()));
}

fn write_raw_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
    println!("wrote {} ({} bytes)", path.display(), bytes.len());
    Ok(())
}

fn rfid_tag_command(args: RfidTagArgs) -> Result<()> {
    match args.command {
        RfidTagCommand::Show(a) => {
            let cipher = parse_tag_hex(&a.hex)?;
            let payload = rfid_tag::TagPayload::from_encrypted(&cipher);
            print_tag_payload(&payload);
            if let Some(out) = &a.out {
                write_raw_bytes(out, payload.as_bytes())?;
            }
        }
        RfidTagCommand::Decrypt(a) => {
            let cipher = parse_tag_hex(&a.hex)?;
            let payload = rfid_tag::TagPayload::from_encrypted(&cipher);
            println!("{}", hex_bytes(payload.as_bytes()));
            print_tag_payload(&payload);
            if let Some(out) = &a.out {
                write_raw_bytes(out, payload.as_bytes())?;
            }
        }
        RfidTagCommand::Encrypt(a) => {
            let plain = parse_tag_hex(&a.hex)?;
            let payload = rfid_tag::TagPayload::from_bytes(plain);
            let encrypted = payload.encrypted();
            println!("{}", hex_bytes(&encrypted));
            if let Some(out) = &a.out {
                write_raw_bytes(out, &encrypted)?;
            }
        }
        RfidTagCommand::Reset(a) => {
            let cipher = parse_tag_hex(&a.hex)?;
            let mut payload = rfid_tag::TagPayload::from_encrypted(&cipher);
            println!("old used={}", payload.used());
            payload.set_used(a.used);
            if a.new_uuid {
                payload.flip_uuid_marker();
                println!(
                    "uuid flipped -> {} (new printer history record)",
                    hex_spaced(&payload.uuid())
                );
            }
            payload.fix_crc();
            print_tag_payload(&payload);
            let encrypted = payload.encrypted();
            println!("new encrypted pages 5..34: {}", hex_bytes(&encrypted));
            if let Some(out) = &a.out {
                write_raw_bytes(out, &encrypted)?;
            }
        }
        RfidTagCommand::Make(a) => {
            let uuid = parse_hex_bytes(&a.uuid)?;
            let template = rfid_tag::TagTemplate {
                used: a.used,
                limit: a.limit,
                paper_type: a.paper_type,
                serial: a.serial,
                barcode: a.barcode,
                uuid,
                density: a.density,
                paper_name: a.paper_name,
                width_mm: a.width,
                height_mm: a.height,
                print_limit: a.print_limit,
                gap_mm: a.gap,
            };
            let payload = template.build();
            print_tag_payload(&payload);
            let encrypted = payload.encrypted();
            println!("encrypted: {}", hex_bytes(&encrypted));
            if let Some(out) = &a.out {
                write_raw_bytes(out, &encrypted)?;
            }
        }
    }
    Ok(())
}

async fn rfid_command(args: RfidArgs) -> Result<()> {
    with_target_session!(&args.target, |session| rfid_report(&mut session, args.json).await)
}

async fn times_report<T: Transport>(session: &mut PrinterSession<T>) -> Result<()> {
    let (a, b) = session.rfid_success_times().await?;
    println!("rfid success times: {a} / {b}");
    Ok(())
}

async fn times_command(args: TimesArgs) -> Result<()> {
    with_target_session!(&args.target, |session| times_report(&mut session).await)
}

async fn sound_report<T: Transport>(
    session: &mut PrinterSession<T>,
    name: Option<&str>,
    set: Option<bool>,
) -> Result<()> {
    let targets: &[(u8, &str)] = match name {
        None => &[(1, "bt"), (2, "power")],
        Some("bt") => &[(1, "bt")],
        Some("power") => &[(2, "power")],
        Some(other) => bail!("unknown sound {other:?} (use bt or power)"),
    };
    for &(target, label) in targets {
        if let Some(on) = set {
            session.set_sound_setting(target, on).await?;
        }
        let value = session.sound_setting(target).await?;
        println!("sound {label}: {}", if value { "on" } else { "off" });
    }
    Ok(())
}

async fn sound_command(args: SoundArgs) -> Result<()> {
    let set = if args.on {
        Some(true)
    } else if args.off {
        Some(false)
    } else {
        None
    };
    with_target_session!(&args.target, |session| sound_report(
        &mut session,
        args.name.as_deref(),
        set
    )
    .await)
}

async fn pause_resume_report<T: Transport>(
    session: &mut PrinterSession<T>,
    resume: bool,
) -> Result<()> {
    if resume {
        session.resume().await?;
        println!("resume accepted (0xB6)");
    } else {
        session.pause().await?;
        println!("pause accepted (0xB6)");
    }
    Ok(())
}

async fn pause_command(args: SimpleArgs, resume: bool) -> Result<()> {
    with_target_session!(&args.target, |session| pause_resume_report(
        &mut session,
        resume
    )
    .await)
}

async fn cancel_report<T: Transport>(session: &mut PrinterSession<T>) -> Result<()> {
    if session.cancel_print().await? {
        println!("cancel accepted (0xD0 01)");
    } else {
        println!("cancel not accepted: printer busy (0xD0 00)");
    }
    Ok(())
}

async fn cancel_command(args: SimpleArgs) -> Result<()> {
    with_target_session!(&args.target, |session| cancel_report(&mut session).await)
}

async fn autoshutdown_report<T: Transport>(
    session: &mut PrinterSession<T>,
    value: u8,
) -> Result<()> {
    session.set_auto_shutdown_time(value).await?;
    match session.printer_info(0x07).await {
        Ok(frame) => println!("auto-shutdown time set to {value} (readback {:02x?})", frame.data),
        Err(_) => println!("auto-shutdown time set to {value}"),
    }
    Ok(())
}

async fn autoshutdown_command(args: AutoShutdownArgs) -> Result<()> {
    with_target_session!(&args.target, |session| autoshutdown_report(
        &mut session,
        args.value
    )
    .await)
}

async fn printer_reset_report<T: Transport>(session: &mut PrinterSession<T>) -> Result<()> {
    session.printer_reset().await?;
    println!("printer settings reset (0x38; the printer does not reboot)");
    Ok(())
}

async fn printer_reset_command(args: SimpleArgs) -> Result<()> {
    with_target_session!(&args.target, |session| printer_reset_report(&mut session).await)
}

async fn status_command(args: StatusArgs) -> Result<()> {
    let status = match (args.target.address.as_deref(), args.target.port.as_deref()) {
        (Some(address), None) => status_on_ble(address).await?,
        (None, Some(port)) => status_on_serial(port).await?,
        (None, None) => {
            let (_session, status) = mock_session().await?;
            status
        }
        (Some(_), Some(_)) => bail!("choose either --address or --port, not both"),
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&status_json(&status))?);
    } else {
        println!("{}", format_status(&status));
    }
    Ok(())
}

#[cfg(feature = "ble")]
async fn status_on_ble(address: &str) -> Result<PrinterStatus> {
    let (_session, status) = ble_session(address).await?;
    Ok(status)
}

#[cfg(not(feature = "ble"))]
async fn status_on_ble(_address: &str) -> Result<PrinterStatus> {
    bail!("this build has no BLE support; rebuild with --features ble or pass --mock")
}

#[cfg(feature = "serial")]
async fn status_on_serial(port: &str) -> Result<PrinterStatus> {
    let (_session, status) = serial_session(port).await?;
    Ok(status)
}

#[cfg(not(feature = "serial"))]
async fn status_on_serial(_port: &str) -> Result<PrinterStatus> {
    bail!("this build has no serial support; rebuild with --features serial or pass --mock")
}

#[cfg(feature = "ble")]
async fn scan_command(args: ScanArgs) -> Result<()> {
    let printers = scan_printers(Duration::from_secs(args.timeout)).await?;
    if printers.is_empty() {
        println!("no NIIMBOT printers found in {} s", args.timeout);
        return Ok(());
    }
    for printer in printers {
        println!(
            "{:<24} {:<20} rssi {}",
            printer.name,
            printer.address,
            printer
                .rssi
                .map_or_else(|| "-".to_string(), |rssi| rssi.to_string())
        );
        if !printer.services.is_empty() {
            println!("  services: {}", printer.services.join(", "));
        }
    }
    Ok(())
}

#[cfg(not(feature = "ble"))]
async fn scan_command(_args: ScanArgs) -> Result<()> {
    bail!("this build has no BLE support; rebuild with --features ble")
}
