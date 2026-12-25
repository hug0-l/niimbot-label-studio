//! 16-level grayscale rendering (the printer's "V16" path).
//!
//! The document is composed on an 8-bit luminance canvas (0 = black,
//! 255 = white) exactly like the 1-bit path, then quantized to 4-bit levels
//! with the kernel recovered from the native renderer
//! (`analysis/label_design.md` §5.7): the ink value `255 - luminance` is
//! quantized with step 16 and printed through the `level * 17` LUT, and the
//! error is diffused with weights 5/16 right, 2/16 bottom-left, 6/16 bottom,
//! 3/16 bottom-right (serpentine off).
//!
//! Level 0 is blank (white). Levels pack two dots per byte, high nibble first,
//! and split into the printer's `0x8d` row payloads; runs of blank rows become
//! `0x84` payloads.

use std::path::Path;

use image::{ExtendedColorType, GrayImage, ImageEncoder, Luma};
use niimbot_protocol::{opcodes, payload, Frame};

use crate::error::RenderError;

/// Error-diffusion kernel weights: right, bottom-left, bottom, bottom-right,
/// out of 16.
pub const GRAY_KERNEL: [u8; 4] = [5, 2, 6, 3];

/// Number of gray levels (4 bits per dot).
pub const GRAY_LEVELS: u8 = 16;

/// A finished 16-level raster.
///
/// `levels` holds one 4-bit level per dot, row-major: `0` is white (no ink)
/// and `15` is solid black.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayRendered {
    /// Raster width in dots.
    pub width_px: u32,
    /// Raster height in dots.
    pub height_px: u32,
    /// One level (`0..=15`) per dot, row-major.
    pub levels: Vec<u8>,
}

impl GrayRendered {
    /// Bytes per packed row: two dots per byte, `ceil(width_px / 2)`.
    pub fn row_bytes(&self) -> usize {
        (self.width_px as usize).div_ceil(2)
    }

    /// Level at one dot; out-of-range coordinates are white (0).
    pub fn level(&self, x: u32, y: u32) -> u8 {
        if x >= self.width_px || y >= self.height_px {
            return 0;
        }
        self.levels[y as usize * self.width_px as usize + x as usize]
    }

    /// One row of levels.
    pub fn row(&self, y: u32) -> &[u8] {
        let w = self.width_px as usize;
        &self.levels[y as usize * w..(y as usize + 1) * w]
    }

    /// Whether a row contains no ink.
    pub fn is_blank_row(&self, y: u32) -> bool {
        self.row(y).iter().all(|&level| level == 0)
    }

    /// Number of dots with a non-zero level.
    pub fn ink_count(&self) -> usize {
        self.levels.iter().filter(|&&level| level != 0).count()
    }

