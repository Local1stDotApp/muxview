//! Bytes turned into text the way the Kotlin server's libraries do it. They
//! agree with `String::from_utf8_lossy` on well-formed text and differ on
//! how many U+FFFD a malformed sequence becomes: Java's decoder for bodies,
//! files and command output, kotlinx-io's for the header lines Ktor 3.6
//! reads, a request's and a multipart part's alike.

const REPLACEMENT: char = '\u{FFFD}';

fn continuation(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

/// Java's `String(bytes, Charsets.UTF_8)`. It differs from
/// `from_utf8_lossy` on an encoded surrogate (`ED A0..BF ..`): one U+FFFD
/// for the three bytes, where the maximal-subpart rule gives three.
pub fn java(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let end = bytes.len();
    let mut at = 0;
    while at < end {
        let b1 = bytes[at];
        at += 1;
        if b1 < 0x80 {
            out.push(char::from(b1));
        } else if b1 >> 5 == 0b110 && b1 & 0x1e != 0 {
            // C2..DF: two bytes.
            if at < end {
                let b2 = bytes[at];
                if continuation(b2) {
                    at += 1;
                    out.push(scalar(u32::from(b1 & 0x1f) << 6 | u32::from(b2 & 0x3f)));
                } else {
                    out.push(REPLACEMENT);
                }
                continue;
            }
            out.push(REPLACEMENT);
            break;
        } else if b1 >> 4 == 0b1110 {
            if at + 1 < end {
                let (b2, b3) = (bytes[at], bytes[at + 1]);
                if malformed3(b1, b2, b3) {
                    out.push(REPLACEMENT);
                    at += usize::from(!(b1 == 0xe0 && b2 & 0xe0 == 0x80 || !continuation(b2)));
                } else {
                    at += 2;
                    let c = u32::from(b1 & 0x0f) << 12
                        | u32::from(b2 & 0x3f) << 6
                        | u32::from(b3 & 0x3f);
                    // A surrogate in three bytes is one malformed sequence.
                    out.push(char::from_u32(c).unwrap_or(REPLACEMENT));
                }
                continue;
            }
            if at < end && (b1 == 0xe0 && bytes[at] & 0xe0 == 0x80 || !continuation(bytes[at])) {
                out.push(REPLACEMENT);
                continue;
            }
            out.push(REPLACEMENT);
            break;
        } else if b1 >> 3 == 0b11110 {
            if at + 2 < end {
                let (b2, b3, b4) = (bytes[at], bytes[at + 1], bytes[at + 2]);
                let c = u32::from(b1 & 0x07) << 18
                    | u32::from(b2 & 0x3f) << 12
                    | u32::from(b3 & 0x3f) << 6
                    | u32::from(b4 & 0x3f);
                if !continuation(b2)
                    || !continuation(b3)
                    || !continuation(b4)
                    || !(0x10000..=0x10ffff).contains(&c)
                {
                    out.push(REPLACEMENT);
                    at += malformed4(b1, b2, b3) - 1;
                } else {
                    at += 3;
                    out.push(scalar(c));
                }
                continue;
            }
            if b1 > 0xf4 || at < end && malformed4_2(b1, bytes[at]) {
                out.push(REPLACEMENT);
                continue;
            }
            at += 1;
            out.push(REPLACEMENT);
            if at < end && !continuation(bytes[at]) {
                continue;
            }
            break;
        } else {
            out.push(REPLACEMENT);
        }
    }
    out
}

fn malformed3(b1: u8, b2: u8, b3: u8) -> bool {
    b1 == 0xe0 && b2 & 0xe0 == 0x80 || !continuation(b2) || !continuation(b3)
}

fn malformed4_2(b1: u8, b2: u8) -> bool {
    b1 == 0xf0 && !(0x90..=0xbf).contains(&b2)
        || b1 == 0xf4 && b2 & 0xf0 != 0x80
        || !continuation(b2)
}

/// How many bytes one U+FFFD stands for in a malformed four-byte sequence.
fn malformed4(b1: u8, b2: u8, b3: u8) -> usize {
    if b1 > 0xf4 || malformed4_2(b1, b2) {
        1
    } else if !continuation(b3) {
        2
    } else {
        3
    }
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
