//! IPP binary protocol: value tags, attribute groups, message parsing and
//! response encoding (RFC 8010).
//!
//! An IPP message is a fixed 8-byte header followed by attribute groups and
//! the end-of-attributes tag (`0x03`). For a Print-Job / Send-Document request
//! the document data follows that tag. Every attribute value is a length
//! prefixed byte string; the value tag says how to interpret it.

use std::fmt;

/// Delimiter tags that start an attribute group.
pub mod group {
    pub const OPERATION_ATTRIBUTES: u8 = 0x01;
    pub const JOB_ATTRIBUTES: u8 = 0x02;
    pub const END_OF_ATTRIBUTES: u8 = 0x03;
    pub const PRINTER_ATTRIBUTES: u8 = 0x04;
    pub const UNSUPPORTED_ATTRIBUTES: u8 = 0x05;
}

/// Attribute value tags used by this server.
pub mod tag {
    pub const INTEGER: u8 = 0x21;
    pub const BOOLEAN: u8 = 0x22;
    pub const ENUM: u8 = 0x23;
    pub const OCTET_STRING: u8 = 0x30;
    pub const DATE_TIME: u8 = 0x31;
    pub const RESOLUTION: u8 = 0x32;
    pub const RANGE_OF_INTEGER: u8 = 0x33;
    pub const TEXT_WITH_LANGUAGE: u8 = 0x35;
    pub const NAME_WITH_LANGUAGE: u8 = 0x36;
    pub const TEXT_WITHOUT_LANGUAGE: u8 = 0x41;
    pub const NAME_WITHOUT_LANGUAGE: u8 = 0x42;
    pub const KEYWORD: u8 = 0x44;
    pub const URI: u8 = 0x45;
    pub const URI_SCHEME: u8 = 0x46;
    pub const CHARSET: u8 = 0x47;
    pub const NATURAL_LANGUAGE: u8 = 0x48;
    pub const MIME_MEDIA_TYPE: u8 = 0x49;
}

/// IPP operation ids handled by this server.
pub mod operation {
    pub const PRINT_JOB: u16 = 0x0002;
    pub const VALIDATE_JOB: u16 = 0x0004;
    pub const CREATE_JOB: u16 = 0x0005;
    pub const SEND_DOCUMENT: u16 = 0x0006;
    pub const CANCEL_JOB: u16 = 0x0008;
    pub const GET_JOB_ATTRIBUTES: u16 = 0x0009;
    pub const GET_JOBS: u16 = 0x000A;
    pub const GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
}

/// IPP status codes used by this server.
pub mod status {
    pub const OK: u16 = 0x0000;
    pub const OK_IGNORED_OR_SUBSTITUTED: u16 = 0x0001;
    pub const BAD_REQUEST: u16 = 0x0400;
    pub const FORBIDDEN: u16 = 0x0401;
    pub const NOT_AUTHENTICATED: u16 = 0x0402;
    pub const NOT_POSSIBLE: u16 = 0x0404;
    pub const NOT_FOUND: u16 = 0x0406;
    pub const GONE: u16 = 0x0407;
    pub const REQUEST_ENTITY_TOO_LARGE: u16 = 0x0408;
    pub const DOCUMENT_FORMAT_NOT_SUPPORTED: u16 = 0x040A;
    pub const ATTRIBUTES_OR_VALUES_NOT_SUPPORTED: u16 = 0x040B;
    pub const URI_SCHEME_NOT_SUPPORTED: u16 = 0x040C;
    pub const CHARSET_NOT_SUPPORTED: u16 = 0x040D;
    pub const CONFLICTING_ATTRIBUTES: u16 = 0x040E;
    pub const COMPRESSION_NOT_SUPPORTED: u16 = 0x040F;
    pub const COMPRESSION_ERROR: u16 = 0x0410;
    pub const DOCUMENT_FORMAT_ERROR: u16 = 0x0411;
    pub const DOCUMENT_ACCESS_ERROR: u16 = 0x0412;
    pub const INTERNAL_ERROR: u16 = 0x0500;
    pub const OPERATION_NOT_SUPPORTED: u16 = 0x0501;
    pub const SERVICE_UNAVAILABLE: u16 = 0x0502;
    pub const VERSION_NOT_SUPPORTED: u16 = 0x0503;
    pub const DEVICE_ERROR: u16 = 0x0504;
    pub const TEMPORARY_ERROR: u16 = 0x0505;
    pub const NOT_ACCEPTING_JOBS: u16 = 0x0506;
    pub const BUSY: u16 = 0x0507;
    pub const JOB_CANCELED: u16 = 0x0508;

