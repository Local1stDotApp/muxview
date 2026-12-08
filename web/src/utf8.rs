//! Header lines turned into text the way Ktor 3.6 reads them, a request's
//! and a multipart part's alike: with kotlinx-io's decoder, which agrees
//! with `String::from_utf8_lossy` on well-formed text and differs on how
//! many U+FFFD a malformed sequence becomes. Bodies, files and command
//! output go through the core's `kt::string_from_utf8`, Java's decoder.

const REPLACEMENT: char = '\u{FFFD}';

fn continuation(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

fn scalar(code: u32) -> char {
    char::from_u32(code).unwrap_or(REPLACEMENT)
}

/// kotlinx-io's `readString` (Okio's rules): each malformed sequence is one
/// U+FFFD however long it is, an overlong form or an encoded surrogate
/// included.
pub fn kotlinx(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let end = bytes.len();
    let mut at = 0;
    while at < end {
        let b0 = bytes[at];
        if b0 < 0x80 {
            out.push(char::from(b0));
            at += 1;
        } else if b0 >> 5 == 0b110 {
            at += two(bytes, at, &mut out);
        } else if b0 >> 4 == 0b1110 {
            at += three(bytes, at, &mut out);
        } else if b0 >> 3 == 0b11110 {
            at += four(bytes, at, &mut out);
        } else {
            // A stray continuation byte, or F8..FF.
            out.push(REPLACEMENT);
            at += 1;
        }
    }
    out
}

fn two(bytes: &[u8], at: usize, out: &mut String) -> usize {
    if bytes.len() <= at + 1 || !continuation(bytes[at + 1]) {
        out.push(REPLACEMENT);
        return 1;
    }
    let code = u32::from(bytes[at] & 0x1f) << 6 | u32::from(bytes[at + 1] & 0x3f);
    out.push(if code < 0x80 {
        REPLACEMENT
    } else {
        scalar(code)
    });
    2
}

fn three(bytes: &[u8], at: usize, out: &mut String) -> usize {
    let end = bytes.len();
    if end <= at + 2 {
        out.push(REPLACEMENT);
        return if end <= at + 1 || !continuation(bytes[at + 1]) {
            1
        } else {
            2
        };
    }
    if !continuation(bytes[at + 1]) {
        out.push(REPLACEMENT);
        return 1;
    }
    if !continuation(bytes[at + 2]) {
        out.push(REPLACEMENT);
        return 2;
    }
    let code = u32::from(bytes[at] & 0x0f) << 12
        | u32::from(bytes[at + 1] & 0x3f) << 6
        | u32::from(bytes[at + 2] & 0x3f);
    // Overlong forms and surrogates are rejected whole.
    out.push(if code < 0x800 {
        REPLACEMENT
    } else {
        scalar(code)
    });
    3
}

fn four(bytes: &[u8], at: usize, out: &mut String) -> usize {
    let end = bytes.len();
    if end <= at + 3 {
        out.push(REPLACEMENT);
        return if end <= at + 1 || !continuation(bytes[at + 1]) {
            1
        } else if end <= at + 2 || !continuation(bytes[at + 2]) {
            2
        } else {
            3
        };
    }
    for (offset, &byte) in bytes[at + 1..at + 4].iter().enumerate() {
        if !continuation(byte) {
            out.push(REPLACEMENT);
            return offset + 1;
        }
    }
    let code = u32::from(bytes[at] & 0x07) << 18
        | u32::from(bytes[at + 1] & 0x3f) << 12
        | u32::from(bytes[at + 2] & 0x3f) << 6
        | u32::from(bytes[at + 3] & 0x3f);
    out.push(if code < 0x10000 {
        REPLACEMENT
    } else {
        scalar(code)
    });
    4
}
