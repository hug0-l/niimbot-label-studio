//! D11 Pro 4.28 firmware patch builder (Rust port of
//! `analysis/tools/fw_patch.py`).
//!
//! Builds a patched `D11_Pro_4.28.bin` for the R5 RFID consumable lock
//! (`analysis/d11pro_rfid_r5.md` §4/§6, `analysis/d11pro_rfid_patch_image.md`):
//! applies byte patches to the payload, recomputes the payload CRC32 (header
//! `0x08..0x0B`) and the header CRC32 (`0x18..0x1B` over `0x00..0x17` with
//! bytes `0x01..0x03` zeroed), and verifies the result (valid container CRCs,
//! diff limited to the expected file offsets).
//!
//! Container (little-endian), payload mapped at VA `0x01010000`:
//!
//! ```text
//! 0x00  u8   signature 0x18
//! 0x01  3    random bytes (zeroed for the header CRC)
//! 0x04  u32  payload length (file size - 0x1C)
//! 0x08  u32  CRC32 of the payload
//! 0x0C  u32  0
//! 0x10  u32  0
//! 0x14  u16  version (0x01AC = 4.28)
//! 0x16  u16  model   (0x0210 = 528, D11_H / D11_Pro family image)
//! 0x18  u32  CRC32 of 0x00..0x17 with bytes 0x01..0x03 zeroed
//! 0x1C  payload (file offset = 0x1C + VA - 0x01010000)
//! ```
//!
//! This module only patches and verifies bytes; it never talks to a printer.

use std::collections::BTreeSet;

use crate::firmware::FIRMWARE_HEADER_LEN;
use crate::frame::crc32;

/// Virtual address the payload is mapped at (file offset = `0x1C + va - base`).
pub const FIRMWARE_BASE_VA: u32 = 0x0101_0000;
/// Expected container signature byte.
pub const FIRMWARE_SIGNATURE: u8 = 0x18;

/// One byte patch: `orig` at VA `va` is replaced by `new` (same length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwarePatch {
    /// Stable patch name (also the CLI `--patch` value).
    pub name: &'static str,
    /// Payload virtual address of the first patched byte.
    pub va: u32,
    /// Original bytes that must be present in the source image.
    pub orig: &'static [u8],
    /// Replacement bytes (same length as `orig`).
    pub new: &'static [u8],
    /// One-line disassembly description of the change.
    pub asm: &'static str,
    /// What the patch changes.
    pub description: &'static str,
}

impl FirmwarePatch {
    /// File offset of the patch in the `0x18` container.
    pub fn file_offset(&self) -> usize {
        FIRMWARE_HEADER_LEN + (self.va as usize - FIRMWARE_BASE_VA as usize)
    }
}

/// All known patches (D11 Pro 4.28), mirroring `fw_patch.py::PATCHES`.
pub const PATCHES: &[FirmwarePatch] = &[
    FirmwarePatch {
        name: "no_bit19_verify",
        va: 0x0101_F22C,
        orig: &[0x11, 0x43],
        new: &[0x00, 0x00],
        asm: "orrs r1, r2  ->  nop  (error word at [r0+0x14] stays unchanged)",
        description: "0x101F1D8 tag-verify failure: never set error-word bit 19 (WriteRfidFail 0x14)",
    },
    FirmwarePatch {
        name: "no_bit19_account",
        va: 0x0102_7558,
        orig: &[0x09, 0x48],
        new: &[0x09, 0xE0],
        asm: "ldr r0, =0x207EC  ->  b 0x102756E (pop)",
        description:
            "0x1027518 accounting: used > limit no longer sets bit 19 (skips error word + 0x300E event)",
    },
    FirmwarePatch {
        name: "no_bit19_sync",
        va: 0x0102_763C,
        orig: &[0x08, 0x48],
        new: &[0x09, 0xE0],
        asm: "ldr r0, =0x207EC  ->  b 0x1027652 (pop)",
        description:
            "0x102758C history sync: used > limit no longer sets bit 19 (skips error word + 0x300D event)",
    },
    FirmwarePatch {
        name: "no_tag_writeback",
        va: 0x0102_4F76,
        orig: &[0x01, 0xAD],
        new: &[0x19, 0xE0],
        asm: "add r5, sp, #4  ->  b 0x1024FAC (mov r0, r4 -> returns 0)",
        description:
            "0x1024EF4: skip TEA re-encrypt + write blocks 5-6 + readback (tag 'used' never written back)",
    },
    FirmwarePatch {
        name: "ignore_errorword",
        va: 0x0101_E03C,
        orig: &[0x10, 0xB5, 0x00, 0xF0, 0x09, 0xF8],
        new: &[0x00, 0x20, 0x70, 0x47, 0x00, 0xBF],
        asm: "push {r4,lr}; bl 0x101E054  ->  movs r0,#0; bx lr; nop",
        description:
            "0x101E03C get_error_code(): always 0 (blanket bypass of ALL error-word checks, also masks cover-open / paper-out; NOT in the default preset)",
    },
];

