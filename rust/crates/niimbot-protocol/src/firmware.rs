//! NIIMBOT firmware image header (little endian), per the community wiki.
//!
//! Layout of an uncompressed image:
//!
//! ```text
//! 0x00  u8   signature (0x18)
//! 0x01  3    random bytes (treated as zero for the header CRC)
//! 0x04  u32  length of the firmware data
//! 0x08  u32  CRC32 of the firmware data
//! 0x0C  u32  reserved
//! 0x10  u32  reserved
//! 0x14  u16  firmware version
//! 0x16  u16  device model id
//! 0x18  u32  CRC32 of 0x00..=0x17 with bytes 0x01..=0x03 zeroed
//! 0x1C  ...  firmware data
//! ```
//!
//! Compressed images (first seen on B1 Pro, DEFLATE) share the header but put
//! extra fields at 0x1C, so the payload CRC check below only applies to plain
//! images - see [`compression_hint`].
//!
//! Flashing the wrong image can brick the printer; this module only parses.

use crate::frame::crc32;

/// Firmware signature byte.
pub const FIRMWARE_SIGNATURE: u8 = 0x18;
/// Header size (payload starts here).
pub const FIRMWARE_HEADER_LEN: usize = 0x1C;

/// Parsed firmware header fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareHeader {
    /// Declared payload length.
    pub data_len: u32,
    /// Declared CRC32 of the payload.
    pub data_crc32: u32,
    /// Firmware version.
    pub version: u16,
    /// Device model id.
    pub model_id: u16,
    /// Stored header CRC32.
    pub header_crc32: u32,
}

/// Result of a full firmware image check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareCheck {
    /// Parsed header.
    pub header: FirmwareHeader,
    /// Payload offset (always [`FIRMWARE_HEADER_LEN`] for plain images).
    pub payload_offset: usize,
    /// Payload length actually present.
    pub payload_len: usize,
    /// Whether the payload CRC matches the header.
    pub payload_crc_ok: bool,
}

/// Firmware image errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareError {
    /// Image shorter than the header.
    TooShort(usize),
    /// Wrong signature byte.
    BadSignature(u8),
    /// Header CRC mismatch.
    BadHeaderCrc { expected: u32, found: u32 },
    /// Declared payload length exceeds the file.
    DataLengthOutOfRange { declared: u32, available: usize },
    /// Payload CRC did not match for a non-compressed image.
    PayloadCrcMismatch { expected: u32, actual: u32 },
    /// Compressed DEFLATE containers are not supported by the plain-image path.
    CompressedNotSupported,
}

impl std::fmt::Display for FirmwareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FirmwareError::TooShort(len) => {
                write!(f, "firmware image is {len} bytes, shorter than the header")
            }
            FirmwareError::BadSignature(sig) => {
                write!(f, "bad firmware signature 0x{sig:02x} (expected 0x18)")
            }
            FirmwareError::BadHeaderCrc { expected, found } => {
                write!(f, "header CRC32 mismatch: stored 0x{found:08x}, computed 0x{expected:08x}")
            }
            FirmwareError::DataLengthOutOfRange { declared, available } => write!(
                f,
                "firmware declares {declared} payload bytes but only {available} are present"
            ),
            FirmwareError::PayloadCrcMismatch { expected, actual } => write!(
                f,
                "firmware payload CRC32 mismatch: header 0x{expected:08x}, payload 0x{actual:08x}"
            ),
            FirmwareError::CompressedNotSupported => {
                f.write_str("compressed DEFLATE firmware containers are not supported yet")
            }
        }
    }
}

impl std::error::Error for FirmwareError {}

fn header_crc(data: &[u8]) -> u32 {
    // CRC32 of 0x00..=0x17, with the random bytes 0x01..=0x03 treated as zero.
    let mut copy = data[..0x18].to_vec();
    copy[1..4].fill(0);
    crc32(&copy)
}

/// Parse and validate the header (signature + header CRC).
pub fn parse_header(data: &[u8]) -> Result<FirmwareHeader, FirmwareError> {
    if data.len() < FIRMWARE_HEADER_LEN {
        return Err(FirmwareError::TooShort(data.len()));
    }
    if data[0] != FIRMWARE_SIGNATURE {
        return Err(FirmwareError::BadSignature(data[0]));
    }
    let header = FirmwareHeader {
        data_len: u32::from_le_bytes(data[4..8].try_into().unwrap()),
        data_crc32: u32::from_le_bytes(data[8..12].try_into().unwrap()),
        version: u16::from_le_bytes(data[0x14..0x16].try_into().unwrap()),
        model_id: u16::from_le_bytes(data[0x16..0x18].try_into().unwrap()),
        header_crc32: u32::from_le_bytes(data[0x18..0x1C].try_into().unwrap()),
    };
    let expected = header_crc(data);
    if expected != header.header_crc32 {
        return Err(FirmwareError::BadHeaderCrc {
            expected,
            found: header.header_crc32,
        });
    }
    Ok(header)
}

