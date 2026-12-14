//! CLI: render a label document to `<prefix>.png` and `<prefix>.bin`.
//!
//! ```text
//! render --template label.json --out out/label [--dpi 203]
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use niimbot_render::{render, render_with_dpi, Document, RenderError};

const USAGE: &str = "\
usage: render --template <document.json> --out <prefix> [--dpi <n>]

  -t, --template <path>   label document (JSON)
  -o, --out <prefix>      output prefix; writes <prefix>.png and <prefix>.bin
      --dpi <n>           override the document resolution (203 for D11/D110,
                          300 for D11 Pro; default 300)
  -h, --help              show this help";

struct Args {
    template: PathBuf,
    out: PathBuf,
    dpi: Option<u32>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut template = None;
    let mut out = None;
    let mut dpi = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(USAGE.to_string()),
            "-t" | "--template" => {
                template = Some(PathBuf::from(
                    args.next().ok_or("--template needs a value")?,
                ));
            }
            "-o" | "--out" => {
                out = Some(PathBuf::from(args.next().ok_or("--out needs a value")?));
            }
            "--dpi" => {
                let value = args.next().ok_or("--dpi needs a value")?;
                let parsed: u32 = value
                    .parse()
                    .map_err(|_| format!("--dpi expects a number, got {value:?}"))?;
                if parsed == 0 {
                    return Err("--dpi must be > 0".into());
                }
                dpi = Some(parsed);
            }
            other => return Err(format!("unexpected argument {other:?}\n\n{USAGE}")),
        }
    }
    Ok(Args {
        template: template.ok_or("missing --template")?,
        out: out.ok_or("missing --out")?,
        dpi,
    })
}

fn with_suffix(prefix: &Path, suffix: &str) -> PathBuf {
    let mut name = prefix.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn run(args: Args) -> Result<(), RenderError> {
    let doc = Document::from_json_file(&args.template)?;
    let dpi = args.dpi.unwrap_or_else(|| doc.effective_dpi());
    let rendered = match args.dpi {
        Some(dpi) => render_with_dpi(&doc, dpi)?,
        None => render(&doc)?,
    };
    if let Some(parent) = args.out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let png = with_suffix(&args.out, ".png");
    let bin = with_suffix(&args.out, ".bin");
    rendered.write_png(&png)?;
    rendered.write_bin(&bin)?;
    println!(
        "{}x{} dots @ {} dpi, {} bytes/row, {} packed bytes",
        rendered.width_px,
        rendered.height_px,
        dpi,
        rendered.row_stride(),
        rendered.packed().len()
    );
    println!("wrote {} and {}", png.display(), bin.display());
    Ok(())
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(args) => match run(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("render: {e}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
