//! Per-model print-task profiles.
//!
//! The NIIMBOT print flow differs between printer families: the PrintStart and
//! SetPageSize payload variants, whether PageStart / PrintClear / PrintQuantity
//! are used, how completion is detected and whether a page color (and therefore
//! 16-level grayscale) can be requested all depend on the model.
//!
//! Sources:
//! * the community wiki "Print tasks" page (D11_V1, B21_V1, B21_L2B, D110, H1S,
//!   B1, D110M_V4),
//! * the SDK inventory class names (`analysis/jcprintersdk_inventory.md`:
//!   per-family `*PrintTask` / `*VnPrintTask` classes and the
//!   `ProtocolV2PrinterTask`..`ProtocolV6PrinterTask` base classes),
//! * live verification on the D11 Pro (fw 4.28): 9-byte PrintStart, 13-byte
//!   SetPageSize, no PageStart, one-way PrintStatus before SetPageSize,
//!   PrintStatus polling and capability-gated 16-level grayscale.
//!
//! Only the D11 Pro path is hardware-verified. The other profiles are derived
//! from the wiki and SDK class names and still need hardware confirmation.

/// How a print task detects that a page / job finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressMode {
    /// Wait for `In_PrinterPageIndex` (0xE0) with payload == total pages.
    PageIndexE0,
    /// Poll `PrintEnd` (0xF3) until the `0xF4` payload is 1.
    PrintEndPoll,
    /// The `PageEnd` (0xE3 -> 0xE4) response signals completion.
    PageEndResponse,
    /// Poll `PrintStatus` (0xA3 -> 0xB3).
    PrintStatus,
}

/// Whether a print task can request 16-level grayscale output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraySupport {
    /// The PrintStart variant has no page-color byte (1/2-byte variants).
    Unsupported,
    /// PrintStart variant 7/9 carries a page color (3 = grayscale); gray is
    /// only offered when the printer's `GetPrinterCapabilities` advertises
    /// field `0x20` (SixteenGrayMaxBuffer > 0).
    CapabilityGated,
}

/// One printer family's print-task profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintTaskProfile {
    /// Print-task name (as in the community wiki).
    pub id: &'static str,
    /// PrintStart payload variant (1, 2, 7 or 9 bytes).
    pub print_start_variant: u8,
    /// SetPageSize payload variant (2, 4, 6, 9 or 13 bytes).
    pub page_size_variant: u8,
    /// Whether SetLabelType is sent before SetDensity (D110M_V4) instead of
    /// after it.
    pub label_type_before_density: bool,
    /// Whether PageStart (0x03) is sent per page.
    pub page_start: bool,
    /// Whether PrintClear (0x20) is sent per page.
    pub print_clear: bool,
    /// Whether PrintQuantity (0x15) is sent per page.
    pub print_quantity: bool,
    /// One-way PrintStatus (0xA3) before SetPageSize (D110M_V4 task).
    pub status_before_page_size: bool,
    /// One-way Heartbeat (0xDC) after PrintEnd (D110M_V4 task).
    pub heartbeat_after_print_end: bool,
    /// Completion detection.
    pub progress: ProgressMode,
    /// Grayscale eligibility.
    pub gray: GraySupport,
    /// Highest SDK protocol-generation hint from the family's `*VnPrintTask`
    /// class names (`None` = no Vn class found in the inventory).
    pub protocol_generation_hint: Option<u8>,
    /// SDK print-task class names associated with the family.
    pub sdk_tasks: &'static [&'static str],
    /// Evidence and caveats.
    pub note: &'static str,
}

