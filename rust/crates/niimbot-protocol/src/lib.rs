//! NIIMBOT printer protocol primitives.
//!
//! This crate is a Rust port of the reference Python implementation used for
//! interoperability research:
//!
//! * `analysis/niimbot_frame.py` - frame codec and self-test vectors,
//! * `lab/niimbot_lab.py` - payload builders and command opcodes,
//! * `lab/mock_printer.py` - virtual printer (ported in the `niimbot-mock` crate).
//!
//! Framing (main variant):
//!
//! ```text
//! +------+------+------+------+-----------+------+------+------+
//! | 0x55 | 0x55 | cmd  | len  | data[len] | bcc  | 0xAA | 0xAA |
//! +------+------+------+------+-----------+------+------+------+
//!
//! bcc = cmd ^ len ^ data[0] ^ ... ^ data[len-1]
//! ```
//!
//! Variants: a 16-bit big-endian length field, a CRC32 firmware frame, and a
//! `0x03` prefix on the Connect request.

#![forbid(unsafe_code)]

pub mod console;
pub mod frame;
pub mod opcodes;
pub mod firmware;
pub mod firmware_patch;
pub mod payload;
pub mod print_task;
pub mod reassembler;
pub mod rfid_tag;

pub use print_task::{
    profile_for_hardware_code, profile_for_model, profile_for_model_name, GraySupport,
    PrintTaskProfile, ProgressMode, DEFAULT_PROFILE,
};

pub use frame::{
    bcc, build_firmware, crc32, find_head, parse_firmware, parse_one, FirmwareFrame, Frame,
    ParseError,
};
pub use payload::{
    count_segment, empty_row_frame, empty_row_payload, page_size_frame, page_size_payload,
    page_size_payload_13, pack_row_msb, print_start_frame, print_start_payload,
    printhead_width_from_capabilities, row_frame, row_payload, tlv_field, CountMode,
    HistoryRecord, PageSizeExtras, PayloadError, gray_supported_from_capabilities,
    parse_history_records,
};
pub use reassembler::{parse_step, ParseStep, Reassembler};
