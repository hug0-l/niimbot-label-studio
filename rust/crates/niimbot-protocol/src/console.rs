//! D11 Pro USB-CDC debug console (`#` / `test ` lines) — pure protocol helpers.
//!
//! The console is a separate USB CDC ACM port (Windows: USB VID:PID
//! `3513:0001`, `USB Serial Device (COM5)`), 115200 8N1, DTR/RTS on, CRLF
//! lines. It is not reachable through the SPP/BLE frame router, so it is the
//! only way to set the R5 RFID bypass flag `[0x207ec+0xb]`:
//!
//! ```text
//! #20001 V04.01,D11_Pro-IB27010469*
//! -> #20001:1*38#
//! ```
//!
//! `0x1024484` then sets `[0x207ec+0xb] = 1`, which makes `0x101e03c`
//! (`get_error_code`) return 0 so `PrintStart`/`SetPageSize`/`PrintQuantity`
//! skip the `0xDB 14` (`WriteRfidFail`) abort. The flag is cleared by
//! `PrintEnd` (`0x1014274`) and lost on power-off, so it has to be re-sent
//! before every job. The console works while the printer is ON (no charge
//! mode needed).
//!
//! Argument rules (`0x10260b4`, D11 Pro 4.28):
//!
//! * the argument starts with the literal `V04.`, two digits and `,`;
//! * the rest (device name) is copied up to `*` into a 20-byte buffer and is
//!   written to the persisted device-name field `[0x20818+4]` — keep the
//!   model prefix (`D11_Pro-`, ...); a bare serial renames the printer and
//!   misses the model-code lookup (`0x102a190` → `[0x2000c]`);
//! * the last 10 characters of the copied name must be `[A-Z0-9]`, which is
//!   why the line needs the `*` terminator (a CR/LF inside the copied window
//!   fails the check → `#20001:0`).
//!
//! Reply lines are `#<cmd>:<value>*<NN>#` (CRLF); `NN` is the XOR of every
//! character after the leading `#` (computed at `0x1024810`, uppercase hex).

/// Device-name prefixes from the console's 4-entry model table (`0x102a190`).
///
/// On a prefix match the firmware writes the paired model code to `[0x2000c]`.
pub const MODEL_PREFIXES: &[(u16, &str)] = &[
    (0x0210, "D11_H-"),
    (0x0211, "Fust_H-"),
    (0x0212, "D11S_H-"),
    (0x0213, "D11_Pro-"),
];

/// Name prefix for a printer model id, when the console knows the model.
pub fn model_prefix(model_id: u16) -> Option<&'static str> {
    MODEL_PREFIXES
        .iter()
        .find(|(id, _)| *id == model_id)
        .map(|(_, prefix)| *prefix)
}

/// The model prefix a device name starts with (`D11_Pro-`, ...), if any.
///
/// A `#20001` name without one is accepted by the flag logic but misses the
/// model-code lookup and overwrites the persisted device name with the bare
/// serial — `unlock` warns about it.
pub fn name_model_prefix(name: &str) -> Option<&'static str> {
    MODEL_PREFIXES
        .iter()
        .map(|(_, prefix)| *prefix)
        .find(|prefix| name.starts_with(prefix))
}

/// Maximum device-name length copied by the `#20001` argument parser.
pub const MAX_NAME_LEN: usize = 20;
/// Number of trailing characters that must be `[A-Z0-9]`.
pub const TAIL_CHECK_LEN: usize = 10;
/// Hardware version accepted by the `#20001` parser (`V04.xx` literal check).
pub const SUPPORTED_HW_MAJOR: u8 = 4;
/// Hardware version of the test D11 Pro (`PrinterInfo 0x0c` = `04 01`).
pub const DEFAULT_HW_VERSION: (u8, u8) = (4, 1);
/// Command prefix for the `[0x207ec+0xb]` bypass flag.
pub const UNLOCK_COMMAND: &str = "#20001";
/// Firmware version query (`#10003`).
pub const FIRMWARE_VERSION_COMMAND: &str = "#10003";
/// Identity query: hardware version + device name + serial (`#10001`).
pub const IDENTITY_COMMAND: &str = "#10001";

/// Errors from building a `#20001` command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockLineError {
    /// The device name is empty.
    EmptyName,
    /// The device name is longer than the 20-byte copy window.
    NameTooLong(usize),
    /// The device name contains whitespace, `*` or a control character.
    BadNameCharacter(char),
    /// The last 10 characters are not all `[A-Z0-9]`.
    BadTail(String),
    /// The hardware version is not `4.x` (the parser checks the literal `V04.`).
    UnsupportedHardware(u8, u8),
    /// The printer model id has no device-name prefix.
    UnknownModel(u16),
    /// The serial number is empty.
    EmptySerial,
}