/// Named presets, mirroring `fw_patch.py::PRESETS`.
pub const PRESETS: &[(&str, &[&str])] = &[
    // surgical RFID unlock + no tag write-back (default)
    (
        "unlock",
        &[
            "no_bit19_verify",
            "no_bit19_account",
            "no_bit19_sync",
            "no_tag_writeback",
        ],
    ),
    // unlock plus the blanket error-word bypass
    (
        "unlock_all",
        &[
            "no_bit19_verify",
            "no_bit19_account",
            "no_bit19_sync",
            "no_tag_writeback",
            "ignore_errorword",
        ],
    ),
    ("limit_only", &["no_bit19_account", "no_bit19_sync"]),
    ("nowrite", &["no_tag_writeback"]),
    ("errorword", &["ignore_errorword"]),
];

/// Default preset name.
pub const DEFAULT_PRESET: &str = "unlock";

/// Look up a patch by name.
pub fn patch_by_name(name: &str) -> Option<&'static FirmwarePatch> {
    PATCHES.iter().find(|patch| patch.name == name)
}

/// Patch names of a preset.
pub fn preset_patches(preset: &str) -> Option<&'static [&'static str]> {
    PRESETS
        .iter()
        .find(|(name, _)| *name == preset)
        .map(|(_, patches)| *patches)
}

/// Resolve `--preset` plus extra `--patch` names (and `--only`).
pub fn select_patches(
    preset: Option<&str>,
    extra: &[String],
    only: bool,
) -> Result<Vec<&'static str>, PatchError> {
    let mut names: Vec<&'static str> = Vec::new();
    if !only {
        let preset = preset.unwrap_or(DEFAULT_PRESET);
        let list =
            preset_patches(preset).ok_or_else(|| PatchError::UnknownPreset(preset.to_string()))?;
        names.extend_from_slice(list);
    }
    for name in extra {
        let patch = patch_by_name(name).ok_or_else(|| PatchError::UnknownPatch(name.clone()))?;
        if !names.contains(&patch.name) {
            names.push(patch.name);
        }
    }
    if names.is_empty() {
        return Err(PatchError::NoPatchesSelected);
    }
    Ok(names)
}

/// Patch building errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchError {
    /// The source image is not a valid plain `0x18` container.
    InvalidSource {
        /// Human-readable problem list.
        problems: Vec<String>,
    },
    /// The patch name does not exist.
    UnknownPatch(String),
    /// The preset name does not exist.
    UnknownPreset(String),
    /// Neither the preset nor `--patch` selected anything.
    NoPatchesSelected,
    /// A patch definition has mismatched `orig`/`new` lengths.
    DefinitionMismatch(&'static str),
    /// The source bytes at the patch location are not the expected originals.
    SourceMismatch {
        /// Patch name.
        name: &'static str,
        /// Patch VA.
        va: u32,
        /// File offset.
        file_offset: usize,
        /// Bytes found in the source image.
        found: Vec<u8>,
        /// Bytes the patch expects.
        expected: Vec<u8>,
    },
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::InvalidSource { problems } => {
                write!(f, "source image is not a valid 0x18 container: {}", problems.join("; "))
            }
            PatchError::UnknownPatch(name) => write!(f, "unknown patch {name:?}"),
            PatchError::UnknownPreset(name) => write!(f, "unknown preset {name:?}"),
            PatchError::NoPatchesSelected => f.write_str("no patches selected"),
            PatchError::DefinitionMismatch(name) => {
                write!(f, "patch {name:?} has orig/new of different lengths")
            }
            PatchError::SourceMismatch {
                name,
                va,
                file_offset,
                found,
                expected,
            } => write!(
                f,
                "patch {name}: source bytes at VA {va:#010x} (file {file_offset:#06x}) are {} but expected {} — wrong firmware version?",
                hex_list(found),
                hex_list(expected)
            ),
        }
    }
}

