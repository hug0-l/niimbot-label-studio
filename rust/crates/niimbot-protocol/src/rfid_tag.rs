//! NIIMBOT NTAG213 roll-tag payload (D11 Pro / D11): TEA-ECB + CRC32.
//!
//! Rust port of `analysis/tools/rfid_tag_tool.py` (see
//! `analysis/d11pro_rfid_r5.md` §2.3/§6). The printer's roll tag holds a
//! 120-byte (`0x78`) payload in NTAG213 pages 5..34, TEA-ECB encrypted in
//! 8-byte blocks with the key at RAM `0x207A8`:
//!
//! ```text
//! k0 = 0x0000CCA1, k1 = 0x000072B7, k2 = 0x00006758, k3 = 0x000065C9
//! ```
//!
//! (NTAG213 `PWD_AUTH` password `0x12345678`, PACK `0x5555`.) Decrypted layout:
//!
//! ```text
//! 0x00..0x01  reserved
//! 0x02..0x03  used count (u16 LE)      <- the "RFID lock" counter
//! 0x04..0x07  CRC32(payload[0x00..0x03]) (u32 LE)
//! 0x08..0x0f  UUID (0x88 + UID[0..5]) + 0x0f (0x80)
//! 0x10..0x1f  serial (ASCII, 0-terminated)
//! 0x28..0x34  barcode (ASCII)
//! 0x42..0x43  limit (u16 LE)
//! 0x44        paper type
//! 0x45        density
//! 0x46..0x59  paper name (ASCII)
//! 0x5a        width mm
//! 0x5b        height mm
//! 0x5c        print limit
//! 0x5f        gap mm
//! 0x74..0x77  CRC32(payload[0x08..0x73]) (u32 LE)
//! ```
//!
//! Rewriting a tag with a reset payload (used = 0, `--new-uuid` flips the last
//! UUID byte at `0x0f`) makes the printer's flash-persisted history record
//! lookup miss (`0x102758C`), so a fresh record with `used = 0` is created.

use crate::frame::crc32;

/// Payload size (NTAG213 pages 5..34 = 30 pages × 4 bytes).
pub const PAYLOAD_LEN: usize = 0x78;

/// TEA key words (little-endian, as loaded by the firmware TEA routines).
pub const TEA_KEY: [u32; 4] = [0x0000_CCA1, 0x0000_72B7, 0x0000_6758, 0x0000_65C9];
/// TEA round constant (golden ratio).
pub const TEA_DELTA: u32 = 0x9E37_79B9;
/// TEA rounds (64 Feistel rounds = 32 cycles).
pub const TEA_ROUNDS: u32 = 32;

/// Encrypt one 8-byte block with the firmware TEA key (32 cycles).
pub fn tea_encrypt_block(block: [u8; 8]) -> [u8; 8] {
    let mut v0 = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
    let mut v1 = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let mut sum = 0u32;
    for _ in 0..TEA_ROUNDS {
        sum = sum.wrapping_add(TEA_DELTA);
        v0 = v0.wrapping_add(
            ((v1 << 4).wrapping_add(TEA_KEY[0]))
                ^ (v1.wrapping_add(sum))
                ^ ((v1 >> 5).wrapping_add(TEA_KEY[1])),
        );
        v1 = v1.wrapping_add(
            ((v0 << 4).wrapping_add(TEA_KEY[2]))
                ^ (v0.wrapping_add(sum))
                ^ ((v0 >> 5).wrapping_add(TEA_KEY[3])),
        );
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&v0.to_le_bytes());
    out[4..].copy_from_slice(&v1.to_le_bytes());
    out
}

/// Decrypt one 8-byte block with the firmware TEA key (32 cycles).
pub fn tea_decrypt_block(block: [u8; 8]) -> [u8; 8] {
    let mut v0 = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
    let mut v1 = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let mut sum = TEA_DELTA.wrapping_mul(TEA_ROUNDS);
    for _ in 0..TEA_ROUNDS {
        v1 = v1.wrapping_sub(
            ((v0 << 4).wrapping_add(TEA_KEY[2]))
                ^ (v0.wrapping_add(sum))
                ^ ((v0 >> 5).wrapping_add(TEA_KEY[3])),
        );
        v0 = v0.wrapping_sub(
            ((v1 << 4).wrapping_add(TEA_KEY[0]))
                ^ (v1.wrapping_add(sum))
                ^ ((v1 >> 5).wrapping_add(TEA_KEY[1])),
        );
        sum = sum.wrapping_sub(TEA_DELTA);
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&v0.to_le_bytes());
    out[4..].copy_from_slice(&v1.to_le_bytes());
    out
}