/// Parse the header and compare the payload CRC (plain images only).
pub fn verify(data: &[u8]) -> Result<FirmwareCheck, FirmwareError> {
    let header = parse_header(data)?;
    let available = data.len() - FIRMWARE_HEADER_LEN;
    if header.data_len as usize > available {
        return Err(FirmwareError::DataLengthOutOfRange {
            declared: header.data_len,
            available,
        });
    }
    let payload = &data[FIRMWARE_HEADER_LEN..FIRMWARE_HEADER_LEN + header.data_len as usize];
    Ok(FirmwareCheck {
        header,
        payload_offset: FIRMWARE_HEADER_LEN,
        payload_len: payload.len(),
        payload_crc_ok: crc32(payload) == header.data_crc32,
    })
}

/// Validated description of a plain `0x18` firmware image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwarePlan {
    /// Raw version field from the header.
    pub version_raw: u16,
    /// Target major version sent to `StartFirmwareUpgrade`.
    pub major: u8,
    /// Target minor version sent to `StartFirmwareUpgrade`.
    pub minor: u8,
    /// Device model id in the header (D11 Pro family = 528).
    pub model_id: u16,
    /// Declared payload size.
    pub payload_len: usize,
    /// Whole-file size in bytes.
    pub total_len: usize,
    /// CRC32 of the whole file (announced to the printer with `0x91`).
    pub whole_crc32: u32,
    /// Number of 200-byte chunks the printer will request.
    pub chunks: usize,
}

/// Validate a plain `0x18` firmware image and build the transfer plan.
///
/// Compressed DEFLATE containers are rejected until the repacker/flasher
/// supports them; the D11 Pro 4.28 image is a plain header + payload image.
pub fn plan_image(data: &[u8]) -> Result<FirmwarePlan, FirmwareError> {
    let check = verify(data)?;
    if compression_hint(data) && !check.payload_crc_ok {
        return Err(FirmwareError::CompressedNotSupported);
    }
    if !check.payload_crc_ok {
        return Err(FirmwareError::PayloadCrcMismatch {
            expected: check.header.data_crc32,
            actual: crc32(&data[FIRMWARE_HEADER_LEN..FIRMWARE_HEADER_LEN + check.payload_len]),
        });
    }
    let (major, minor) = decode_version(check.header.version);
    Ok(FirmwarePlan {
        version_raw: check.header.version,
        major,
        minor,
        model_id: check.header.model_id,
        payload_len: check.payload_len,
        total_len: data.len(),
        whole_crc32: crc32(data),
        chunks: data.len().div_ceil(200),
    })
}

/// Parse a `PrinterInfo 0x08` model-id response (`[VV, 00]` or `[VV, WW]`).
pub fn parse_model_id_response(data: &[u8]) -> Option<u16> {
    match data {
        [] => None,
        [single] => Some(u16::from(*single) << 8),
        [high, low, ..] => Some(u16::from_be_bytes([*high, *low])),
    }
}

/// Parse a `PrinterInfo 0x09` software-version response on the D11 Pro
/// (`[major, minor]`, e.g. `[4, 27]` -> 4.27).
pub fn parse_software_version_response(data: &[u8]) -> Option<(u8, u8)> {
    match data {
        [major, minor, ..] => Some((*major, *minor)),
        _ => None,
    }
}

/// Parse a `PrinterInfo 0x0c` hardware-version response on the D11 Pro
/// (`[major, minor]`, e.g. `04 01` -> 4.1; the `#20001` console line prints
/// it as `V04.01`).
pub fn parse_hardware_version_response(data: &[u8]) -> Option<(u8, u8)> {
    match data {
        [major, minor, ..] => Some((*major, *minor)),
        _ => None,
    }
}

/// Whether the printer model id can accept an image with `image_model`.
///
/// D11_H (528) and D11_Pro (531) share the same 4.28 official image whose
/// header model field is `0x0210` (528).
pub fn model_compatible(printer_model: u16, image_model: u16) -> bool {
    printer_model == image_model
        || matches!((printer_model, image_model), (528, 531) | (531, 528))
}