    /// The standard reason phrase for a status code.
    pub fn reason(code: u16) -> &'static str {
        match code {
            0x0000 => "successful-ok",
            0x0001 => "successful-ok-ignored-or-substituted-attributes",
            0x0400 => "client-error-bad-request",
            0x0401 => "client-error-forbidden",
            0x0402 => "client-error-not-authenticated",
            0x0404 => "client-error-not-possible",
            0x0406 => "client-error-not-found",
            0x0407 => "client-error-gone",
            0x0408 => "client-error-request-entity-too-large",
            0x040A => "client-error-document-format-not-supported",
            0x040B => "client-error-attributes-or-values-not-supported",
            0x040C => "client-error-uri-scheme-not-supported",
            0x040D => "client-error-charset-not-supported",
            0x040E => "client-error-conflicting-attributes",
            0x040F => "client-error-compression-not-supported",
            0x0410 => "client-error-compression-error",
            0x0411 => "client-error-document-format-error",
            0x0412 => "client-error-document-access-error",
            0x0500 => "server-error-internal-error",
            0x0501 => "server-error-operation-not-supported",
            0x0502 => "server-error-service-unavailable",
            0x0503 => "server-error-version-not-supported",
            0x0504 => "server-error-device-error",
            0x0505 => "server-error-temporary-error",
            0x0506 => "server-error-not-accepting-jobs",
            0x0507 => "server-error-busy",
            0x0508 => "server-error-job-canceled",
            _ => "unknown",
        }
    }
}

/// One IPP attribute: a value tag, a name and one or more values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Value tag (see [`tag`]).
    pub tag: u8,
    /// Attribute name (`attributes-charset`, `job-id`, ...).
    pub name: String,
    /// Raw values; a `1setOf` attribute has more than one.
    pub values: Vec<Vec<u8>>,
}

impl Attribute {
    pub fn new(tag: u8, name: impl Into<String>, value: impl Into<Vec<u8>>) -> Self {
        Self {
            tag,
            name: name.into(),
            values: vec![value.into()],
        }
    }

    /// First value decoded as UTF-8.
    pub fn as_str(&self) -> Option<&str> {
        self.values.first().and_then(|v| std::str::from_utf8(v).ok())
    }

    /// Every value decoded as UTF-8, skipping invalid ones.
    pub fn strings(&self) -> impl Iterator<Item = &str> {
        self.values
            .iter()
            .filter_map(|v| std::str::from_utf8(v).ok())
    }

    /// First value as a big-endian signed 32-bit integer.
    pub fn as_i32(&self) -> Option<i32> {
        let v = self.values.first()?;
        let bytes: [u8; 4] = v.as_slice().try_into().ok()?;
        Some(i32::from_be_bytes(bytes))
    }

    /// First value as an IPP boolean.
    pub fn as_bool(&self) -> Option<bool> {
        self.values.first().map(|v| v.first().is_some_and(|b| *b != 0))
    }

    /// First value as an IPP resolution `(x, y, units)`.
    pub fn as_resolution(&self) -> Option<(i32, i32, u8)> {
        let v = self.values.first()?;
        if v.len() < 9 {
            return None;
        }
        let x = i32::from_be_bytes(v[0..4].try_into().ok()?);
        let y = i32::from_be_bytes(v[4..8].try_into().ok()?);
        Some((x, y, v[8]))
    }
}

/// A group of attributes introduced by a delimiter tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeGroup {
    /// Delimiter tag (see [`group`]).
    pub tag: u8,
    /// Attributes in wire order.
    pub attributes: Vec<Attribute>,
}