    /// Two dots per byte, high nibble first; odd widths pad the last nibble
    /// with 0.
    pub fn packed(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.row_bytes() * self.height_px as usize);
        for y in 0..self.height_px {
            out.extend_from_slice(&pack_levels(self.row(y)));
        }
        out
    }

    /// 8-bit preview: each level expanded through the `level * 17` LUT.
    pub fn to_gray_image(&self) -> GrayImage {
        let mut img = GrayImage::new(self.width_px, self.height_px);
        for y in 0..self.height_px {
            for x in 0..self.width_px {
                img.put_pixel(x, y, Luma([self.level(x, y) * 17]));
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

    /// Write the level*17 preview PNG.
    pub fn write_png(&self, path: impl AsRef<Path>) -> Result<(), RenderError> {
        let path = path.as_ref();
        self.to_gray_image()
            .save(path)
            .map_err(|e| RenderError::Png(format!("{}: {e}", path.display())))
    }

    /// Write the packed 4-bit rows.
    pub fn write_bin(&self, path: impl AsRef<Path>) -> Result<(), RenderError> {
        std::fs::write(path, self.packed())?;
        Ok(())
    }

    /// Split into `0x8d` row payloads, collapsing blank rows into `0x84` runs.
    pub fn row_payloads(&self) -> Result<Vec<GrayRowPayload>, RenderError> {
        if self.height_px > u16::MAX as u32 {
            return Err(RenderError::InvalidDocument(format!(
                "grayscale raster is {} rows; the protocol row index is 16-bit",
                self.height_px
            )));
        }
        let mut out = Vec::new();
        let mut y = 0u32;
        while y < self.height_px {
            if self.is_blank_row(y) {
                let mut repeat = 1u32;
                while repeat < u8::MAX as u32
                    && y + repeat < self.height_px
                    && self.is_blank_row(y + repeat)
                {
                    repeat += 1;
                }
                let row = y as u16;
                let repeat = repeat as u8;
                out.push(GrayRowPayload {
                    row,
                    repeat,
                    blank: true,
                    payload: payload::gray_blank_row_payload(row, repeat),
                });
                y += u32::from(repeat);
            } else {
                let row = y as u16;
                out.push(GrayRowPayload {
                    row,
                    repeat: 1,
                    blank: false,
                    payload: payload::gray_row_payload(row, 1, self.row(y)),
                });
                y += 1;
            }
        }
        Ok(out)
    }

    /// The `0x8d` frames for this raster (16-bit length framing).
    pub fn row_frames(&self) -> Result<Vec<Frame>, RenderError> {
        Ok(self
            .row_payloads()?
            .into_iter()
            .map(|row| row.frame())
            .collect())
    }

    /// Rotate the raster clockwise by a quarter-turn multiple (0/90/180/270).
    ///
    /// 90 and 270 swap the width and height, mirroring `Rendered::rotate`.
    pub fn rotate(&self, degrees: u16) -> Result<GrayRendered, RenderError> {
        let degrees = degrees % 360;
        if !matches!(degrees, 0 | 90 | 180 | 270) {
            return Err(RenderError::InvalidDocument(format!(
                "print rotation must be 0, 90, 180 or 270 degrees, got {degrees}"
            )));
        }
        if degrees == 0 {
            return Ok(self.clone());
        }
        let swap = degrees != 180;
        let width_px = if swap { self.height_px } else { self.width_px };
        let height_px = if swap { self.width_px } else { self.height_px };
        let mut levels = vec![0u8; width_px as usize * height_px as usize];
        for y in 0..height_px {
            for x in 0..width_px {
                // Inverse of the clockwise mapping: destination (x, y) <- source.
                let (sx, sy) = match degrees {
                    90 => (y, self.height_px - 1 - x),
                    180 => (self.width_px - 1 - x, self.height_px - 1 - y),
                    _ => (self.width_px - 1 - y, x),
                };
                levels[y as usize * width_px as usize + x as usize] = self.level(sx, sy);
            }
        }
        Ok(GrayRendered {
            width_px,
            height_px,
            levels,
        })
    }

    /// Pad the raster on the right with white (level 0) dots up to `width_px`.
    ///
    /// Mirror of `Rendered::padded_to_width`: narrower rasters are extended
    /// to the printhead width, wider ones are an error.
    pub fn padded_to_width(&self, width_px: u32) -> Result<GrayRendered, RenderError> {
        if width_px < self.width_px {
            return Err(RenderError::InvalidDocument(format!(
                "cannot pad a {} dot grayscale raster down to {width_px} dots",
                self.width_px
            )));
        }
        if width_px == self.width_px {
            return Ok(self.clone());
        }
        let mut levels = vec![0u8; width_px as usize * self.height_px as usize];
        for y in 0..self.height_px {
            let src = self.row(y);
            let start = y as usize * width_px as usize;
            levels[start..start + src.len()].copy_from_slice(src);
        }
        Ok(GrayRendered {
            width_px,
            height_px: self.height_px,
            levels,
        })
    }
}

/// One `0x8d` row payload (a data row or a run of blank rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayRowPayload {
    /// First row index covered.
    pub row: u16,
    /// Number of rows covered (1 for data rows, 1..=255 for blank runs).
    pub repeat: u8,
    /// Whether this is a `0x84` blank-row run.
    pub blank: bool,
    /// Raw `0x8d` payload bytes.
    pub payload: Vec<u8>,
}

impl GrayRowPayload {
    /// The framed command for this payload.
    pub fn frame(&self) -> Frame {
        Frame::new(opcodes::PRINT_ROW_GRAY, self.payload.clone()).with_len16(true)
    }
}

/// Pack one row of levels: two dots per byte, high nibble first.
pub fn pack_levels(levels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(levels.len().div_ceil(2));
    for pair in levels.chunks(2) {
        let high = pair[0] & 0x0F;
        let low = pair.get(1).copied().unwrap_or(0) & 0x0F;
        out.push((high << 4) | low);
    }
    out
}

/// Quantize 8-bit luminance (0 = black, 255 = white) to 4-bit levels.
///
/// `ink = 255 - luminance`, `level = clamp(round(ink / 16), 0, 15)`, the
/// printed value is `level * 17`, and the quantization error is diffused with
/// [`GRAY_KERNEL`].
pub fn quantize_luminance(
    width: u32,
    height: u32,
    luminance: &[u8],
) -> Result<GrayRendered, RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::InvalidDocument(
            "grayscale raster needs a non-zero width and height".into(),
        ));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| RenderError::InvalidDocument("grayscale raster is too large".into()))?;
    if luminance.len() != expected {
        return Err(RenderError::InvalidDocument(format!(
            "luminance buffer is {} bytes, expected {expected} for {width}x{height}",
            luminance.len()
        )));
    }

    let w = width as usize;
    let h = height as usize;
    let mut buffer: Vec<f64> = luminance.iter().map(|&l| f64::from(255 - l)).collect();
    let mut levels = vec![0u8; expected];
    let [right, bottom_left, bottom, bottom_right] =
        GRAY_KERNEL.map(|weight| f64::from(weight) / 16.0);
    for y in 0..h {
        for x in 0..w {
            let index = y * w + x;
            let value = buffer[index];
            let level = (value / 16.0).round().clamp(0.0, 15.0) as u8;
            levels[index] = level;
            let error = value - f64::from(level) * 17.0;
            if x + 1 < w {
                buffer[index + 1] += error * right;
            }
            if y + 1 < h {
                if x > 0 {
                    buffer[index + w - 1] += error * bottom_left;
                }
                buffer[index + w] += error * bottom;
                if x + 1 < w {
                    buffer[index + w + 1] += error * bottom_right;
                }
            }
        }
    }
    Ok(GrayRendered {
        width_px: width,
        height_px: height,
        levels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_sums_to_sixteen() {
        assert_eq!(GRAY_KERNEL.iter().map(|&k| u32::from(k)).sum::<u32>(), 16);
    }

    #[test]
    fn quantizes_known_luminance() {
        let one = |luma: u8| {
            quantize_luminance(1, 1, &[luma])
                .expect("1x1 raster")
                .levels[0]
        };
        assert_eq!(one(255), 0, "white -> no ink");
        assert_eq!(one(0), 15, "black -> full ink");
        assert_eq!(one(239), 1, "ink 16 -> level 1");
        assert_eq!(one(128), 8, "ink 127 -> 7.94 -> 8");
        assert_eq!(one(247), 1, "ink 8 -> exactly half a step, rounds away");
    }

    #[test]
    fn packs_high_nibble_first() {
        assert_eq!(pack_levels(&[1, 2, 3, 4]), vec![0x12, 0x34]);
        assert_eq!(pack_levels(&[5, 6, 7]), vec![0x56, 0x70]);
        assert_eq!(pack_levels(&[]), Vec::<u8>::new());
    }

    #[test]
    fn rotates_and_pads_gray_levels() {
        // 2x1 raster: levels [1, 2].
        let raster = GrayRendered {
            width_px: 2,
            height_px: 1,
            levels: vec![1, 2],
        };
        let r90 = raster.rotate(90).unwrap();
        assert_eq!((r90.width_px, r90.height_px), (1, 2));
        // Clockwise 90: source (sx, sy) -> dst (x, y) with sx = y, sy = h-1-x.
        // dest (0,0) <- src (0,0) = 1; dest (0,1) <- src (1, 0) = 2.
        assert_eq!(r90.levels, vec![1, 2]);
        assert_eq!(raster.rotate(180).unwrap().levels, vec![2, 1]);
        assert_eq!(raster.rotate(270).unwrap().levels, vec![2, 1]);
        assert!(matches!(
            raster.rotate(45),
            Err(RenderError::InvalidDocument(_))
        ));

        let padded = raster.padded_to_width(4).unwrap();
        assert_eq!((padded.width_px, padded.height_px), (4, 1));
        assert_eq!(padded.levels, vec![1, 2, 0, 0]);
        assert!(raster.padded_to_width(1).is_err());
        assert_eq!(raster.padded_to_width(2).unwrap(), raster);
    }
}
