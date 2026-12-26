//! Command opcodes.
//!
//! Values follow the public NIIMBOT protocol documentation, cross-referenced
//! with the names recovered from the v6.7.2 app and used by the Python lab
//! (`lab/niimbot_lab.py`, `lab/mock_printer.py`).

// ---------------------------------------------------------------------------
// Print flow
// ---------------------------------------------------------------------------

/// Start a print job (request).
pub const PRINT_START: u8 = 0x01;
/// PrintStart response.
pub const PRINT_START_RESP: u8 = 0x02;
/// Clear the page buffer (request).
pub const PRINT_CLEAR: u8 = 0x20;
/// PrintClear response.
pub const PRINT_CLEAR_RESP: u8 = 0x30;
/// Unsolicited page-index notification (printer -> client, payload = u16 pages).
pub const PAGE_INDEX: u8 = 0xE0;
/// Start a page (request).
pub const PAGE_START: u8 = 0x03;
/// PageStart response.
pub const PAGE_START_RESP: u8 = 0x04;
/// Set page geometry (request).
pub const SET_PAGE_SIZE: u8 = 0x13;
/// SetPageSize response.
pub const SET_PAGE_SIZE_RESP: u8 = 0x14;
/// Set number of copies (request).
pub const PRINT_QUANTITY: u8 = 0x15;
/// PrintQuantity response.
pub const PRINT_QUANTITY_RESP: u8 = 0x16;

/// Indexed bitmap row (one-way, <= 6 black pixels).
pub const PRINT_ROW_INDEXED: u8 = 0x83;
/// Repeated empty rows (one-way): `row:u16 | repeat:u8`.
pub const PRINT_ROW_EMPTY: u8 = 0x84;
/// Full bitmap row (one-way): `row:u16 | counts[3] | repeat:u8 | pixels`.
pub const PRINT_ROW: u8 = 0x85;
/// Check line (request).
pub const CHECK_LINE: u8 = 0x86;
/// Check line response.
pub const CHECK_LINE_RESP: u8 = 0xD3;
/// Compressed command (one-way).
pub const COMPRESS_COMMAND: u8 = 0x87;
/// Two-color bitmap row (one-way).
pub const PRINT_ROW_2COLOR: u8 = 0x8A;
/// Grayscale bitmap row (one-way, 16-bit length).
pub const PRINT_ROW_GRAY: u8 = 0x8D;
/// Label calibration (request).
pub const CALIBRATION: u8 = 0x8E;
/// Calibration response.
pub const CALIBRATION_RESP: u8 = 0x8F;
/// Compressed image (one-way).
pub const COMPRESS_IMAGE: u8 = 0xA7;
/// End of page (request).
pub const PAGE_END: u8 = 0xE3;
/// PageEnd response.
pub const PAGE_END_RESP: u8 = 0xE4;
/// End of print job / poll (request).
pub const PRINT_END: u8 = 0xF3;
/// PrintEnd response (`01` = finished, `00` = still printing).
pub const PRINT_END_RESP: u8 = 0xF4;
/// Cancel print (request).
pub const PRINT_CANCEL: u8 = 0xDA;
/// Cancel response.
pub const PRINT_CANCEL_RESP: u8 = 0xD0;

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// Set density (request).
pub const SET_DENSITY: u8 = 0x21;
/// SetDensity response.
pub const SET_DENSITY_RESP: u8 = 0x31;
/// Set speed (request).
pub const SET_SPEED: u8 = 0x22;
/// SetSpeed response.
pub const SET_SPEED_RESP: u8 = 0x32;
/// Set label type (request).
pub const SET_LABEL_TYPE: u8 = 0x23;
/// SetLabelType response.
pub const SET_LABEL_TYPE_RESP: u8 = 0x33;
/// Set auto-shutdown time (request value 1..4; D11 Pro 4.28 replies `0x37`
/// with `01` accepted / `00` rejected).
pub const SET_AUTO_SHUTDOWN_TIME: u8 = 0x27;
/// SetAutoShutdownTime response.
pub const SET_AUTO_SHUTDOWN_TIME_RESP: u8 = 0x37;
/// PrinterReset (reply `0x38 [01]`; on 4.28 it resets settings and persists
/// them but does not reboot).
pub const PRINTER_RESET: u8 = 0x28;
/// PrinterReset response.
pub const PRINTER_RESET_RESP: u8 = 0x38;
/// Pause / resume the running job (request data `01` pause, `02` resume;
/// D11 Pro 4.28 replies `0xB6 [01]`).
pub const PAUSE: u8 = 0xA6;
/// Pause / resume response.
pub const PAUSE_RESP: u8 = 0xB6;
/// Unsolicited `In_PrintError` frame (`0xDB [code]`).
pub const PRINT_ERROR: u8 = 0xDB;