impl AttributeGroup {
    pub fn get(&self, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|a| a.name == name)
    }
}

/// A parsed IPP message (request or response - the layout is identical).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub version_major: u8,
    pub version_minor: u8,
    /// Operation id for requests, status code for responses.
    pub code: u16,
    pub request_id: u32,
    pub groups: Vec<AttributeGroup>,
    /// Document data after the end-of-attributes tag.
    pub data: Vec<u8>,
}

/// Reasons a byte slice is not a valid IPP message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Fewer than the 8 header bytes.
    ShortHeader,
    /// A length field runs past the end of the input.
    Truncated(&'static str),
    /// An attribute value has no name and no preceding attribute.
    OrphanValue,
    /// An attribute appears before any group delimiter.
    AttributeOutsideGroup,
    /// The end-of-attributes tag is missing.
    MissingEndOfAttributes,
    /// The attribute name is not valid UTF-8.
    BadName,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::ShortHeader => f.write_str("message shorter than the 8-byte IPP header"),
            ParseError::Truncated(field) => write!(f, "truncated {field}"),
            ParseError::OrphanValue => f.write_str("attribute value without a name or predecessor"),
            ParseError::AttributeOutsideGroup => {
                f.write_str("attribute found before any group delimiter")
            }
            ParseError::MissingEndOfAttributes => f.write_str("missing end-of-attributes tag"),
            ParseError::BadName => f.write_str("attribute name is not valid UTF-8"),
        }
    }
}

impl std::error::Error for ParseError {}

impl Message {
    /// Parse an IPP message; `data` keeps the bytes after the `0x03` tag.
    pub fn parse(bytes: &[u8]) -> Result<Self, ParseError> {
        if bytes.len() < 8 {
            return Err(ParseError::ShortHeader);
        }
        let version_major = bytes[0];
        let version_minor = bytes[1];
        let code = u16::from_be_bytes([bytes[2], bytes[3]]);
        let request_id = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);

        let mut groups: Vec<AttributeGroup> = Vec::new();
        let mut pos = 8usize;
        loop {
            let delimiter = *bytes.get(pos).ok_or(ParseError::MissingEndOfAttributes)?;
            pos += 1;
            if delimiter == group::END_OF_ATTRIBUTES {
                break;
            }
            // Delimiter tags are 0x01..=0x05; anything else is a value tag.
            if delimiter > group::UNSUPPORTED_ATTRIBUTES {
                return Err(ParseError::AttributeOutsideGroup);
            }
            groups.push(AttributeGroup {
                tag: delimiter,
                attributes: Vec::new(),
            });
            // Attributes belonging to this group follow until the next delimiter.
            loop {
                let Some(&value_tag) = bytes.get(pos) else {
                    return Err(ParseError::MissingEndOfAttributes);
                };
                if value_tag <= group::UNSUPPORTED_ATTRIBUTES {
                    break;
                }
                pos += 1;
                let name_len = read_u16(bytes, &mut pos, "attribute name length")? as usize;
                let name = if name_len == 0 {
                    None
                } else {
                    let raw = bytes
                        .get(pos..pos + name_len)
                        .ok_or(ParseError::Truncated("attribute name"))?;
                    pos += name_len;
                    Some(String::from_utf8(raw.to_vec()).map_err(|_| ParseError::BadName)?)
                };
                let value_len = read_u16(bytes, &mut pos, "attribute value length")? as usize;
                let value = bytes
                    .get(pos..pos + value_len)
                    .ok_or(ParseError::Truncated("attribute value"))?
                    .to_vec();
                pos += value_len;

                let current = groups.last_mut().expect("a group was just pushed");
                match name {
                    Some(name) => current.attributes.push(Attribute {
                        tag: value_tag,
                        name,
                        values: vec![value],
                    }),
                    None => {
                        let attribute =
                            current.attributes.last_mut().ok_or(ParseError::OrphanValue)?;
                        attribute.values.push(value);
                    }
                }
            }
        }

