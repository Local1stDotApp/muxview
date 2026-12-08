// Port of agent/AgyRecords.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G1

use crate::prelude::*;

/// What the Antigravity CLI (`agy`) keeps about a conversation outside its
/// transcript, read without its tools: the title in protobuf text format, and
/// the working folder from the conversation's own database.
pub struct AgyRecords;

impl AgyRecords {
    /// A protobuf text-format string (`"Fix the \"build\""`), as the CLI
    /// writes `title:"…"` in `annotations/<id>.pbtxt`. Go's `prototext`
    /// writes UTF-8 as it is and escapes quotes, backslashes and control
    /// characters; C++ writers escape other bytes in octal (`\346`), which is
    /// read too. `None` when the text is not a quoted string.
    pub fn text_format_string(quoted: &str) -> Option<String> {
        let text = quoted.trim_matches(|c| c == ' ' || c == '\t');
        let input = text.strip_prefix('"')?.as_bytes();
        let mut bytes: Vec<u8> = Vec::with_capacity(input.len());
        let mut at = 0;
        let mut closed = false;
        while at < input.len() {
            let byte = input[at];
            at += 1;
            if byte == b'"' {
                closed = true;
                break;
            }
            if byte != b'\\' {
                bytes.push(byte);
                continue;
            }
            if at >= input.len() {
                break;
            }
            let next = input[at];
            at += 1;
            match next {
                b'n' => bytes.push(0x0A),
                b't' => bytes.push(0x09),
                b'r' => bytes.push(0x0D),
                b'0'..=b'7' => {
                    let mut value = u32::from(next - b'0');
                    let mut digits = 0;
                    while digits < 2 && at < input.len() {
                        let digit = input[at];
                        if !(b'0'..=b'7').contains(&digit) {
                            break;
                        }
                        value = value * 8 + u32::from(digit - b'0');
                        at += 1;
                        digits += 1;
                    }
                    bytes.push((value & 0xFF) as u8);
                }
                b'x' => {
                    let mut value = 0;
                    let mut digits = 0;
                    while digits < 2 && at < input.len() {
                        let hex = AgentPath::hex_digit(char::from(input[at]));
                        if hex < 0 {
                            break;
                        }
                        value = value * 16 + hex;
                        at += 1;
                        digits += 1;
                    }
                    bytes.push((value & 0xFF) as u8);
                }
                _ => bytes.push(next),
            }
        }
        // `cut` may have ended a long title before its closing quote.
        let value = kt::string_from_utf8(&bytes);
        if value.is_empty() {
            return None;
        }
        Some(if closed { value } else { format!("{value}…") })
    }

    /// The working folder of the conversation whose transcript is at `path`
    /// (`…/brain/<id>/.system_generated/logs/transcript_full.jsonl`), from the
    /// bytes `AgentSessionScan::detail_command` found in its database: the
    /// conversation's id, `:` (field 7 of the record, a string), a varint
    /// length, then a `file://` URI that long.
    pub fn workspace(hex: &str, path: &str) -> Option<String> {
        let id = Self::conversation_id(path)?;
        let bytes = Self::bytes(hex)?;
        let prefix = format!("{id}:");
        let prefix = prefix.as_bytes();
        if bytes.len() <= prefix.len() || !bytes.starts_with(prefix) {
            return None;
        }
        let mut at = prefix.len();
        let mut length: usize = 0;
        let mut shift = 0;
        while at < bytes.len() && shift < 21 {
            let byte = bytes[at];
            at += 1;
            length |= usize::from(byte & 0x7F) << shift;
            shift += 7;
            if byte < 0x80 {
                break;
            }
        }
        if length == 0 || at + length > bytes.len() {
            return None;
        }
        Self::folder(&kt::string_from_utf8(&bytes[at..at + length]))
    }

    /// `/home/dev/my app` from `file:///home/dev/my%20app`.
    pub fn folder(uri: &str) -> Option<String> {
        let path = AgentPath::percent_decoded(uri.strip_prefix("file://")?)?;
        if !path.starts_with('/') {
            return None;
        }
        Some(match path.strip_suffix('/') {
            Some(trimmed) if path.len() > 1 => trimmed.to_string(),
            _ => path,
        })
    }

    /// The conversation a transcript belongs to: its folder under `brain/`.
    pub fn conversation_id(path: &str) -> Option<String> {
        AgentSessionScan::session_id(path, AgentKind::Agy)
    }

    /// Two hex digits a byte, as `od` prints them; an odd last digit is
    /// left out. Counted in UTF-16 units, as Kotlin's string is.
    pub fn bytes(hex: &str) -> Option<Vec<u8>> {
        let units: Vec<u16> = hex.encode_utf16().collect();
        if units.len() < 2 {
            return None;
        }
        let digit = |unit: u16| char::from_u32(u32::from(unit)).map_or(-1, AgentPath::hex_digit);
        let mut out = Vec::with_capacity(units.len() / 2);
        for [first, second] in units.as_chunks::<2>().0 {
            let (high, low) = (digit(*first), digit(*second));
            if high < 0 || low < 0 {
                return None;
            }
            out.push(((high << 4) | low) as u8);
        }
        Some(out)
    }
}
