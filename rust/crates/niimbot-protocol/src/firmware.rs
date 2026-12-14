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