/// Old D11 models: 1-byte PrintStart, 2-byte SetPageSize, PrintClear /
/// PrintQuantity per page, completion via `In_PrinterPageIndex`.
pub const D11_V1: PrintTaskProfile = PrintTaskProfile {
    id: "D11_V1",
    label_type_before_density: false,
    print_start_variant: 1,
    page_size_variant: 2,
    page_start: true,
    print_clear: true,
    print_quantity: true,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PageIndexE0,
    gray: GraySupport::Unsupported,
    protocol_generation_hint: Some(3),
    sdk_tasks: &["D11PrintTask", "D11NewPrintTask", "D11V3PrintTask"],
    note: "Wiki D11_V1 task (old D11). Hardware confirmation pending.",
};

/// 203 dpi D110 / D11: 1-byte PrintStart, 4-byte SetPageSize, PrintClear /
/// PrintQuantity per page, completion via PrintStatus.
pub const D110: PrintTaskProfile = PrintTaskProfile {
    id: "D110",
    label_type_before_density: false,
    print_start_variant: 1,
    page_size_variant: 4,
    page_start: true,
    print_clear: true,
    print_quantity: true,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PrintStatus,
    gray: GraySupport::Unsupported,
    protocol_generation_hint: Some(3),
    sdk_tasks: &["D110PrintTask", "D110V3PrintTask"],
    note: "Wiki D110 task (203 dpi D110, D11). Hardware confirmation pending.",
};

/// B21 V1: 1-byte PrintStart, 4-byte SetPageSize, completion by polling
/// PrintEnd.
pub const B21_V1: PrintTaskProfile = PrintTaskProfile {
    id: "B21_V1",
    label_type_before_density: false,
    print_start_variant: 1,
    page_size_variant: 4,
    page_start: true,
    print_clear: false,
    print_quantity: false,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PrintEndPoll,
    gray: GraySupport::Unsupported,
    protocol_generation_hint: None,
    sdk_tasks: &["B21PrintTask", "B21C2BPrintTask", "B21C2BZXPrintTask"],
    note: "Wiki B21_V1 task. Hardware confirmation pending.",
};

/// B21 L2B: like B21_V1 but completion comes from the PageEnd response.
pub const B21_L2B: PrintTaskProfile = PrintTaskProfile {
    id: "B21_L2B",
    label_type_before_density: false,
    print_start_variant: 1,
    page_size_variant: 4,
    page_start: true,
    print_clear: false,
    print_quantity: false,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PageEndResponse,
    gray: GraySupport::Unsupported,
    protocol_generation_hint: None,
    sdk_tasks: &["B21L2BPrintTask"],
    note: "Wiki B21_L2B task. Hardware confirmation pending.",
};

/// H1S: 2-byte PrintStart (total pages), 9-byte SetPageSize.
pub const H1S: PrintTaskProfile = PrintTaskProfile {
    id: "H1S",
    label_type_before_density: false,
    print_start_variant: 2,
    page_size_variant: 9,
    page_start: true,
    print_clear: false,
    print_quantity: false,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PrintStatus,
    gray: GraySupport::Unsupported,
    protocol_generation_hint: Some(3),
    sdk_tasks: &["H1V3PrintTask"],
    note: "Wiki H1S task. Hardware confirmation pending.",
};

/// B1 task (2024 printers): 7-byte PrintStart with a page color, 6-byte
/// SetPageSize, completion via PrintStatus.
pub const B1: PrintTaskProfile = PrintTaskProfile {
    id: "B1",
    label_type_before_density: false,
    print_start_variant: 7,
    page_size_variant: 6,
    page_start: true,
    print_clear: false,
    print_quantity: false,
    status_before_page_size: false,
    heartbeat_after_print_end: false,
    progress: ProgressMode::PrintStatus,
    gray: GraySupport::CapabilityGated,
    protocol_generation_hint: Some(4),
    sdk_tasks: &["B1PrintTask", "B1V3PrintTask", "B1V4PrintTask"],
    note: "Wiki B1 task (most 2024 printers). Gray requires capability 0x20. Hardware confirmation pending.",
};