fn apply_blocks<F: Fn([u8; 8]) -> [u8; 8]>(payload: &[u8; PAYLOAD_LEN], f: F) -> [u8; PAYLOAD_LEN] {
    let mut out = [0u8; PAYLOAD_LEN];
    for index in (0..PAYLOAD_LEN).step_by(8) {
        let block: [u8; 8] = payload[index..index + 8].try_into().unwrap();
        out[index..index + 8].copy_from_slice(&f(block));
    }
    out
}

/// TEA-ECB encrypt a 120-byte plaintext payload (pages 5..34 on the tag).
pub fn encrypt_payload(plain: &[u8; PAYLOAD_LEN]) -> [u8; PAYLOAD_LEN] {
    apply_blocks(plain, tea_encrypt_block)
}

/// TEA-ECB decrypt a 120-byte ciphertext payload read from the tag.
pub fn decrypt_payload(cipher: &[u8; PAYLOAD_LEN]) -> [u8; PAYLOAD_LEN] {
    apply_blocks(cipher, tea_decrypt_block)
}

/// One decoded/editable NTAG213 tag payload (plaintext, 120 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagPayload {
    bytes: [u8; PAYLOAD_LEN],
}

fn cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn write_cstr(dst: &mut [u8], text: &str) {
    dst.fill(0);
    let raw = text.as_bytes();
    // Always leave room for the NUL terminator (serial is cut at 15 chars,
    // barcode at 12, like rfid_tag_tool.py).
    let max = dst.len().saturating_sub(1);
    let len = raw.len().min(max);
    dst[..len].copy_from_slice(&raw[..len]);
}

impl TagPayload {
    /// Wrap 120 plaintext payload bytes.
    pub fn from_bytes(bytes: [u8; PAYLOAD_LEN]) -> Self {
        Self { bytes }
    }

    /// Decrypt 120 ciphertext bytes (pages 5..34 read from the tag).
    pub fn from_encrypted(cipher: &[u8; PAYLOAD_LEN]) -> Self {
        Self {
            bytes: decrypt_payload(cipher),
        }
    }

    /// Plaintext payload bytes.
    pub fn as_bytes(&self) -> &[u8; PAYLOAD_LEN] {
        &self.bytes
    }

    /// Encrypted payload bytes (what is written to pages 5..34).
    pub fn encrypted(&self) -> [u8; PAYLOAD_LEN] {
        encrypt_payload(&self.bytes)
    }

