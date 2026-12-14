//! Raster canvas and the packed 1-bit result.

use std::path::Path;

use image::{ExtendedColorType, GrayImage, ImageEncoder, Luma};

use crate::error::RenderError;
use crate::geometry::row_stride;

/// A finished 1-bit raster.
///
/// `rows[y]` holds the packed bytes of pixel row `y`, MSB first, with
/// `ceil(width_px / 8)` bytes per row. A set bit means a black dot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// Raster width in dots.
    pub width_px: u32,
    /// Raster height in dots.
    pub height_px: u32,
    /// One packed byte vector per pixel row (`row_stride` bytes each).
    pub rows: Vec<Vec<u8>>,
}

impl Rendered {
    /// Bytes per packed row.
    pub fn row_stride(&self) -> usize {
        row_stride(self.width_px)
    }

    /// All rows concatenated, i.e. the printer bitmap payload.
    pub fn packed(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.row_stride() * self.height_px as usize);
        for row in &self.rows {
            out.extend_from_slice(row);
        }
        out
    }

    /// Rebuild a raster from a packed buffer (inverse of [`Rendered::packed`]).
    pub fn from_packed(width_px: u32, height_px: u32, data: &[u8]) -> Result<Self, RenderError> {
        if width_px == 0 || height_px == 0 {
            return Err(RenderError::InvalidDocument(
                "packed raster needs a non-zero width and height".into(),
            ));
        }
        let stride = row_stride(width_px);
        let expected = stride * height_px as usize;
        if data.len() != expected {
            return Err(RenderError::InvalidDocument(format!(
                "packed raster is {} bytes, expected {expected} for {width_px}x{height_px}",
                data.len()
            )));
        }
        let rows = data.chunks(stride).map(|chunk| chunk.to_vec()).collect();
        Ok(Self {
            width_px,
            height_px,
            rows,
        })
    }

    /// Test one dot. Out-of-range coordinates are treated as white.
    pub fn pixel(&self, x: u32, y: u32) -> bool {
        if x >= self.width_px || y >= self.height_px {
            return false;
        }
        let byte = self.rows[y as usize][(x / 8) as usize];
        byte & (0x80 >> (x % 8)) != 0
    }

    /// Number of black dots.
    pub fn ink_count(&self) -> usize {
        self.rows
            .iter()
            .map(|row| row.iter().map(|b| b.count_ones() as usize).sum::<usize>())
            .sum()
    }

    /// 8-bit grayscale preview (0 = black, 255 = white).
    pub fn to_gray_image(&self) -> GrayImage {
        let mut img = GrayImage::new(self.width_px, self.height_px);
        for y in 0..self.height_px {
            for x in 0..self.width_px {
                let value = if self.pixel(x, y) { 0 } else { 255 };
                img.put_pixel(x, y, Luma([value]));
            }
        }
        img
    }

    /// Encode the preview as an 8-bit grayscale PNG.
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, RenderError> {
        let img = self.to_gray_image();
        let mut buf = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut buf);
        encoder
            .write_image(
                img.as_raw(),
                self.width_px,
                self.height_px,
                ExtendedColorType::L8,
            )
            .map_err(|e| RenderError::Png(e.to_string()))?;
        Ok(buf)
    }

    /// Write the PNG preview. The extension should be `.png`.
    pub fn write_png(&self, path: impl AsRef<Path>) -> Result<(), RenderError> {
        let path = path.as_ref();
        self.to_gray_image()
            .save(path)
            .map_err(|e| RenderError::Png(format!("{}: {e}", path.display())))
    }

    /// Write the packed 1-bit rows.
    pub fn write_bin(&self, path: impl AsRef<Path>) -> Result<(), RenderError> {
        std::fs::write(path, self.packed())?;
        Ok(())
    }
}

/// 8-bit grayscale drawing surface; white is 255, full black is 0.
#[derive(Debug, Clone)]
pub(crate) struct Canvas {
    width: u32,
    height: u32,
    gray: Vec<u8>,
}

impl Canvas {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            gray: vec![255; width as usize * height as usize],
        }
    }

    /// Paint a solid black rectangle, clipped to the canvas.
    pub(crate) fn fill_rect(&mut self, x: i64, y: i64, w: i64, h: i64) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width as i64);
        let y1 = (y + h).min(self.height as i64);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for yy in y0..y1 {
            let row = yy as usize * self.width as usize;
            for xx in x0..x1 {
                self.gray[row + xx as usize] = 0;
            }
        }
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    /// The luminance buffer, row-major (0 = black, 255 = white).
    pub(crate) fn luma(&self) -> &[u8] {
        &self.gray
    }

    /// Darken one dot to at most `luma` (grayscale image paste).
    pub(crate) fn blend_luma(&mut self, x: i64, y: i64, luma: u8) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let idx = y as usize * self.width as usize + x as usize;
        self.gray[idx] = self.gray[idx].min(luma);
    }

    /// Blend black ink with `coverage` (0 = none, 255 = solid) at one dot.
    pub(crate) fn blend(&mut self, x: i64, y: i64, coverage: u8) {
        if coverage == 0 || x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let idx = y as usize * self.width as usize + x as usize;
        let a = coverage as u32;
        let v = self.gray[idx] as u32;
        self.gray[idx] = ((v * (255 - a)) / 255) as u8;
    }

    /// Threshold the grayscale canvas into the packed 1-bit result.
    ///
    /// A dot is black when its luminance is below 128.
    pub(crate) fn to_rendered(&self) -> Rendered {
        let stride = row_stride(self.width);
        let mut rows = Vec::with_capacity(self.height as usize);
        for y in 0..self.height as usize {
            let mut row = vec![0u8; stride];
            let base = y * self.width as usize;
            for x in 0..self.width as usize {
                if self.gray[base + x] < 128 {
                    row[x >> 3] |= 0x80 >> (x & 7);
                }
            }
            rows.push(row);
        }
        Rendered {
            width_px: self.width,
            height_px: self.height,
            rows,
        }
    }
}