impl std::fmt::Display for UnlockLineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UnlockLineError::EmptyName => f.write_str("the #20001 device name is empty"),
            UnlockLineError::NameTooLong(len) => write!(
                f,
                "the #20001 device name is {len} bytes; the firmware copies at most {MAX_NAME_LEN}"
            ),
            UnlockLineError::BadNameCharacter(ch) => write!(
                f,
                "the #20001 device name contains {ch:?}; only printable non-space ASCII without '*' is allowed"
            ),
            UnlockLineError::BadTail(tail) => write!(
                f,
                "the last {TAIL_CHECK_LEN} characters of the #20001 device name must be [A-Z0-9], got {tail:?} \
                 (use the full model name, e.g. D11_Pro-IB27010469)"
            ),
            UnlockLineError::UnsupportedHardware(major, minor) => write!(
                f,
                "hardware version {major:02}.{minor:02} is rejected by the #20001 parser (it requires V04.xx)"
            ),
            UnlockLineError::UnknownModel(model) => write!(
                f,
                "model {model} has no device-name prefix in the console table (0x0210 D11_H-, 0x0211 Fust_H-, 0x0212 D11S_H-, 0x0213 D11_Pro-)"
            ),
            UnlockLineError::EmptySerial => {
                f.write_str("cannot build the device name: the printer reported an empty serial number")
            }
        }
    }
}

impl std::error::Error for UnlockLineError {}

/// Validate a `#20001` device name and build the full command line.
///
/// `hw` is the hardware version from `PrinterInfo 0x0c` (`[4, 1]` on the D11
/// Pro); `name` is the full device name such as `D11_Pro-IB27010469`.
/// Returns the line **without** the CRLF terminator, including the `*` that
/// ends the argument (`#20001 V04.01,D11_Pro-IB27010469*`).
pub fn unlock_line(hw: (u8, u8), name: &str) -> Result<String, UnlockLineError> {
    if hw.0 != SUPPORTED_HW_MAJOR {
        return Err(UnlockLineError::UnsupportedHardware(hw.0, hw.1));
    }
    if name.is_empty() {
        return Err(UnlockLineError::EmptyName);
    }
    if name.len() > MAX_NAME_LEN {
        return Err(UnlockLineError::NameTooLong(name.len()));
    }
    for ch in name.chars() {
        if !ch.is_ascii() || ch.is_ascii_control() || ch == ' ' || ch == '*' {
            return Err(UnlockLineError::BadNameCharacter(ch));
        }
    }
    // Names shorter than 10 bytes skip the firmware's tail loop (the index
    // underflows and the loop body never runs), so only check long enough ones.
    if name.len() >= TAIL_CHECK_LEN {
        let tail = &name[name.len() - TAIL_CHECK_LEN..];
        if !tail
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(UnlockLineError::BadTail(tail.to_string()));
        }
    }
    Ok(format!("{UNLOCK_COMMAND} V{:02}.{:02},{name}*", hw.0, hw.1))
}

/// Build the device name `<model prefix><serial>` from `PrinterInfo` values.
pub fn console_name(model_id: u16, serial: &str) -> Result<String, UnlockLineError> {
    let prefix = model_prefix(model_id).ok_or(UnlockLineError::UnknownModel(model_id))?;
    let serial = serial.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if serial.is_empty() {
        return Err(UnlockLineError::EmptySerial);
    }
    Ok(format!("{prefix}{serial}"))
}

/// Build the `#20001` line from the printer's model id, serial and hardware
/// version (the three `PrinterInfo` fields `0x08`, `0x0b`, `0x0c`).
pub fn unlock_line_for_printer(
    model_id: u16,
    serial: &str,
    hw: (u8, u8),
) -> Result<String, UnlockLineError> {
    let name = console_name(model_id, serial)?;
    unlock_line(hw, &name)
}

/// XOR checksum of a reply body (every byte after the leading `#`), as built
/// by the firmware at `0x1024810` and printed as two uppercase hex digits.
pub fn reply_checksum(body: &str) -> Option<u8> {
    let mut bytes = body.bytes();
    if bytes.next()? != b'#' {
        return None;
    }
    Some(bytes.fold(0u8, |acc, byte| acc ^ byte))
}