    /// `used` counter (u16 LE at `0x02`).
    pub fn used(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0x02], self.bytes[0x03]])
    }

    /// Set the `used` counter.
    pub fn set_used(&mut self, used: u16) {
        self.bytes[0x02..0x04].copy_from_slice(&used.to_le_bytes());
    }

    /// Capacity limit (u16 LE at `0x42`).
    pub fn limit(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0x42], self.bytes[0x43]])
    }

    /// Set the capacity limit.
    pub fn set_limit(&mut self, limit: u16) {
        self.bytes[0x42..0x44].copy_from_slice(&limit.to_le_bytes());
    }

    /// 8-byte payload UUID at `0x08..0x10`.
    pub fn uuid(&self) -> [u8; 8] {
        self.bytes[0x08..0x10].try_into().unwrap()
    }

    /// Copy up to 8 bytes of `uuid` into `0x08..0x10` (zero padded).
    pub fn set_uuid(&mut self, uuid: &[u8]) {
        self.bytes[0x08..0x10].fill(0);
        let len = uuid.len().min(8);
        self.bytes[0x08..0x08 + len].copy_from_slice(&uuid[..len]);
    }

    /// Serial number (`0x10..0x20`, NUL terminated).
    pub fn serial(&self) -> String {
        cstr(&self.bytes[0x10..0x20])
    }

    /// Set the serial number (max 15 chars + NUL).
    pub fn set_serial(&mut self, serial: &str) {
        write_cstr(&mut self.bytes[0x10..0x20], serial);
    }

    /// Roll barcode (`0x28..0x35`, NUL terminated).
    pub fn barcode(&self) -> String {
        cstr(&self.bytes[0x28..0x35])
    }

    /// Set the barcode.
    pub fn set_barcode(&mut self, barcode: &str) {
        write_cstr(&mut self.bytes[0x28..0x35], barcode);
    }

    /// Paper type (`0x44`).
    pub fn paper_type(&self) -> u8 {
        self.bytes[0x44]
    }

    /// Set the paper type.
    pub fn set_paper_type(&mut self, paper_type: u8) {
        self.bytes[0x44] = paper_type;
    }

    /// Print density (`0x45`).
    pub fn density(&self) -> u8 {
        self.bytes[0x45]
    }

    /// Set the print density.
    pub fn set_density(&mut self, density: u8) {
        self.bytes[0x45] = density;
    }

    /// Paper name (`0x46..0x5a`, NUL terminated).
    pub fn paper_name(&self) -> String {
        cstr(&self.bytes[0x46..0x5a])
    }

    /// Set the paper name.
    pub fn set_paper_name(&mut self, name: &str) {
        write_cstr(&mut self.bytes[0x46..0x5a], name);
    }

    /// Paper width in mm (`0x5a`).
    pub fn width_mm(&self) -> u8 {
        self.bytes[0x5a]
    }

    /// Set the paper width in mm.
    pub fn set_width_mm(&mut self, width: u8) {
        self.bytes[0x5a] = width;
    }

    /// Paper height in mm (`0x5b`).
    pub fn height_mm(&self) -> u8 {
        self.bytes[0x5b]
    }

    /// Set the paper height in mm.
    pub fn set_height_mm(&mut self, height: u8) {
        self.bytes[0x5b] = height;
    }

    /// Print limit (`0x5c`).
    pub fn print_limit(&self) -> u8 {
        self.bytes[0x5c]
    }

    /// Set the print limit.
    pub fn set_print_limit(&mut self, print_limit: u8) {
        self.bytes[0x5c] = print_limit;
    }

    /// Gap in mm (`0x5f`).
    pub fn gap_mm(&self) -> u8 {
        self.bytes[0x5f]
    }

    /// Set the gap in mm.
    pub fn set_gap_mm(&mut self, gap: u8) {
        self.bytes[0x5f] = gap;
    }

    /// Stored CRC32 #1 (`0x04..0x08`, covers `0x00..0x04`).
    pub fn crc1(&self) -> u32 {
        u32::from_le_bytes(self.bytes[0x04..0x08].try_into().unwrap())
    }

    /// Stored CRC32 #2 (`0x74..0x78`, covers `0x08..0x74`).
    pub fn crc2(&self) -> u32 {
        u32::from_le_bytes(self.bytes[0x74..0x78].try_into().unwrap())
    }

    /// CRC32 check of `0x00..0x04` against `0x04..0x08`.
    pub fn crc1_ok(&self) -> bool {
        crc32(&self.bytes[0x00..0x04]) == self.crc1()
    }

    /// CRC32 check of `0x08..0x74` against `0x74..0x78`.
    pub fn crc2_ok(&self) -> bool {
        crc32(&self.bytes[0x08..0x74]) == self.crc2()
    }

    /// Recompute both CRC32 fields.
    pub fn fix_crc(&mut self) {
        let c1 = crc32(&self.bytes[0x00..0x04]);
        self.bytes[0x04..0x08].copy_from_slice(&c1.to_le_bytes());
        let c2 = crc32(&self.bytes[0x08..0x74]);
        self.bytes[0x74..0x78].copy_from_slice(&c2.to_le_bytes());
    }

    /// Flip the last payload UUID byte (`0x0f ^= 1`) so the printer's history
    /// record lookup misses and a fresh `used = 0` record is created.
    pub fn flip_uuid_marker(&mut self) {
        self.bytes[0x0f] ^= 0x01;
    }
}

/// Fresh payload template for `make`/`clone` (defaults match the D11 Pro
/// T14x40 roll: TEA key, serial/barcode/UUID from the owner's tag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagTemplate {
    /// `used` counter (default 0).
    pub used: u16,
    /// Capacity limit (default 186).
    pub limit: u16,
    /// Paper type byte (default 1).
    pub paper_type: u8,
    /// Serial number (max 15 chars).
    pub serial: String,
    /// Barcode (max 12 chars).
    pub barcode: String,
    /// Payload UUID bytes (up to 8).
    pub uuid: Vec<u8>,
    /// Print density byte (default 3).
    pub density: u8,
    /// Paper name (default `T14x40`).
    pub paper_name: String,
    /// Width in mm (default 14).
    pub width_mm: u8,
    /// Height in mm (default 40).
    pub height_mm: u8,
    /// Print limit byte (default 0).
    pub print_limit: u8,
    /// Gap in mm (default 2).
    pub gap_mm: u8,
}

impl Default for TagTemplate {
    fn default() -> Self {
        Self {
            used: 0,
            limit: 186,
            paper_type: 1,
            serial: String::new(),
            barcode: String::new(),
            uuid: Vec::new(),
            density: 3,
            paper_name: "T14x40".to_string(),
            width_mm: 14,
            height_mm: 40,
            print_limit: 0,
            gap_mm: 2,
        }
    }
}