/// Model/version guard before flashing. Returns non-fatal warnings for
/// `force`; without `force` a mismatch is a hard error.
pub fn check_compatibility(
    plan: &FirmwarePlan,
    printer_model: Option<u16>,
    printer_version: Option<(u8, u8)>,
    force: bool,
) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    let target = format!("{}.{:02}", plan.major, plan.minor);

    match printer_model {
        Some(model) if model_compatible(model, plan.model_id) => {}
        Some(model) if force => warnings.push(format!(
            "model mismatch ignored by --force: printer model {model}, firmware header model {}",
            plan.model_id
        )),
        Some(model) => return Err(format!(
            "model mismatch: printer reports model {model}, firmware header says {} (expected D11_H/D11_Pro shared family). Refusing to flash; use force only if you accept the brick risk.",
            plan.model_id
        )),
        None if force => warnings.push(
            "printer model unknown; force continues anyway (dangerous)".to_string(),
        ),
        None => return Err(
            "could not read printer model id; refusing to flash. Use force only if you accept the brick risk."
                .to_string(),
        ),
    }

    match printer_version {
        Some((cur_major, cur_minor)) => {
            let current = format!("{cur_major}.{cur_minor:02}");
            if plan.major != cur_major {
                if force {
                    warnings.push(format!(
                        "major-version mismatch ignored by force: printer {current}, firmware {target}"
                    ));
                } else {
                    return Err(format!(
                        "major firmware version mismatch: printer has {current}, image is {target}; different major versions can brick the printer. Refusing to flash."
                    ));
                }
            } else if (plan.major, plan.minor) <= (cur_major, cur_minor) {
                if force {
                    warnings.push(format!(
                        "version guard ignored by force: printer {current}, firmware {target} (some printers reject equal/downgrade at the first chunk)"
                    ));
                } else {
                    return Err(format!(
                        "firmware {target} is not newer than the printer's {current}; some models refuse equal/downgrade flashes. Refusing to flash without force."
                    ));
                }
            }
        }
        None if force => warnings.push(
            "printer software version unknown; force continues anyway (dangerous)".to_string(),
        ),
        None => return Err(
            "could not read printer firmware version; refusing to flash. Use force only if you accept the brick risk."
                .to_string(),
        ),
    }
    Ok(warnings)
}

/// Decode the header version field into `(major, minor)`.
///
/// D11 Pro firmware 4.28 stores `0x01AC` (= 428 decimal), so versions in the
/// decimal form are split by 100. Older YC images (e.g. B1 5.22) store a
/// packed `0x0516` word; when the raw value exceeds 999 it is treated as
/// `high byte = major, low byte = minor`.
pub fn decode_version(raw: u16) -> (u8, u8) {
    if raw > 999 {
        ((raw >> 8) as u8, (raw & 0xFF) as u8)
    } else {
        ((raw / 100) as u8, (raw % 100) as u8)
    }
}

/// Format a decoded firmware version as `major.minor` (`4.28`).
pub fn format_version(raw: u16) -> String {
    let (major, minor) = decode_version(raw);
    format!("{major}.{minor:02}")
}

/// Heuristic for a DEFLATE-compressed image: the block-size marker at 0x20 is
/// normally `0x8000` little endian. Only meaningful when the payload CRC fails.
pub fn compression_hint(data: &[u8]) -> bool {
    data.len() >= 0x24 && data[0x20..0x24] == [0x00, 0x80, 0x00, 0x00]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(version: u16, model: u16, payload: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; FIRMWARE_HEADER_LEN];
        data[0] = FIRMWARE_SIGNATURE;
        data[1..4].copy_from_slice(&[0x99, 0xBE, 0x4A]);
        data[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        data[8..12].copy_from_slice(&crc32(payload).to_le_bytes());
        data[0x14..0x16].copy_from_slice(&version.to_le_bytes());
        data[0x16..0x18].copy_from_slice(&model.to_le_bytes());
        let crc = header_crc(&data);
        data[0x18..0x1C].copy_from_slice(&crc.to_le_bytes());
        data.extend_from_slice(payload);
        data
    }

    #[test]
    fn parses_and_verifies_a_plain_image() {
        let payload = [1u8, 2, 3, 4, 5];
        let image = build(0x0121, 0x0310, &payload);
        let check = verify(&image).unwrap();
        assert_eq!(check.header.version, 0x0121);
        assert_eq!(check.header.model_id, 0x0310);
        assert_eq!(check.payload_len, payload.len());
        assert!(check.payload_crc_ok);
        assert!(!compression_hint(&image));
    }

    #[test]
    fn rejects_bad_signature_and_crc() {
        let mut image = build(1, 2, &[7, 8, 9]);
        image[0] = 0x19;
        assert_eq!(parse_header(&image), Err(FirmwareError::BadSignature(0x19)));

        let mut image = build(1, 2, &[7, 8, 9]);
        image[0x18] ^= 0xFF;
        assert!(matches!(parse_header(&image), Err(FirmwareError::BadHeaderCrc { .. })));

        let image = build(1, 2, &[7, 8, 9]);
        assert_eq!(parse_header(&image[..0x10]), Err(FirmwareError::TooShort(0x10)));
    }

    #[test]
    fn decodes_decimal_and_packed_versions() {
        assert_eq!(decode_version(428), (4, 28));
        assert_eq!(format_version(428), "4.28");
        assert_eq!(decode_version(0x0516), (5, 22));
        assert_eq!(format_version(0x0516), "5.22");
    }

    #[test]
    fn flag_truncated_payload_and_detect_crc_mismatch() {
        let mut image = build(1, 2, &[7, 8, 9, 10]);
        let declared = u32::from_le_bytes(image[4..8].try_into().unwrap());
        image[4..8].copy_from_slice(&(declared + 100).to_le_bytes());
        let crc = header_crc(&image);
        image[0x18..0x1C].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(verify(&image), Err(FirmwareError::DataLengthOutOfRange { .. })));

        let mut image = build(1, 2, &[7, 8, 9, 10]);
        image[0x1C] ^= 0xFF;
        let check = verify(&image).unwrap();
        assert!(!check.payload_crc_ok);
    }
}