/// Format a reply body with its `*NN#` suffix (no CRLF), e.g.
/// `#20001:1` → `#20001:1*38#`.
pub fn format_reply(body: &str) -> Option<String> {
    let checksum = reply_checksum(body)?;
    Some(format!("{body}*{checksum:02X}#"))
}

/// One parsed console reply line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleReply {
    /// Reply text without the `*NN#` suffix, e.g. `#20001:1`.
    pub body: String,
    /// Checksum byte from the `*NN#` suffix, when present.
    pub checksum: Option<u8>,
    /// Whether the checksum matched (always `true` when there is no suffix).
    pub checksum_ok: bool,
}

/// Parse a console reply line (`#<cmd>:<value>[*<NN>#]`, CRLF optional).
pub fn parse_reply(line: &str) -> Option<ConsoleReply> {
    let line = line.trim_end_matches(['\r', '\n']);
    if !line.starts_with('#') || !line.contains(':') {
        return None;
    }
    let (body, checksum, checksum_ok) = if let Some(stripped) = line.strip_suffix('#') {
        if let Some((body, suffix)) = stripped.rsplit_once('*') {
            let checksum = u8::from_str_radix(suffix, 16).ok()?;
            let ok = reply_checksum(body).map(|c| c == checksum).unwrap_or(false);
            (body.to_string(), Some(checksum), ok)
        } else {
            (stripped.to_string(), None, true)
        }
    } else {
        (line.to_string(), None, true)
    };
    if body.is_empty() || reply_checksum(&body).is_none() {
        return None;
    }
    Some(ConsoleReply {
        body,
        checksum,
        checksum_ok,
    })
}

/// Parse a `#20001` reply: `Some(true)` for `#20001:1` (flag set),
/// `Some(false)` for `#20001:0` (rejected); `None` for anything else or a bad
/// checksum.
pub fn parse_unlock_reply(line: &str) -> Option<bool> {
    let reply = parse_reply(line)?;
    if !reply.checksum_ok {
        return None;
    }
    match reply.body.as_str() {
        "#20001:1" => Some(true),
        "#20001:0" => Some(false),
        _ => None,
    }
}

/// Parse a `#10003` firmware-version reply (`#10003:4.28*18#` → `"4.28"`).
pub fn parse_firmware_reply(line: &str) -> Option<String> {
    let reply = parse_reply(line)?;
    if !reply.checksum_ok {
        return None;
    }
    let value = reply.body.strip_prefix("#10003:")?;
    (!value.is_empty()).then(|| value.to_string())
}

/// Identity reported by `#10001`: hardware version and device name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleIdentity {
    /// Hardware version (`d11pro`: `(4, 1)` → `V04.01`).
    pub hardware_version: (u8, u8),
    /// Device name, e.g. `D11_Pro-IB27010469`.
    pub name: String,
}

/// Parse a `#10001` reply: `#10001:V04.01,D11_Pro-IB27010469,1*39#`.
pub fn parse_identity_reply(line: &str) -> Option<ConsoleIdentity> {
    let reply = parse_reply(line)?;
    if !reply.checksum_ok {
        return None;
    }
    let rest = reply.body.strip_prefix("#10001:V")?;
    let (version, rest) = rest.split_once(',')?;
    let (name, _tail) = rest.rsplit_once(',')?;
    let (major, minor) = version.split_once('.')?;
    let hardware_version = (major.parse::<u8>().ok()?, minor.parse::<u8>().ok()?);
    if name.is_empty() {
        return None;
    }
    Some(ConsoleIdentity {
        hardware_version,
        name: name.to_string(),
    })
}