        Ok(Self {
            version_major,
            version_minor,
            code,
            request_id,
            groups,
            data: bytes[pos..].to_vec(),
        })
    }

    /// First group with the given delimiter tag.
    pub fn group(&self, tag: u8) -> Option<&AttributeGroup> {
        self.groups.iter().find(|g| g.tag == tag)
    }

    /// Attribute in the first group with `group_tag`.
    pub fn attribute(&self, group_tag: u8, name: &str) -> Option<&Attribute> {
        self.group(group_tag).and_then(|g| g.get(name))
    }

    /// Attribute in the operation-attributes group.
    pub fn operation_attribute(&self, name: &str) -> Option<&Attribute> {
        self.attribute(group::OPERATION_ATTRIBUTES, name)
    }

    /// `(major, minor)` version.
    pub fn version(&self) -> (u8, u8) {
        (self.version_major, self.version_minor)
    }
}

fn read_u16(bytes: &[u8], pos: &mut usize, field: &'static str) -> Result<u16, ParseError> {
    let raw = bytes
        .get(*pos..*pos + 2)
        .ok_or(ParseError::Truncated(field))?;
    *pos += 2;
    Ok(u16::from_be_bytes([raw[0], raw[1]]))
}

/// Incremental encoder for an IPP message.
#[derive(Debug)]
pub struct MessageBuilder {
    bytes: Vec<u8>,
    request_id: u32,
}

impl MessageBuilder {
    /// Start a message with the given version, code and request id.
    pub fn new(version: (u8, u8), code: u16, request_id: u32) -> Self {
        let mut bytes = Vec::with_capacity(256);
        bytes.push(version.0);
        bytes.push(version.1);
        bytes.extend_from_slice(&code.to_be_bytes());
        bytes.extend_from_slice(&request_id.to_be_bytes());
        Self { bytes, request_id }
    }

    /// Append a group delimiter.
    pub fn group(&mut self, tag: u8) {
        self.bytes.push(tag);
    }

    /// Append one attribute with a raw value.
    pub fn attribute(&mut self, tag: u8, name: &str, value: &[u8]) {
        self.bytes.push(tag);
        let name_len = u16::try_from(name.len()).expect("attribute names are short");
        self.bytes.extend_from_slice(&name_len.to_be_bytes());
        self.bytes.extend_from_slice(name.as_bytes());
        let value_len = u16::try_from(value.len()).expect("attribute values are short");
        self.bytes.extend_from_slice(&value_len.to_be_bytes());
        self.bytes.extend_from_slice(value);
    }

    /// Append another value to the attribute written last (zero name length).
    pub fn additional_value(&mut self, tag: u8, value: &[u8]) {
        self.bytes.push(tag);
        self.bytes.extend_from_slice(&0u16.to_be_bytes());
        let value_len = u16::try_from(value.len()).expect("attribute values are short");
        self.bytes.extend_from_slice(&value_len.to_be_bytes());
        self.bytes.extend_from_slice(value);
    }

    /// Append a string-valued attribute.
    pub fn string(&mut self, tag: u8, name: &str, value: &str) {
        self.attribute(tag, name, value.as_bytes());
    }

    /// Append a 32-bit integer / enum attribute.
    pub fn integer(&mut self, tag: u8, name: &str, value: i32) {
        self.attribute(tag, name, &value.to_be_bytes());
    }

    /// Append a boolean attribute.
    pub fn boolean(&mut self, name: &str, value: bool) {
        self.attribute(tag::BOOLEAN, name, &[u8::from(value)]);
    }

    /// Append an IPP resolution attribute (cross-feed, feed, units=3/dpi).
    pub fn resolution(&mut self, name: &str, dpi: u32) {
        let mut value = Vec::with_capacity(9);
        let dpi = dpi as i32;
        value.extend_from_slice(&dpi.to_be_bytes());
        value.extend_from_slice(&dpi.to_be_bytes());
        value.push(3);
        self.attribute(tag::RESOLUTION, name, &value);
    }

