//! Text counted the way clients and terminals count it, where that differs
//! from Rust's `str`: offsets in UTF-16 units, as the apps' text fields and
//! the web page count them; screen lines, which a bare carriage return also
//! ends; and numbers rounded for people.

/// The length of `text` in UTF-16 units.
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The byte offset of a UTF-16 offset. One inside a surrogate pair moves to
/// the pair's start, one past the end to the end.
pub fn utf16_to_byte(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        if units + c.len_utf16() > utf16 {
            return at;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// The UTF-16 offset of a byte offset, for a number that reaches a client.
pub fn byte_to_utf16(text: &str, byte: usize) -> usize {
    let mut end = byte.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    utf16_len(&text[..end])
}

/// The lines of a terminal screen or a command's output: "\r\n", "\n" and a
/// bare "\r" each end one, and an empty last line is kept ("a\n" gives two).
pub fn lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut bytes = text.bytes().enumerate().peekable();
    while let Some((at, byte)) = bytes.next() {
        if byte != b'\n' && byte != b'\r' {
            continue;
        }
        lines.push(&text[start..at]);
        start = at + 1;
        if byte == b'\r' && bytes.next_if(|&(_, next)| next == b'\n').is_some() {
            start += 1;
        }
    }
    lines.push(&text[start..]);
    lines
}

/// A long file's first bytes without the broken end its cut left: back to the
/// last line end when that keeps at least half of them, otherwise off a UTF-8
/// character split in two.
pub fn cut_at_boundary(head: &[u8]) -> &[u8] {
    if let Some(newline) = head.iter().rposition(|&byte| byte == b'\n')
        && newline >= head.len() / 2
    {
        return &head[..=newline];
    }
    // A character is at most four bytes, so its first is one of the last four.
    for (back, &byte) in head.iter().rev().take(4).enumerate() {
        let length = byte.leading_ones() as usize;
        if length == 1 {
            continue;
        }
        let whole = length <= back + 1;
        return if whole {
            head
        } else {
            &head[..head.len() - back - 1]
        };
    }
    head
}

/// `value` with `decimals` places, as durations and token counts are shown:
/// the shortest digits that name the number, rounded half up, so 0.25 is
/// "0.3" and 0.15 is "0.2", where `{:.1}` gives "0.2" and "0.1".
pub fn fixed(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    // The shortest digits that read back as the value: `0.d1d2… × 10^point`.
    let shortest = format!("{:e}", value.abs());
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let mut digits: Vec<u8> = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|digit| digit - b'0')
        .collect();
    let mut point = if value == 0.0 {
        1
    } else {
        exponent.parse::<i32>().unwrap_or(0) + 1
    };
    let kept = point + decimals as i32;
    if kept < 0 {
        digits = vec![0];
        point = 1;
    } else if let Some(&next) = digits.get(kept as usize) {
        digits.truncate(kept as usize);
        if next >= 5 {
            // Carry; past the first digit it makes a new one in front.
            match digits.iter().rposition(|&digit| digit < 9) {
                Some(at) => {
                    digits[at] += 1;
                    digits[at + 1..].fill(0);
                }
                None => {
                    digits.fill(0);
                    digits.insert(0, 1);
                    point += 1;
                }
            }
        }
        if digits.is_empty() {
            digits = vec![0];
            point = 1;
        }
    }
    let digit = |at: i32| match usize::try_from(at) {
        Ok(at) => char::from(b'0' + digits.get(at).copied().unwrap_or(0)),
        Err(_) => '0',
    };
    let mut shown = String::new();
    if value.is_sign_negative() {
        shown.push('-');
    }
    if point <= 0 {
        shown.push('0');
    }
    shown.extend((0..point).map(digit));
    if decimals > 0 {
        shown.push('.');
        shown.extend((point..point + decimals as i32).map(digit));
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_convert() {
        let text = "a\u{1F600}b";
        assert_eq!(utf16_len(text), 4);
        assert_eq!(utf16_to_byte(text, 3), 5);
        // Inside the pair, its start; past the end, the end.
        assert_eq!(utf16_to_byte(text, 2), 1);
        assert_eq!(utf16_to_byte(text, 9), 6);
        assert_eq!(byte_to_utf16(text, 5), 3);
        // Inside a character, its start.
        assert_eq!(byte_to_utf16(text, 3), 1);
    }

    #[test]
    fn screen_lines_end_at_a_bare_return_too() {
        assert_eq!(lines("a\r\nb\rc\n"), ["a", "b", "c", ""]);
        assert_eq!(lines("\r\r\n"), ["", "", ""]);
        assert_eq!(lines(""), [""]);
        assert_eq!(lines("\u{2028}"), ["\u{2028}"]);
    }

    #[test]
    fn numbers_round_half_up_for_people() {
        assert_eq!(fixed(0.25, 1), "0.3");
        assert_eq!(fixed(0.15, 1), "0.2");
        assert_eq!(fixed(2.675, 2), "2.68");
        assert_eq!(fixed(0.06, 1), "0.1");
        assert_eq!(fixed(0.04, 1), "0.0");
        assert_eq!(fixed(-0.04, 1), "-0.0");
        assert_eq!(fixed(0.125, 2), "0.13");
        assert_eq!(fixed(9.96, 1), "10.0");
        assert_eq!(fixed(99.95, 1), "100.0");
        assert_eq!(fixed(1234567.0, 2), "1234567.00");
        assert_eq!(fixed(12.0, 0), "12");
        assert_eq!(fixed(0.0, 1), "0.0");
        assert_eq!(fixed(1e-9, 1), "0.0");
    }
}