/// D110M_V4 task (2025 printers): 9-byte PrintStart with page color and
/// speed, 13-byte SetPageSize, no PageStart, one-way PrintStatus before
/// SetPageSize, PrintStatus polling, heartbeat after PrintEnd.
///
/// Verified on the D11 Pro (fw 4.28). The wiki notes that B21_PRO drops the
/// first packet after PrintStart and after PrintEnd.
pub const D110M_V4: PrintTaskProfile = PrintTaskProfile {
    id: "D110M_V4",
    label_type_before_density: true,
    print_start_variant: 9,
    page_size_variant: 13,
    page_start: false,
    print_clear: false,
    print_quantity: false,
    status_before_page_size: true,
    heartbeat_after_print_end: true,
    progress: ProgressMode::PrintStatus,
    gray: GraySupport::CapabilityGated,
    protocol_generation_hint: Some(6),
    sdk_tasks: &["CommonPrintTask", "CommonV6PrintTask"],
    note: "Wiki D110M_V4 task; verified live on the D11 Pro (fw 4.28).",
};

/// Fallback profile: the current D110M_V4 task (used by the D11 Pro).
pub const DEFAULT_PROFILE: &PrintTaskProfile = &D110M_V4;

/// Profile for a known hardware model code (PrinterInfo `0x08`).
///
/// Codes come from the local hardware catalog (`hardware-list.json`). Only
/// families with a documented task mapping are listed.
pub fn profile_for_hardware_code(code: u16) -> Option<&'static PrintTaskProfile> {
    match code {
        // D11 Pro (531), D11_H (528), D110_M (2320): 2025 task, D11 Pro verified.
        531 | 528 | 2320 => Some(&D110M_V4),
        // B21_Pro (785): wiki D110M_V4 note covers it.
        785 => Some(&D110M_V4),
        // D11 (512) and D110 (2304, 2305): 203 dpi D110 task.
        512 | 2304 | 2305 => Some(&D110),
        // B21 (768) / B21-L2B (769).
        768 => Some(&B21_V1),
        769 => Some(&B21_L2B),
        // H1S (4352).
        4352 => Some(&H1S),
        // B1 (4096).
        4096 => Some(&B1),
        _ => None,
    }
}

/// Name-based fallback when the hardware code is not in the table.
///
/// Names are compared case-insensitively with spaces and hyphens folded to
/// underscores (e.g. `D11 Pro` -> `D11_PRO`).
pub fn profile_for_model_name(name: &str) -> Option<&'static PrintTaskProfile> {
    let key = name.trim().to_ascii_uppercase().replace([' ', '-'], "_");
    if key.is_empty() {
        return None;
    }
    if key.starts_with("D11_PRO") || key.starts_with("D11_H") || key.starts_with("D110_M") {
        return Some(&D110M_V4);
    }
    if key.starts_with("D110") || key == "D11" {
        return Some(&D110);
    }
    if key.starts_with("B21") {
        if key.contains("L2B") {
            return Some(&B21_L2B);
        }
        if key.contains("PRO") {
            return Some(&D110M_V4);
        }
        return Some(&B21_V1);
    }
    if key.starts_with("H1S") {
        return Some(&H1S);
    }
    if key == "B1" || key.starts_with("B1_") {
        return Some(&B1);
    }
    None
}