    /// Append a `1setOf` string attribute (first value named, rest unnamed).
    pub fn strings<'a>(&mut self, tag: u8, name: &str, values: impl IntoIterator<Item = &'a str>) {
        let mut first = true;
        for value in values {
            if first {
                self.attribute(tag, name, value.as_bytes());
                first = false;
            } else {
                self.additional_value(tag, value.as_bytes());
            }
        }
    }

    /// Append a `1setOf` integer attribute.
    pub fn integers(&mut self, tag: u8, name: &str, values: impl IntoIterator<Item = i32>) {
        let mut first = true;
        for value in values {
            if first {
                self.integer(tag, name, value);
                first = false;
            } else {
                self.additional_value(tag, &value.to_be_bytes());
            }
        }
    }

    /// The request id this message was built with.
    pub fn request_id(&self) -> u32 {
        self.request_id
    }

    /// Finish the message with end-of-attributes and optional document data.
    pub fn finish_with_data(mut self, data: &[u8]) -> Vec<u8> {
        self.bytes.push(group::END_OF_ATTRIBUTES);
        self.bytes.extend_from_slice(data);
        self.bytes
    }

    /// Finish the message with end-of-attributes.
    pub fn finish(self) -> Vec<u8> {
        self.finish_with_data(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_reads_groups_and_document_data() {
        let mut b = MessageBuilder::new((1, 1), operation::PRINT_JOB, 7);
        b.group(group::OPERATION_ATTRIBUTES);
        b.string(tag::CHARSET, "attributes-charset", "utf-8");
        b.string(tag::NATURAL_LANGUAGE, "attributes-natural-language", "en");
        b.string(tag::MIME_MEDIA_TYPE, "document-format", "image/png");
        b.group(group::JOB_ATTRIBUTES);
        b.integer(tag::INTEGER, "copies", 1);
        let bytes = b.finish_with_data(b"\x89PNG\r\n");

        let message = Message::parse(&bytes).unwrap();
        assert_eq!(message.version(), (1, 1));
        assert_eq!(message.code, operation::PRINT_JOB);
        assert_eq!(message.request_id, 7);
        assert_eq!(message.groups.len(), 2);
        assert_eq!(
            message
                .operation_attribute("document-format")
                .and_then(Attribute::as_str),
            Some("image/png")
        );
        assert_eq!(
            message
                .attribute(group::JOB_ATTRIBUTES, "copies")
                .and_then(Attribute::as_i32),
            Some(1)
        );
        assert_eq!(message.data, b"\x89PNG\r\n");
    }

    #[test]
    fn parser_reads_additional_values() {
        let mut b = MessageBuilder::new((2, 0), operation::GET_PRINTER_ATTRIBUTES, 1);
        b.group(group::OPERATION_ATTRIBUTES);
        b.strings(
            tag::KEYWORD,
            "requested-attributes",
            ["printer-name", "printer-state"],
        );
        let bytes = b.finish();
        let message = Message::parse(&bytes).unwrap();
        let attr = message.operation_attribute("requested-attributes").unwrap();
        assert_eq!(
            attr.strings().collect::<Vec<_>>(),
            ["printer-name", "printer-state"]
        );
    }

    #[test]
    fn parser_rejects_truncated_input() {
        let mut b = MessageBuilder::new((1, 1), operation::GET_JOBS, 3);
        b.group(group::OPERATION_ATTRIBUTES);
        b.string(tag::CHARSET, "attributes-charset", "utf-8");
        let bytes = b.finish();
        for cut in [0, 3, 9, bytes.len() - 1] {
            assert!(Message::parse(&bytes[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn resolution_roundtrip() {
        let mut b = MessageBuilder::new((2, 0), 0x0000, 1);
        b.group(group::PRINTER_ATTRIBUTES);
        b.resolution("printer-resolution-default", 300);
        let bytes = b.finish();
        let message = Message::parse(&bytes).unwrap();
        let attr = message.groups[0].get("printer-resolution-default").unwrap();
        assert_eq!(attr.as_resolution(), Some((300, 300, 3)));
    }
}