// ---------------------------------------------------------------------------
// Information and status
// ---------------------------------------------------------------------------

/// RFID / paper tag info (request).
pub const RFID_INFO: u8 = 0x1A;
/// RFID info response.
pub const RFID_INFO_RESP: u8 = 0x1B;
/// RFID / ribbon tag info (request).
pub const RFID_INFO2: u8 = 0x1C;
/// RFID info response for the ribbon tag.
pub const RFID_INFO2_RESP: u8 = 0x1D;
/// Printer info query (request); the response is `0x40 + key`.
pub const PRINTER_INFO: u8 = 0x40;
/// Lowest PrinterInfo response opcode.
pub const PRINTER_INFO_RESP_MIN: u8 = 0x41;
/// Highest PrinterInfo response opcode.
pub const PRINTER_INFO_RESP_MAX: u8 = 0x4F;
/// Print progress / page status (request).
pub const PRINT_STATUS: u8 = 0xA3;
/// PrintStatus response (`page:u16 | print% | feed% | error`).
pub const PRINT_STATUS_RESP: u8 = 0xB3;
/// Printer status data (request).
pub const STATUS_DATA: u8 = 0xA5;
/// Printer status response.
pub const STATUS_DATA_RESP: u8 = 0xB5;
/// GetKeyFunction (request; data `01`). The D11 Pro answers `0x0A` with
/// two bytes (`01 00`); there is no setter in the 4.28 dispatch table.
pub const GET_KEY_FUNCTION: u8 = 0x09;
/// GetKeyFunction response.
pub const GET_KEY_FUNCTION_RESP: u8 = 0x0A;
/// GetPrinterCapabilities (request); the response is a TLV payload.
pub const GET_PRINTER_CAPABILITIES: u8 = 0xAF;
/// GetPrinterCapabilities response (TLV: `tag:u8 len:u8 value[len]...`).
pub const PRINTER_CAPABILITIES_RESP: u8 = 0xBF;
/// Heartbeat (request).
pub const HEARTBEAT: u8 = 0xDC;
/// Heartbeat response opcodes (generation-dependent).
pub const HEARTBEAT_RESP: [u8; 4] = [0xDD, 0xDE, 0xDF, 0xD9];
/// Connect (request; sent with a `0x03` prefix).
pub const CONNECT: u8 = 0xC1;
/// Connect response (`01` Connected, `02` ConnectedV3, `03` ...).
pub const CONNECT_RESP: u8 = 0xC2;
/// Printing history query (request; data byte = page 1..4).
pub const PRINTING_HISTORY: u8 = 0x52;
/// Printing history records response (12-byte records).
pub const PRINTING_HISTORY_DATA: u8 = 0x62;
/// Printing history end response (`data[0]` = record count, capped at 20).
pub const PRINTING_HISTORY_END: u8 = 0x63;

/// RfidSuccessTimes (request `01`; reply `0x64`, two u16 BE counters).
pub const RFID_SUCCESS_TIMES: u8 = 0x54;
/// RfidSuccessTimes response.
pub const RFID_SUCCESS_TIMES_RESP: u8 = 0x64;

/// SoundSettings (D11 Pro 4.28: request `[mode, target, value]`; mode 1 = set,
/// 2 = get, target 1 = BT sound, 2 = power sound, value 0/1; reply `0x68`).
pub const SOUND_SETTINGS: u8 = 0x58;
/// SoundSettings response.
pub const SOUND_SETTINGS_RESP: u8 = 0x68;

/// Printer free query (request).
pub const PRINTER_FREE: u8 = 0xC3;
/// Printer free response.
pub const PRINTER_FREE_RESP: u8 = 0xC4;