impl std::error::Error for PatchError {}

fn hex_list(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Header fields of a `0x18` container (no validation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContainerInfo {
    signature: u8,
    length: u32,
    payload_crc: u32,
    r1: u32,
    r2: u32,
    version: u16,
    model: u16,
    header_crc: u32,
    size: usize,
    whole_crc: u32,
}

fn container_info(data: &[u8]) -> Option<ContainerInfo> {
    if data.len() < FIRMWARE_HEADER_LEN {
        return None;
    }
    let u32_at = |off: usize| u32::from_le_bytes(data[off..off + 4].try_into().unwrap());
    let u16_at = |off: usize| u16::from_le_bytes(data[off..off + 2].try_into().unwrap());
    Some(ContainerInfo {
        signature: data[0],
        length: u32_at(4),
        payload_crc: u32_at(8),
        r1: u32_at(0x0C),
        r2: u32_at(0x10),
        version: u16_at(0x14),
        model: u16_at(0x16),
        header_crc: u32_at(0x18),
        size: data.len(),
        whole_crc: crc32(data),
    })
}

/// Header CRC32: CRC32 of `0x00..0x17` with the random bytes `0x01..0x03` zeroed.
fn header_crc(data: &[u8]) -> u32 {
    let mut copy = data[..0x18].to_vec();
    copy[1..4].fill(0);
    crc32(&copy)
}

/// Validate a plain `0x18` container; returns the list of problems (empty = valid).
pub fn validate(data: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    if data.len() < FIRMWARE_HEADER_LEN {
        problems.push(format!(
            "image shorter than the 0x1C-byte header ({} bytes)",
            data.len()
        ));
        return problems;
    }
    let info = container_info(data).unwrap();
    if info.signature != FIRMWARE_SIGNATURE {
        problems.push(format!("signature {:#04x} != 0x18", info.signature));
    }
    let payload = &data[FIRMWARE_HEADER_LEN..];
    if info.length as usize != payload.len() {
        problems.push(format!(
            "declared payload length {} != {}",
            info.length,
            payload.len()
        ));
    }
    let payload_crc = crc32(payload);
    if payload_crc != info.payload_crc {
        problems.push(format!(
            "payload CRC32 {payload_crc:#010x} != header {:#010x}",
            info.payload_crc
        ));
    }
    let header = header_crc(data);
    if header != info.header_crc {
        problems.push(format!(
            "header CRC32 {header:#010x} != stored {:#010x}",
            info.header_crc
        ));
    }
    problems
}

/// One applied patch site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppliedPatch {
    /// Patch name.
    pub name: &'static str,
    /// File offset inside the container.
    pub file_offset: usize,
}

/// Result of [`build_patched`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchedImage {
    /// Patched container bytes (same size as the source).
    pub bytes: Vec<u8>,
    /// Patches applied, in order.
    pub applied: Vec<AppliedPatch>,
}

/// Apply patches to a valid `0x18` image and recompute both CRC32 fields.
///
/// `bump_version` rewrites the version u16 (+1) before recomputing the header
/// CRC; the payload CRC is unaffected.
pub fn build_patched(
    src: &[u8],
    patch_names: &[&str],
    bump_version: bool,
) -> Result<PatchedImage, PatchError> {
    let problems = validate(src);
    if !problems.is_empty() {
        return Err(PatchError::InvalidSource { problems });
    }
    let mut out = src.to_vec();
    let mut applied = Vec::new();
    let mut seen = BTreeSet::new();
    for name in patch_names {
        let patch =
            patch_by_name(name).ok_or_else(|| PatchError::UnknownPatch((*name).to_string()))?;
        if patch.orig.len() != patch.new.len() {
            return Err(PatchError::DefinitionMismatch(patch.name));
        }
        let offset = patch.file_offset();
        if !seen.insert(offset) {
            continue;
        }
        let current = out.get(offset..offset + patch.orig.len()).ok_or_else(|| {
            PatchError::SourceMismatch {
                name: patch.name,
                va: patch.va,
                file_offset: offset,
                found: Vec::new(),
                expected: patch.orig.to_vec(),
            }
        })?;
        if current != patch.orig {
            return Err(PatchError::SourceMismatch {
                name: patch.name,
                va: patch.va,
                file_offset: offset,
                found: current.to_vec(),
                expected: patch.orig.to_vec(),
            });
        }
        out[offset..offset + patch.new.len()].copy_from_slice(patch.new);
        applied.push(AppliedPatch {
            name: patch.name,
            file_offset: offset,
        });
    }
    if bump_version {
        let version = u16::from_le_bytes(out[0x14..0x16].try_into().unwrap());
        out[0x14..0x16].copy_from_slice(&version.wrapping_add(1).to_le_bytes());
    }
    // Recompute both CRCs: payload first, then the header (which covers 0x00..0x17).
    let payload_crc = crc32(&out[FIRMWARE_HEADER_LEN..]);
    out[0x08..0x0C].copy_from_slice(&payload_crc.to_le_bytes());
    let header_crc = header_crc(&out);
    out[0x18..0x1C].copy_from_slice(&header_crc.to_le_bytes());
    Ok(PatchedImage {
        bytes: out,
        applied,
    })
}

