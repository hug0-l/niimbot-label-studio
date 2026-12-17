//! Document decoding: IPP document data -> packed 1-bit rows.

use std::fmt;
use std::future::IntoFuture;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use image::{GrayImage, ImageFormat, Luma};
use niimbot_render::{render_with_dpi, Document};

/// Geometry the decoded label must fit.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// Printhead width in dots.
    pub width: u16,
    /// Printer resolution.
    pub dpi: u32,
    /// Maximum height in dots.
    pub max_height: u32,
}

/// Decoded label: one packed row per line, MSB first, 1 = black.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u16,
    pub rows: Vec<Vec<u8>>,
}

impl Decoded {
    pub fn height(&self) -> u32 {
        self.rows.len() as u32
    }
}

/// Why a document could not be turned into rows.
#[derive(Debug)]
pub enum DecodeError {
    /// The format is not supported (or its external tool is missing).
    Unsupported(String),
    /// The document is malformed.
    Invalid(String),
    /// The label exceeds the configured maximum height.
    TooLarge { height: u32, max: u32 },
    /// A file-system or process error while rasterizing a PDF.
    Io(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Unsupported(message) => write!(f, "unsupported document: {message}"),
            DecodeError::Invalid(message) => write!(f, "invalid document: {message}"),
            DecodeError::TooLarge { height, max } => {
                write!(f, "label is {height} rows tall, the limit is {max}")
            }
            DecodeError::Io(message) => write!(f, "rasterizer error: {message}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Document formats this server can decode (advertised and accepted).
pub const SUPPORTED_FORMATS: &[&str] = &[
    "application/pdf",
    "image/png",
    "image/jpeg",
    "application/pwg-raster",
    "application/octet-stream",
];

/// Extra aliases accepted on input but not advertised.
const ACCEPTED_ALIASES: &[&str] = &[
    "application/json",
    "text/plain",
    "application/vnd.niimbot.raw",
];

/// Normalize a MIME type: strip parameters, trim, lowercase.
pub fn normalize_format(format: &str) -> String {
    format
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Whether a document format is decodable.
pub fn is_supported(format: &str) -> bool {
    let format = normalize_format(format);
    SUPPORTED_FORMATS.contains(&format.as_str()) || ACCEPTED_ALIASES.contains(&format.as_str())
}

/// Decode `data` into rows that fit `target`.
pub fn decode(data: &[u8], format: &str, target: Target) -> Result<Decoded, DecodeError> {
    if data.is_empty() {
        return Err(DecodeError::Invalid("the document is empty".into()));
    }
    let format = normalize_format(format);

    // A label document JSON is accepted under any format; try it first when
    // the payload looks like an object.
    if looks_like_json(data) {
        if let Ok(text) = std::str::from_utf8(data) {
            if let Ok(document) = Document::from_json_str(text) {
                return from_document(&document, target);
            }
        }
    }

    match format.as_str() {
        "image/png" => decode_image(data, ImageFormat::Png, target),
        "image/jpeg" | "image/jpg" => decode_image(data, ImageFormat::Jpeg, target),
        "application/pdf" => {
            let png = rasterize_pdf(data, target.dpi, target.width)?;
            decode_image(&png, ImageFormat::Png, target)
        }
        "application/pwg-raster" => decode_pwg_raster(data, target),
        "application/octet-stream" | "application/vnd.niimbot.raw" => {
            from_raw_rows(data, target)
        }
        "application/json" | "text/plain" => Err(DecodeError::Invalid(
            "the payload is not a label document JSON".into(),
        )),
        other => Err(DecodeError::Unsupported(format!(
            "{other} is not supported; send PDF, PNG, JPEG, PWG raster, a label document JSON or packed rows"
        ))),
    }
}

fn looks_like_json(data: &[u8]) -> bool {
    data.iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| *b == b'{')
}

/// Render a label document and fit it to the printhead.
fn from_document(document: &Document, target: Target) -> Result<Decoded, DecodeError> {
    let rendered =
        render_with_dpi(document, target.dpi).map_err(|e| DecodeError::Invalid(e.to_string()))?;
    if rendered.width_px == u32::from(target.width) {
        check_height(rendered.height_px, target.max_height)?;
        return Ok(Decoded {
            width: target.width,
            rows: rendered.rows,
        });
    }
    let image = rendered.to_gray_image();
    fit_gray(&image, target)
}

fn decode_image(
    data: &[u8],
    format: ImageFormat,
    target: Target,
) -> Result<Decoded, DecodeError> {
    let image = image::load_from_memory_with_format(data, format)
        .map_err(|e| DecodeError::Invalid(format!("cannot decode image: {e}")))?;
    fit_gray(&image.to_luma8(), target)
}

/// Scale a grayscale image to the printhead width, threshold it to 1 bit and
/// pack it into rows.
fn fit_gray(image: &GrayImage, target: Target) -> Result<Decoded, DecodeError> {
    let (source_width, source_height) = (image.width(), image.height());
    if source_width == 0 || source_height == 0 {
        return Err(DecodeError::Invalid("the image has no pixels".into()));
    }
    let width = u32::from(target.width);
    let scaled = if source_width == width {
        image.clone()
    } else {
        let height = ((u64::from(source_height) * u64::from(width)) / u64::from(source_width))
            .max(1) as u32;
        image::imageops::resize(image, width, height, image::imageops::FilterType::Triangle)
    };
    check_height(scaled.height(), target.max_height)?;

    let stride = (target.width as usize).div_ceil(8);
    let mut rows = Vec::with_capacity(scaled.height() as usize);
    for y in 0..scaled.height() {
        let mut row = vec![0u8; stride];
        for x in 0..width {
            if scaled.get_pixel(x, y).0[0] < 128 {
                row[x as usize / 8] |= 0x80 >> (x % 8);
            }
        }
        rows.push(row);
    }
    Ok(Decoded {
        width: target.width,
        rows,
    })
}

fn check_height(height: u32, max: u32) -> Result<(), DecodeError> {
    if height == 0 {
        return Err(DecodeError::Invalid("the label has zero rows".into()));
    }
    if height > max {
        return Err(DecodeError::TooLarge { height, max });
    }
    Ok(())
}

/// Already packed rows at the printhead width.
fn from_raw_rows(data: &[u8], target: Target) -> Result<Decoded, DecodeError> {
    let stride = (target.width as usize).div_ceil(8);
    if data.len() < stride {
        return Err(DecodeError::Invalid(format!(
            "packed data is {} bytes, one row needs {stride}",
            data.len()
        )));
    }
    let height = (data.len() / stride) as u32;
    check_height(height, target.max_height)?;
    let rows = data.chunks_exact(stride).map(|row| row.to_vec()).collect();
    Ok(Decoded {
        width: target.width,
        rows,
    })
}

/// Best-effort PWG/CUPS raster (`RaS2`) decoder: 1-bit rows only.
fn decode_pwg_raster(data: &[u8], target: Target) -> Result<Decoded, DecodeError> {
    if data.len() < 32 || &data[0..4] != b"RaS2" {
        return Err(DecodeError::Invalid(
            "not a PWG raster stream (missing RaS2 sync word)".into(),
        ));
    }
    let be = |offset: usize| {
        u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ])
    };
    let header_len = be(8) as usize;
    let width = be(12);
    let height = be(16);
    let bpp = be(24);
    let bytes_per_line = be(28) as usize;
    if width == 0 || height == 0 || bpp != 1 {
        return Err(DecodeError::Invalid(format!(
            "PWG raster is {width}x{height} at {bpp} bits per pixel; only 1-bit is supported"
        )));
    }
    if header_len >= data.len() || bytes_per_line == 0 {
        return Err(DecodeError::Invalid("PWG raster header is inconsistent".into()));
    }
    if u64::from(width) * u64::from(height) > 100_000_000 {
        return Err(DecodeError::Invalid("PWG raster is too large".into()));
    }
    let available = (data.len() - header_len) / bytes_per_line;
    let height = height.min(available as u32);
    check_height(height, target.max_height)?;

    let mut image = GrayImage::new(width, height);
    for y in 0..height {
        let row = &data[header_len + y as usize * bytes_per_line..][..bytes_per_line];
        for x in 0..width {
            let byte = row[(x / 8) as usize];
            if byte & (0x80 >> (x % 8)) != 0 {
                image.put_pixel(x, y, Luma([0]));
            }
        }
    }
    fit_gray(&image, target)
}

// ---------------------------------------------------------------------------
// PDF rasterization through an external tool
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
/// Locate an executable on `PATH` (honours `PATHEXT` on Windows).
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for extension in &extensions {
            let candidate = dir.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_work_dir() -> Result<PathBuf, DecodeError> {
    let unique = format!(
        "niimbot-ipp-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir)
        .map_err(|e| DecodeError::Io(format!("cannot create {}: {e}", dir.display())))?;
    Ok(dir)
}

/// Rasterize the first PDF page. On Windows this uses the built-in
/// `Windows.Data.Pdf` renderer (no Poppler/MuPDF dependency); elsewhere it
/// shells out to `pdftoppm` or `mutool`.
fn rasterize_pdf(data: &[u8], dpi: u32, width: u16) -> Result<Vec<u8>, DecodeError> {
    #[cfg(windows)]
    {
        let _ = dpi;
        rasterize_pdf_windows(data, width)
    }
    #[cfg(not(windows))]
    {
        let _ = width;
        rasterize_pdf_external(data, dpi)
    }
}

#[cfg(windows)]
fn rasterize_pdf_windows(data: &[u8], width: u16) -> Result<Vec<u8>, DecodeError> {
    use futures::executor::block_on;
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapEncoder;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let win_err = |stage: &str, err: windows::core::Error| {
        DecodeError::Io(format!("Windows.Data.Pdf {stage} failed: {err}"))
    };
    let dir = temp_work_dir()?;
    let result = (|| {
        let pdf = dir.join("input.pdf");
        std::fs::write(&pdf, data)
            .map_err(|e| DecodeError::Io(format!("cannot write {}: {e}", pdf.display())))?;
        let path = pdf
            .to_str()
            .ok_or_else(|| DecodeError::Io("PDF temp path is not UTF-8".into()))?;
        let file = block_on(
            StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
                .map_err(|e| win_err("open file", e))?
                .into_future(),
        )
        .map_err(|e| win_err("load file", e))?;
        let document = block_on(
            PdfDocument::LoadFromFileAsync(&file)
                .map_err(|e| win_err("load", e))?
                .into_future(),
        )
        .map_err(|e| win_err("load", e))?;
        let page = document.GetPage(0).map_err(|e| win_err("page 0", e))?;
        let size = page.Size().map_err(|e| win_err("page size", e))?;
        if size.Width <= 0.0 || size.Height <= 0.0 {
            return Err(DecodeError::Invalid("PDF page has no size".into()));
        }
        let dest_width = u32::from(width).max(1);
        let dest_height =
            ((size.Height / size.Width) * f32::from(width)).round().max(1.0) as u32;
        if dest_height > 16_000 {
            return Err(DecodeError::Invalid(format!(
                "PDF page raster is too tall ({dest_height} rows)"
            )));
        }
        let options = PdfPageRenderOptions::new().map_err(|e| win_err("options", e))?;
        options
            .SetDestinationWidth(dest_width)
            .map_err(|e| win_err("width", e))?;
        options
            .SetDestinationHeight(dest_height)
            .map_err(|e| win_err("height", e))?;
        options
            .SetBitmapEncoderId(
                BitmapEncoder::PngEncoderId().map_err(|e| win_err("PNG encoder", e))?,
            )
            .map_err(|e| win_err("encoder", e))?;
        let stream = InMemoryRandomAccessStream::new().map_err(|e| win_err("stream", e))?;
        block_on(
            page.RenderWithOptionsToStreamAsync(&stream, &options)
                .map_err(|e| win_err("render", e))?
                .into_future(),
        )
        .map_err(|e| win_err("render", e))?;
        let total = stream.Size().map_err(|e| win_err("size", e))?;
        if total == 0 || total > 32 * 1024 * 1024 {
            return Err(DecodeError::Io(format!(
                "Windows.Data.Pdf produced an invalid PNG size ({total} bytes)"
            )));
        }
        let input = stream.GetInputStreamAt(0).map_err(|e| win_err("rewind", e))?;
        let reader = DataReader::CreateDataReader(&input).map_err(|e| win_err("reader", e))?;
        let loaded = block_on(
            reader
                .LoadAsync(total as u32)
                .map_err(|e| win_err("read", e))?
                .into_future(),
        )
        .map_err(|e| win_err("read", e))?;
        let mut bytes = vec![0u8; loaded as usize];
        reader
            .ReadBytes(&mut bytes)
            .map_err(|e| win_err("read bytes", e))?;
        Ok(bytes)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(not(windows))]
fn rasterize_pdf_external(data: &[u8], dpi: u32) -> Result<Vec<u8>, DecodeError> {
    let (tool, program) = if let Some(pdftoppm) = find_in_path("pdftoppm") {
        ("pdftoppm", pdftoppm)
    } else if let Some(mutool) = find_in_path("mutool") {
        ("mutool", mutool)
    } else {
        return Err(DecodeError::Unsupported(
            "application/pdf needs pdftoppm (poppler) or mutool on PATH".into(),
        ));
    };

    let dir = temp_work_dir()?;
    let result = (|| {
        let pdf = dir.join("input.pdf");
        std::fs::write(&pdf, data)
            .map_err(|e| DecodeError::Io(format!("cannot write {}: {e}", pdf.display())))?;
        let output = dir.join("page");
        let status = match tool {
            "pdftoppm" => Command::new(&program)
                .args([
                    "-png",
                    "-r",
                    &dpi.to_string(),
                    "-f",
                    "1",
                    "-l",
                    "1",
                    "-singlefile",
                ])
                .arg(&pdf)
                .arg(&output)
                .status(),
            _ => Command::new(&program)
                .arg("draw")
                .arg("-o")
                .arg(output.with_extension("png"))
                .arg("-r")
                .arg(dpi.to_string())
                .arg(&pdf)
                .arg("1")
                .status(),
        }
        .map_err(|e| DecodeError::Io(format!("cannot run {}: {e}", program.display())))?;
        if !status.success() {
            return Err(DecodeError::Invalid(format!(
                "{tool} failed with {status}"
            )));
        }
        let png = output.with_extension("png");
        std::fs::read(&png)
            .map_err(|e| DecodeError::Io(format!("cannot read {}: {e}", png.display())))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    fn target() -> Target {
        Target {
            width: 16,
            dpi: 300,
            max_height: 100,
        }
    }

    fn png(pixels: &[[u8; 3]]) -> Vec<u8> {
        let width = pixels.len() as u32;
        let mut raw = Vec::new();
        for p in pixels {
            raw.extend_from_slice(p);
        }
        let image = image::RgbImage::from_raw(width, 1, raw).unwrap();
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(
                image.as_raw(),
                width,
                1,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        out
    }

    #[test]
    fn png_is_thresholded_and_packed() {
        // 8 black pixels then 8 white pixels at width 16.
        let mut pixels = vec![[0u8, 0, 0]; 8];
        pixels.extend(vec![[255u8, 255, 255]; 8]);
        let decoded = decode(&png(&pixels), "image/png", target()).unwrap();
        assert_eq!(decoded.width, 16);
        assert_eq!(decoded.rows, vec![vec![0xFF, 0x00]]);
    }

    #[test]
    fn raw_packed_rows_pass_through() {
        let data = [0xF0u8, 0x0F, 0xAA, 0x55];
        let decoded = decode(&data, "application/octet-stream", target()).unwrap();
        assert_eq!(decoded.rows, vec![vec![0xF0, 0x0F], vec![0xAA, 0x55]]);
    }

    #[test]
    fn label_document_json_is_rendered() {
        let json = br#"{
            "version": 1, "width_mm": 1.2, "height_mm": 1.2, "dpi": 300,
            "elements": [{"type": "qr", "x_mm": 0.1, "y_mm": 0.1,
                          "w_mm": 1.0, "h_mm": 1.0, "data": "x"}]
        }"#;
        let decoded = decode(json, "application/octet-stream", target()).unwrap();
        assert_eq!(decoded.width, 16);
        assert!(!decoded.rows.is_empty());
    }

    #[test]
    fn unknown_format_is_unsupported() {
        let err = decode(b"data", "application/postscript", target()).unwrap_err();
        assert!(matches!(err, DecodeError::Unsupported(_)));
    }

    #[test]
    fn oversized_label_is_rejected() {
        // 200 rows of raw data at 2 bytes per row, limit is 100.
        let data = vec![0u8; 200 * 2];
        let err = decode(&data, "application/octet-stream", target()).unwrap_err();
        assert!(matches!(err, DecodeError::TooLarge { height: 200, max: 100 }));
    }

    #[test]
    fn format_normalization_strips_parameters() {
        assert_eq!(normalize_format("Image/PNG; charset=binary"), "image/png");
        assert!(is_supported("application/octet-stream"));
        assert!(!is_supported("application/postscript"));
    }
}