/// Resolve a profile: hardware code first, then model name, then
/// [`DEFAULT_PROFILE`].
pub fn profile_for_model(
    hardware_code: Option<u16>,
    model_name: Option<&str>,
) -> &'static PrintTaskProfile {
    if let Some(profile) = hardware_code.and_then(profile_for_hardware_code) {
        return profile;
    }
    if let Some(profile) = model_name.and_then(profile_for_model_name) {
        return profile;
    }
    DEFAULT_PROFILE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_match_the_documented_variants() {
        // PrintStart variants: 1/2/7/9; SetPageSize: 2/4/6/9/13.
        for profile in [&D11_V1, &D110, &B21_V1, &B21_L2B, &H1S, &B1, &D110M_V4] {
            assert!(
                matches!(profile.print_start_variant, 1 | 2 | 7 | 9),
                "{}: start variant {}",
                profile.id,
                profile.print_start_variant
            );
            assert!(
                matches!(profile.page_size_variant, 2 | 4 | 6 | 9 | 13),
                "{}: page size variant {}",
                profile.id,
                profile.page_size_variant
            );
            // Only a PrintStart variant with a page color can request gray.
            let has_color_byte = matches!(profile.print_start_variant, 7 | 9);
            assert_eq!(
                profile.gray == GraySupport::CapabilityGated,
                has_color_byte,
                "{}: gray vs PrintStart variant",
                profile.id
            );
        }
        // Only the D110M_V4 task drops PageStart, uses the one-way status and
        // sends SetLabelType before SetDensity.
        assert!(!D110M_V4.page_start);
        assert!(D110M_V4.status_before_page_size);
        assert!(D110M_V4.label_type_before_density);
        for profile in [&D11_V1, &D110, &B21_V1, &B21_L2B, &H1S, &B1] {
            assert!(profile.page_start, "{}", profile.id);
            assert!(!profile.status_before_page_size, "{}", profile.id);
            assert!(!profile.label_type_before_density, "{}", profile.id);
        }
    }

    #[test]
    fn hardware_codes_select_known_profiles() {
        assert_eq!(profile_for_hardware_code(531).unwrap().id, "D110M_V4"); // D11 Pro
        assert_eq!(profile_for_hardware_code(528).unwrap().id, "D110M_V4"); // D11_H
        assert_eq!(profile_for_hardware_code(2320).unwrap().id, "D110M_V4"); // D110_M
        assert_eq!(profile_for_hardware_code(785).unwrap().id, "D110M_V4"); // B21_Pro
        assert_eq!(profile_for_hardware_code(512).unwrap().id, "D110"); // D11
        assert_eq!(profile_for_hardware_code(2304).unwrap().id, "D110"); // D110
        assert_eq!(profile_for_hardware_code(2305).unwrap().id, "D110"); // Hi-D110
        assert_eq!(profile_for_hardware_code(768).unwrap().id, "B21_V1");
        assert_eq!(profile_for_hardware_code(769).unwrap().id, "B21_L2B");
        assert_eq!(profile_for_hardware_code(4352).unwrap().id, "H1S");
        assert_eq!(profile_for_hardware_code(4096).unwrap().id, "B1");
        assert!(profile_for_hardware_code(0xFFFF).is_none());
    }

    #[test]
    fn names_are_a_fallback_and_unknown_models_use_the_default() {
        assert_eq!(profile_for_model_name("D11 Pro").unwrap().id, "D110M_V4");
        assert_eq!(profile_for_model_name("D11_H").unwrap().id, "D110M_V4");
        assert_eq!(profile_for_model_name("D110").unwrap().id, "D110");
        assert_eq!(profile_for_model_name("D11").unwrap().id, "D110");
        assert_eq!(profile_for_model_name("B21-L2B").unwrap().id, "B21_L2B");
        assert_eq!(profile_for_model_name("B21 Pro").unwrap().id, "D110M_V4");
        assert_eq!(profile_for_model_name("B21").unwrap().id, "B21_V1");
        assert_eq!(profile_for_model_name("H1S").unwrap().id, "H1S");
        assert_eq!(profile_for_model_name("B1").unwrap().id, "B1");
        assert_eq!(profile_for_model_name("B1 Pro").unwrap().id, "B1");
        assert!(profile_for_model_name("B16").is_none());
        assert!(profile_for_model_name("D11S").is_none());

        assert_eq!(
            profile_for_model(Some(531), Some("whatever")).id,
            "D110M_V4"
        );
        assert_eq!(profile_for_model(None, Some("D110")).id, "D110");
        assert_eq!(profile_for_model(None, None).id, DEFAULT_PROFILE.id);
    }
}