/// Verification report of [`verify_patched`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchReport {
    /// Whether every check passed.
    pub ok: bool,
    /// Report lines (prefixed `ok`, `FAIL`, `info`, `diff`).
    pub lines: Vec<String>,
}

impl std::fmt::Display for PatchReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for line in &self.lines {
            writeln!(f, "{line}")?;
        }
        Ok(())
    }
}

/// Verify a patched image against the original: container CRCs, unchanged
/// header fields, applied patch bytes, and the diff restricted to the patch
/// sites + CRC fields (+ the version field when bumped).
pub fn verify_patched(
    orig: &[u8],
    patched: &[u8],
    applied: &[AppliedPatch],
    bump_version: bool,
) -> PatchReport {
    let mut ok = true;
    let mut lines: Vec<String> = Vec::new();
    let problems = validate(patched);
    if problems.is_empty() {
        lines.push("ok    container CRCs valid (header + payload)".to_string());
    } else {
        ok = false;
        lines.push(format!(
            "FAIL  container validation: {}",
            problems.join("; ")
        ));
    }

    let (Some(a), Some(b)) = (container_info(orig), container_info(patched)) else {
        return PatchReport {
            ok: false,
            lines: vec!["FAIL  container is shorter than the header".to_string()],
        };
    };
    for (label, left, right) in [
        ("signature", a.signature as u32, b.signature as u32),
        ("length", a.length, b.length),
        ("model", a.model as u32, b.model as u32),
        ("r1", a.r1, b.r1),
        ("r2", a.r2, b.r2),
    ] {
        if left != right {
            ok = false;
            lines.push(format!(
                "FAIL  header field {label} changed: {left:#x} -> {right:#x}"
            ));
        }
    }
    if bump_version {
        let expected = a.version.wrapping_add(1);
        if b.version != expected {
            ok = false;
            lines.push(format!(
                "FAIL  version not bumped: {:#x} -> {:#x}",
                a.version, b.version
            ));
        } else {
            lines.push(format!(
                "ok    version bumped {:#06x} -> {:#06x}",
                a.version, b.version
            ));
        }
    } else if b.version != a.version {
        ok = false;
        lines.push(format!(
            "FAIL  version changed unexpectedly: {:#x} -> {:#x}",
            a.version, b.version
        ));
    }
    if a.size != b.size {
        ok = false;
        lines.push("FAIL  image size changed".to_string());
    }
    lines.push(format!(
        "info  payload_crc: {:#010x} -> {:#010x}",
        a.payload_crc, b.payload_crc
    ));
    lines.push(format!(
        "info  header_crc: {:#010x} -> {:#010x}",
        a.header_crc, b.header_crc
    ));
    lines.push(format!(
        "info  whole-file CRC32: {:#010x} -> {:#010x}",
        a.whole_crc, b.whole_crc
    ));

    // Every applied patch must be present at its offset.
    for site in applied {
        let Some(patch) = patch_by_name(site.name) else {
            ok = false;
            lines.push(format!(
                "FAIL  applied patch {:?} is not defined",
                site.name
            ));
            continue;
        };
        let offset = site.file_offset;
        let current = patched.get(offset..offset + patch.new.len());
        if current != Some(patch.new) {
            ok = false;
            lines.push(format!(
                "FAIL  patch {}: bytes at {offset:#06x} are {}",
                patch.name,
                current
                    .map(hex_list)
                    .unwrap_or_else(|| "<out of range>".to_string())
            ));
            continue;
        }
        lines.push(format!(
            "ok    {} @ VA {:#010x} file {:#06x}: {} -> {}",
            patch.name,
            patch.va,
            offset,
            hex_list(patch.orig),
            hex_list(patch.new)
        ));
        lines.push(format!("      {}", patch.asm));
    }

    // Diff must be limited to the patch bytes + the CRC fields (+ version if bumped).
    let mut allowed: BTreeSet<usize> = BTreeSet::new();
    for site in applied {
        if let Some(patch) = patch_by_name(site.name) {
            allowed.extend(site.file_offset..site.file_offset + patch.new.len());
        }
    }
    allowed.extend(0x08..0x0C);
    allowed.extend(0x18..0x1C);
    if bump_version {
        allowed.extend(0x14..0x16);
    }
    let diffs: Vec<usize> = (0..orig.len().min(patched.len()))
        .filter(|&i| orig[i] != patched[i])
        .collect();
    let unexpected: Vec<usize> = diffs
        .iter()
        .copied()
        .filter(|i| !allowed.contains(i))
        .collect();
    if unexpected.is_empty() {
        lines.push(format!(
            "ok    diff limited to {} byte(s): {} patch site(s) + CRC fields{}",
            diffs.len(),
            applied.len(),
            if bump_version { " + version" } else { "" }
        ));
    } else {
        ok = false;
        let list: Vec<String> = unexpected
            .iter()
            .take(20)
            .map(|i| format!("{i:#x}"))
            .collect();
        lines.push(format!(
            "FAIL  unexpected byte changes at {}",
            list.join(", ")
        ));
    }
    // Compact diff runs.
    let mut run: Vec<usize> = Vec::new();
    let flush = |run: &mut Vec<usize>, lines: &mut Vec<String>| {
        if run.is_empty() {
            return;
        }
        let start = run[0];
        let end = run[run.len() - 1] + 1;
        lines.push(format!(
            "diff  {start:#06x}..{:#06x}: {} -> {}",
            end - 1,
            hex_list(&orig[start..end]),
            hex_list(&patched[start..end])
        ));
        run.clear();
    };
    for &i in &diffs {
        if run.last().is_some_and(|&last| i == last + 1) {
            run.push(i);
        } else {
            flush(&mut run, &mut lines);
            run.push(i);
        }
    }
    flush(&mut run, &mut lines);

    PatchReport { ok, lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic 0x18 image with the expected patch originals at their offsets.
    fn synthetic_source(version: u16) -> Vec<u8> {
        let payload_len = 0x1_8000usize;
        let mut data = vec![0u8; FIRMWARE_HEADER_LEN + payload_len];
        data[0] = FIRMWARE_SIGNATURE;
        data[1..4].copy_from_slice(&[0x12, 0x34, 0x56]);
        data[4..8].copy_from_slice(&(payload_len as u32).to_le_bytes());
        data[0x14..0x16].copy_from_slice(&version.to_le_bytes());
        data[0x16..0x18].copy_from_slice(&0x0210u16.to_le_bytes());
        for patch in PATCHES {
            let off = patch.file_offset();
            data[off..off + patch.orig.len()].copy_from_slice(patch.orig);
        }
        let payload_crc = crc32(&data[FIRMWARE_HEADER_LEN..]);
        data[0x08..0x0C].copy_from_slice(&payload_crc.to_le_bytes());
        let header = header_crc(&data);
        data[0x18..0x1C].copy_from_slice(&header.to_le_bytes());
        data
    }

    #[test]
    fn patch_table_matches_the_documented_offsets() {
        let expected: &[(&str, u32, usize)] = &[
            ("no_bit19_verify", 0x0101_F22C, 0xF248),
            ("no_bit19_account", 0x0102_7558, 0x17574),
            ("no_bit19_sync", 0x0102_763C, 0x17658),
            ("no_tag_writeback", 0x0102_4F76, 0x14F92),
            ("ignore_errorword", 0x0101_E03C, 0xE058),
        ];
        for (name, va, offset) in expected {
            let patch = patch_by_name(name).unwrap_or_else(|| panic!("{name} missing"));
            assert_eq!(patch.va, *va, "{name} VA");
            assert_eq!(patch.file_offset(), *offset, "{name} offset");
            assert_eq!(patch.orig.len(), patch.new.len(), "{name} lengths");
        }
        assert_eq!(preset_patches("unlock").unwrap().len(), 4);
        assert_eq!(preset_patches("unlock_all").unwrap().len(), 5);
        assert!(preset_patches("nope").is_none());
    }

    #[test]
    fn build_and_verify_the_unlock_preset() {
        let src = synthetic_source(0x01AC);
        let names = select_patches(Some("unlock"), &[], false).unwrap();
        assert_eq!(names.len(), 4);
        let patched = build_patched(&src, &names, false).unwrap();
        assert_eq!(patched.applied.len(), 4);
        assert_eq!(patched.bytes.len(), src.len());
        assert!(validate(&patched.bytes).is_empty());

        let report = verify_patched(&src, &patched.bytes, &patched.applied, false);
        assert!(report.ok, "{}", report);
        assert_eq!(
            &patched.bytes[0xF248..0xF24A],
            &[0x00, 0x00],
            "verify patch applied"
        );
        assert_eq!(&patched.bytes[0x14F92..0x14F94], &[0x19, 0xE0]);
        assert_eq!(&patched.bytes[0x17574..0x17576], &[0x09, 0xE0]);
        assert_eq!(&patched.bytes[0x17658..0x1765A], &[0x09, 0xE0]);

        // The payload CRC is recomputed over the patched payload.
        assert_eq!(
            u32::from_le_bytes(patched.bytes[0x08..0x0C].try_into().unwrap()),
            crc32(&patched.bytes[FIRMWARE_HEADER_LEN..])
        );
        // Bumping the version only touches 0x14..0x15 + the header CRC.
        let bumped = build_patched(&src, &names, true).unwrap();
        assert_eq!(
            u16::from_le_bytes(bumped.bytes[0x14..0x16].try_into().unwrap()),
            0x01AD
        );
        let report = verify_patched(&src, &bumped.bytes, &bumped.applied, true);
        assert!(report.ok, "{}", report);
        assert!(!verify_patched(&src, &bumped.bytes, &bumped.applied, false).ok);
    }

    #[test]
    fn build_refuses_a_wrong_source_image() {
        let mut src = synthetic_source(0x01AC);
        src[0xF248] = 0x99;
        // Fix the CRCs so only the patch-site check fails.
        let payload_crc = crc32(&src[FIRMWARE_HEADER_LEN..]);
        src[0x08..0x0C].copy_from_slice(&payload_crc.to_le_bytes());
        let header = header_crc(&src);
        src[0x18..0x1C].copy_from_slice(&header.to_le_bytes());
        let names = select_patches(Some("unlock"), &[], false).unwrap();
        let err = build_patched(&src, &names, false).unwrap_err();
        assert!(matches!(
            err,
            PatchError::SourceMismatch {
                name: "no_bit19_verify",
                ..
            }
        ));
        assert!(err.to_string().contains("wrong firmware version"));

        // A corrupted container is rejected before patching.
        let mut bad = synthetic_source(0x01AC);
        bad[0x1000] ^= 0xFF;
        assert!(matches!(
            build_patched(&bad, &names, false),
            Err(PatchError::InvalidSource { .. })
        ));
    }

    #[test]
    fn verify_flags_an_unexpected_modification() {
        let src = synthetic_source(0x01AC);
        let names = select_patches(Some("unlock"), &[], false).unwrap();
        let mut patched = build_patched(&src, &names, false).unwrap();
        patched.bytes[0x200] ^= 0x01; // outside the allowed fields
        let report = verify_patched(&src, &patched.bytes, &patched.applied, false);
        assert!(!report.ok);
        assert!(report
            .lines
            .iter()
            .any(|l| l.starts_with("FAIL  container validation")));
        assert!(report
            .lines
            .iter()
            .any(|l| l.starts_with("FAIL  unexpected byte changes")));
    }

    #[test]
    fn select_patches_handles_extra_and_only() {
        let names =
            select_patches(Some("nowrite"), &["ignore_errorword".to_string()], false).unwrap();
        assert_eq!(names, vec!["no_tag_writeback", "ignore_errorword"]);
        let only = select_patches(None, &["no_bit19_verify".to_string()], true).unwrap();
        assert_eq!(only, vec!["no_bit19_verify"]);
        assert_eq!(
            select_patches(Some("nope"), &[], false),
            Err(PatchError::UnknownPreset("nope".to_string()))
        );
        assert_eq!(
            select_patches(Some("unlock"), &["nope".to_string()], false),
            Err(PatchError::UnknownPatch("nope".to_string()))
        );
        assert_eq!(
            select_patches(None, &[], true),
            Err(PatchError::NoPatchesSelected)
        );
    }
}