/// Byte-wise line accumulator for the console: frames CRLF/LF-delimited
/// replies from a stream of serial reads, independent of the OS port.
#[derive(Debug, Default)]
pub struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    /// New empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed received bytes.
    pub fn push(&mut self, data: &[u8]) {
        self.pending.extend_from_slice(data);
    }

    /// Pop the next complete line (without the terminator), if one is buffered.
    pub fn next_line(&mut self) -> Option<String> {
        let pos = self.pending.iter().position(|&b| b == b'\n')?;
        let line: Vec<u8> = self.pending.drain(..=pos).collect();
        let text = String::from_utf8_lossy(&line);
        Some(text.trim_end_matches(['\r', '\n']).to_string())
    }

    /// Bytes buffered without a line terminator yet.
    pub fn pending(&self) -> &[u8] {
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_reply_checksums_match_the_firmware() {
        // Captured live on COM5, 2026-12-26 (local/hw_20261225/com5_console.txt).
        assert_eq!(reply_checksum("#20001:1"), Some(0x38));
        assert_eq!(reply_checksum("#20001:0"), Some(0x39));
        assert_eq!(reply_checksum("#10003:4.28"), Some(0x18));
        assert_eq!(
            reply_checksum("#10001:V04.01,D11_Pro-IB27010469,1"),
            Some(0x39)
        );
        assert_eq!(reply_checksum("#10001:V04.01,IB27010469,1"), Some(0x42));
        assert_eq!(format_reply("#20001:1").as_deref(), Some("#20001:1*38#"));
        assert_eq!(reply_checksum("20001:1"), None);
    }

    #[test]
    fn parses_unlock_replies() {
        assert_eq!(parse_unlock_reply("#20001:1*38#\r\n"), Some(true));
        assert_eq!(parse_unlock_reply("#20001:0*39#"), Some(false));
        assert_eq!(parse_unlock_reply("#20001:1"), Some(true));
        // Wrong checksum is rejected.
        assert_eq!(parse_unlock_reply("#20001:1*00#"), None);
        // Other replies are not unlock replies.
        assert_eq!(parse_unlock_reply("#10003:4.28*18#"), None);
        assert_eq!(parse_unlock_reply("rfid read success"), None);
    }

    #[test]
    fn parses_version_and_identity_replies() {
        assert_eq!(
            parse_firmware_reply("#10003:4.28*18#").as_deref(),
            Some("4.28")
        );
        assert_eq!(
            parse_identity_reply("#10001:V04.01,D11_Pro-IB27010469,1*39#"),
            Some(ConsoleIdentity {
                hardware_version: (4, 1),
                name: "D11_Pro-IB27010469".to_string()
            })
        );
        assert_eq!(
            parse_identity_reply("#10001:V04.01,D11_Pro-IB27010469,1*00#"),
            None
        );
    }

    #[test]
    fn builds_the_live_unlock_line() {
        assert_eq!(
            unlock_line((4, 1), "D11_Pro-IB27010469").as_deref(),
            Ok("#20001 V04.01,D11_Pro-IB27010469*")
        );
        assert_eq!(
            unlock_line_for_printer(0x0213, "IB27010469", (4, 1)).as_deref(),
            Ok("#20001 V04.01,D11_Pro-IB27010469*")
        );
        assert_eq!(console_name(0x0210, "X1").as_deref(), Ok("D11_H-X1"));
        assert_eq!(name_model_prefix("D11_Pro-IB27010469"), Some("D11_Pro-"));
        assert_eq!(name_model_prefix("IB27010469"), None);
    }

    #[test]
    fn rejects_arguments_the_firmware_would_reject() {
        // A lowercase tail fails the [A-Z0-9] check.
        assert!(matches!(
            unlock_line((4, 1), "D11_Pro-ib27010469"),
            Err(UnlockLineError::BadTail(_))
        ));
        // Hardware versions other than 4.x are refused (literal V04. check).
        assert_eq!(
            unlock_line((5, 0), "D11_Pro-IB27010469"),
            Err(UnlockLineError::UnsupportedHardware(5, 0))
        );
        // Longer than the 20-byte copy window.
        assert!(matches!(
            unlock_line((4, 1), "D11_Pro-ABCDEFGHIJKLMNOPQ"),
            Err(UnlockLineError::NameTooLong(_))
        ));
        assert_eq!(unlock_line((4, 1), ""), Err(UnlockLineError::EmptyName));
        assert!(matches!(
            unlock_line((4, 1), "D11_Pro-IB27010469 *"),
            Err(UnlockLineError::BadNameCharacter(' '))
        ));
        assert_eq!(
            console_name(0x9999, "X"),
            Err(UnlockLineError::UnknownModel(0x9999))
        );
        assert_eq!(console_name(0x0213, ""), Err(UnlockLineError::EmptySerial));
    }

    #[test]
    fn line_buffer_frames_split_reads() {
        let mut buffer = LineBuffer::new();
        assert_eq!(buffer.next_line(), None);
        buffer.push(b"#20001:1*38");
        assert_eq!(buffer.next_line(), None);
        buffer.push(b"#\r\n#10003:4.28*18#\r\npartial");
        assert_eq!(buffer.next_line().as_deref(), Some("#20001:1*38#"));
        assert_eq!(buffer.next_line().as_deref(), Some("#10003:4.28*18#"));
        assert_eq!(buffer.next_line(), None);
        assert_eq!(buffer.pending(), b"partial");
    }
}