// ---------------------------------------------------------------------------
// Firmware (CRC32 frames)
// ---------------------------------------------------------------------------

/// Firmware update start (request).
pub const FIRMWARE_START: u8 = 0xF5;
/// Firmware start response.
pub const FIRMWARE_START_RESP: u8 = 0xF6;
/// Printer asks for the whole-image CRC32 (CRC32 frame).
pub const FIRMWARE_CRC_REQUEST: u8 = 0x90;
/// Firmware CRC reply (CRC32 frame).
pub const FIRMWARE_CRC: u8 = 0x91;
/// Firmware commit (CRC32 frame).
pub const FIRMWARE_COMMIT: u8 = 0x92;
/// Printer asks for a firmware chunk (CRC32 frame, index = chunk number).
pub const FIRMWARE_CHUNK_REQUEST: u8 = 0x9A;
/// Firmware data chunk (CRC32 frame, index = chunk number).
pub const FIRMWARE_CHUNK: u8 = 0x9B;
/// Firmware end / no more chunks (CRC32 frame, payload `[1]`).
pub const FIRMWARE_END: u8 = 0x9C;
/// CRC verification result (CRC32 frame, payload `[1]` = ok).
pub const FIRMWARE_CHECK_RESULT: u8 = 0x9D;
/// Final flashing result (CRC32 frame, payload `[1]` = ok).
pub const FIRMWARE_RESULT: u8 = 0x9E;

/// Whether a command uses the CRC32 firmware frame layout
/// (`55 55 cmd index:u16 len data crc32:u32 aa aa`).
pub fn is_crc32_command(cmd: u8) -> bool {
    matches!(
        cmd,
        FIRMWARE_CRC_REQUEST
            | FIRMWARE_CRC
            | FIRMWARE_COMMIT
            | FIRMWARE_CHUNK_REQUEST
            | FIRMWARE_CHUNK
            | FIRMWARE_END
            | FIRMWARE_CHECK_RESULT
            | FIRMWARE_RESULT
    )
}

/// Response opcode for unambiguous request/response pairs.
///
/// Commands that have several possible responses (heartbeat, printer info)
/// return `None`.
pub fn response_for(cmd: u8) -> Option<u8> {
    match cmd {
        PRINT_START => Some(PRINT_START_RESP),
        PAGE_START => Some(PAGE_START_RESP),
        PRINT_CLEAR => Some(PRINT_CLEAR_RESP),
        SET_PAGE_SIZE => Some(SET_PAGE_SIZE_RESP),
        PRINT_QUANTITY => Some(PRINT_QUANTITY_RESP),
        RFID_INFO => Some(RFID_INFO_RESP),
        RFID_INFO2 => Some(RFID_INFO2_RESP),
        SET_DENSITY => Some(SET_DENSITY_RESP),
        SET_SPEED => Some(SET_SPEED_RESP),
        SET_LABEL_TYPE => Some(SET_LABEL_TYPE_RESP),
        SET_AUTO_SHUTDOWN_TIME => Some(SET_AUTO_SHUTDOWN_TIME_RESP),
        PRINTER_RESET => Some(PRINTER_RESET_RESP),
        PAUSE => Some(PAUSE_RESP),
        CONNECT => Some(CONNECT_RESP),
        PAGE_END => Some(PAGE_END_RESP),
        PRINT_END => Some(PRINT_END_RESP),
        PRINT_STATUS => Some(PRINT_STATUS_RESP),
        STATUS_DATA => Some(STATUS_DATA_RESP),
        GET_KEY_FUNCTION => Some(GET_KEY_FUNCTION_RESP),
        GET_PRINTER_CAPABILITIES => Some(PRINTER_CAPABILITIES_RESP),
        PRINTER_FREE => Some(PRINTER_FREE_RESP),
        PRINT_CANCEL => Some(PRINT_CANCEL_RESP),
        RFID_SUCCESS_TIMES => Some(RFID_SUCCESS_TIMES_RESP),
        SOUND_SETTINGS => Some(SOUND_SETTINGS_RESP),
        FIRMWARE_START => Some(FIRMWARE_START_RESP),
        _ => None,
    }
}