impl TagTemplate {
    /// Build a payload from this template, with valid CRC32 fields.
    pub fn build(&self) -> TagPayload {
        let mut payload = TagPayload::from_bytes([0u8; PAYLOAD_LEN]);
        payload.set_used(self.used);
        payload.set_uuid(&self.uuid);
        // `make` in rfid_tag_tool.py always marks the last UUID byte 0x80.
        payload.bytes[0x0f] = 0x80;
        payload.set_serial(&self.serial);
        payload.set_barcode(&self.barcode);
        payload.set_limit(self.limit);
        payload.set_paper_type(self.paper_type);
        payload.set_density(self.density);
        payload.set_paper_name(&self.paper_name);
        payload.set_width_mm(self.width_mm);
        payload.set_height_mm(self.height_mm);
        payload.set_print_limit(self.print_limit);
        payload.set_gap_mm(self.gap_mm);
        payload.fix_crc();
        payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(hex: &str) -> Vec<u8> {
        let clean: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        (0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Vector generated with `analysis/tools/rfid_tag_tool.py make 58 186 1
    /// PC0IB17312001558 08152233 "88 1d 25 9b a3 1e 10 80"`.
    const PLAIN_HEX: &str = "00003a006501ed04881d259ba31e10805043304942313733313230303135350000000000000000003038313532323333000000000000000000000000000000000000ba00010354313478343000000000000000000000000000000e280000000200000000000000000000000000000000000000004f6d4711";
    const CIPHER_HEX: &str = "bba6bc698f71881c4bf4a06f7d9953580f138fc6a584569b0b8d65b54abbe4afeabebae8bb22ebc90a5e73cf078f5e9feabebae8bb22ebc9eabebae8bb22ebc9e28efbd6e5c7630c4d7cfdb68a543737eabebae8bb22ebc937b3ef45ce9926bceabebae8bb22ebc9eabebae8bb22ebc9f59a3ee72ed10bf1";

    #[test]
    fn matches_the_python_tool_vector() {
        let plain: [u8; PAYLOAD_LEN] = unhex(PLAIN_HEX).try_into().unwrap();
        let cipher: [u8; PAYLOAD_LEN] = unhex(CIPHER_HEX).try_into().unwrap();
        assert_eq!(encrypt_payload(&plain), cipher);
        assert_eq!(decrypt_payload(&cipher), plain);

        let payload = TagPayload::from_bytes(plain);
        assert_eq!(payload.used(), 58);
        assert_eq!(payload.limit(), 186);
        assert_eq!(payload.paper_type(), 1);
        assert_eq!(payload.density(), 3);
        assert_eq!(payload.serial(), "PC0IB1731200155");
        assert_eq!(payload.barcode(), "08152233");
        assert_eq!(payload.paper_name(), "T14x40");
        assert_eq!((payload.width_mm(), payload.height_mm()), (14, 40));
        assert_eq!((payload.print_limit(), payload.gap_mm()), (0, 2));
        assert_eq!(payload.crc1(), 0x04ed_0165);
        assert_eq!(payload.crc2(), 0x1147_6d4f);
        assert!(payload.crc1_ok() && payload.crc2_ok());
        assert_eq!(TagPayload::from_encrypted(&cipher), payload);
    }

    #[test]
    fn template_build_reproduces_the_python_vector() {
        let template = TagTemplate {
            used: 58,
            limit: 186,
            paper_type: 1,
            serial: "PC0IB17312001558".to_string(),
            barcode: "08152233".to_string(),
            uuid: unhex("88 1d 25 9b a3 1e 10 80"),
            ..TagTemplate::default()
        };
        let payload = template.build();
        assert_eq!(payload.as_bytes().as_slice(), unhex(PLAIN_HEX).as_slice());
    }

    #[test]
    fn reset_new_uuid_flip_keeps_crcs_valid() {
        let cipher: [u8; PAYLOAD_LEN] = unhex(CIPHER_HEX).try_into().unwrap();
        let mut payload = TagPayload::from_encrypted(&cipher);
        payload.set_used(0);
        payload.flip_uuid_marker();
        payload.fix_crc();
        assert_eq!(payload.used(), 0);
        assert_eq!(payload.uuid()[7], 0x81);
        assert!(payload.crc1_ok() && payload.crc2_ok());
        // Round-trips through the encrypted form.
        let round = TagPayload::from_encrypted(&payload.encrypted());
        assert_eq!(round, payload);
        // First CRC covers used (0x00..0x04) so it changed.
        assert_ne!(payload.crc1(), 0x04ed_0165);
    }

    #[test]
    fn crc_failure_is_detected() {
        let plain: [u8; PAYLOAD_LEN] = unhex(PLAIN_HEX).try_into().unwrap();
        let mut payload = TagPayload::from_bytes(plain);
        payload.set_used(59);
        assert!(!payload.crc1_ok());
        assert!(payload.crc2_ok());
        payload.fix_crc();
        assert!(payload.crc1_ok() && payload.crc2_ok());
    }
}
