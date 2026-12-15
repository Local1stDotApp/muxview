// String and number semantics of the Kotlin and Java standard library, where
// they differ from Rust's, so every client reads the same text the same way.
// Each helper names the function it matches, checked against Kotlin 2.4 on
// JDK 25.
//
// The JVM's strings are UTF-16; these helpers count `char`s (code points)
// unless they say UTF-16, which agrees with the JVM for all text outside the
// astral planes (emoji). Offsets they take or return are byte offsets into
// the `&str`, except the `utf16_*` conversions. Where the JVM throws on an
// index out of range, they clamp instead, so input from a server never
// panics.
//
// Mappings that need no helper: `Char.code` → `c as u32`; `indexOf(str)` →
// `find` (a byte offset); `lowercase()`/`uppercase()` (Locale.ROOT) →
// `to_lowercase()`/`to_uppercase()`; `isLowerCase()` → `char::is_lowercase`;
// `split(…)` → `split` (both keep trailing empty parts); `trimEnd('/')` →
// `trim_end_matches('/')`; `repeat(n)` → `repeat(n)`; `String.format("%02d")`
// → `format!("{:02}")`; `"%.1f"` → [`format_fixed`].

use std::cmp::Ordering;

/// `Char.isWhitespace()` on the JVM: `Character.isWhitespace(c) ||
/// Character.isSpaceChar(c)`. Unlike Rust's `char::is_whitespace` it counts
/// U+001C–U+001F and not U+0085 (NEL); like it, it counts the no-break
/// spaces (U+00A0, U+2007, U+202F).
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{0B}'
            | '\u{0C}'
            | '\r'
            | '\u{1C}'..='\u{1F}'
            | ' '
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// `String.trim()`: drops [`is_whitespace`] characters at both ends.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

/// `String.trimStart()`.
pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_whitespace)
}

/// `String.trimEnd()`.
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_whitespace)
}

/// `CharSequence.isBlank()`: empty, or only [`is_whitespace`] characters.
pub fn is_blank(s: &str) -> bool {
    s.chars().all(is_whitespace)
}

/// `CharSequence.isNotBlank()`.
pub fn is_not_blank(s: &str) -> bool {
    !is_blank(s)
}

/// `CharSequence.lines()`: splits on "\r\n", "\n" and "\r", and keeps a
/// trailing empty line ("a\n" → ["a", ""], "" → [""]).
pub fn lines(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            b'\r' => {
                out.push(&s[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// The first code point of each run of ten decimal digits (Unicode general
/// category Nd, Unicode 15 as in JDK 21+).
const DIGIT_ZEROS: [u32; 68] = [
    0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66,
    0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90,
    0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650,
    0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60, 0x16AC0,
    0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E950,
    0x1FBF0,
];

/// `Character.digit(c, 10)`: the value of a decimal digit of any script.
pub fn digit_value(c: char) -> Option<u32> {
    let code = c as u32;
    if c.is_ascii() {
        return c.to_digit(10);
    }
    let at = DIGIT_ZEROS.partition_point(|&zero| zero <= code);
    let zero = *DIGIT_ZEROS.get(at.checked_sub(1)?)?;
    (code - zero < 10).then_some(code - zero)
}

/// `Char.isDigit()`: a decimal digit of any script (general category Nd),
/// not only 0–9.
pub fn is_digit(c: char) -> bool {
    digit_value(c).is_some()
}

/// `Character.digit(c, radix)`: decimal digits of any script, then ASCII
/// and full-width Latin letters for radixes above ten.
pub fn digit_value_radix(c: char, radix: u32) -> Option<u32> {
    let value = match c {
        'a'..='z' => c as u32 - 'a' as u32 + 10,
        'A'..='Z' => c as u32 - 'A' as u32 + 10,
        '\u{FF41}'..='\u{FF5A}' => c as u32 - 0xFF41 + 10,
        '\u{FF21}'..='\u{FF3A}' => c as u32 - 0xFF21 + 10,
        _ => digit_value(c)?,
    };
    (value < radix).then_some(value)
}

/// `Char.isLetter()`. Rust's `is_alphabetic` also counts letter numbers
/// (U+2160 "Ⅰ") and some combining marks that Java does not; the core only
/// asks about text where that never decides anything.
pub fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

/// `Char.isLetterOrDigit()`: [`is_letter`] or [`is_digit`] (not Rust's
/// `is_alphanumeric`, which also counts "²" and "½").
pub fn is_letter_or_digit(c: char) -> bool {
    is_letter(c) || is_digit(c)
}

/// `Char.lowercaseChar()` (`Character.toLowerCase`): one character for one,
/// so a character whose lowercase is longer keeps its first one ("İ" → "i").
pub fn lowercase_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// `Char.uppercaseChar()` (`Character.toUpperCase`): a character whose
/// uppercase is more than one character stays as it is ("ß").
pub fn uppercase_char(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// The `ignoreCase = true` comparison of two characters.
pub fn char_equals_ignore_case(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    let (upper_a, upper_b) = (uppercase_char(a), uppercase_char(b));
    upper_a == upper_b || lowercase_char(upper_a) == lowercase_char(upper_b)
}

/// `String.equals(other, ignoreCase = true)`.
pub fn equals_ignore_case(a: &str, b: &str) -> bool {
    a.chars().count() == b.chars().count()
        && a.chars()
            .zip(b.chars())
            .all(|(x, y)| char_equals_ignore_case(x, y))
}

/// `startsWith(prefix, ignoreCase = true)`.
pub fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    let mut chars = s.chars();
    prefix
        .chars()
        .all(|p| chars.next().is_some_and(|c| char_equals_ignore_case(c, p)))
}

/// `endsWith(suffix, ignoreCase = true)`.
pub fn ends_with_ignore_case(s: &str, suffix: &str) -> bool {
    let mut chars = s.chars().rev();
    suffix
        .chars()
        .rev()
        .all(|p| chars.next().is_some_and(|c| char_equals_ignore_case(c, p)))
}

/// `indexOf(needle, ignoreCase = true)`: the byte offset of the first match.
pub fn index_of_ignore_case(s: &str, needle: &str) -> Option<usize> {
    s.char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(s.len()))
        .find(|&at| starts_with_ignore_case(&s[at..], needle))
}

/// `contains(needle, ignoreCase = true)`.
pub fn contains_ignore_case(s: &str, needle: &str) -> bool {
    index_of_ignore_case(s, needle).is_some()
}

/// The byte offset of the character at `index` (counted in `char`s), or the
/// text's length past its end.
pub fn char_index_to_byte(s: &str, index: usize) -> usize {
    s.char_indices().nth(index).map_or(s.len(), |(at, _)| at)
}

/// `substring(start, end)` counted in `char`s; clamped instead of throwing.
pub fn substring(s: &str, start: usize, end: usize) -> &str {
    let from = char_index_to_byte(s, start);
    let to = char_index_to_byte(s, end).max(from);
    &s[from..to]
}

/// `substring(start)` counted in `char`s.
pub fn substring_from(s: &str, start: usize) -> &str {
    &s[char_index_to_byte(s, start)..]
}

/// `take(n)`: the first `n` characters, or all of them.
pub fn take(s: &str, n: usize) -> &str {
    &s[..char_index_to_byte(s, n)]
}

/// `drop(n)`: all but the first `n` characters.
pub fn drop(s: &str, n: usize) -> &str {
    &s[char_index_to_byte(s, n)..]
}

/// `takeLast(n)`: the last `n` characters, or all of them.
pub fn take_last(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    &s[char_index_to_byte(s, count.saturating_sub(n))..]
}

/// `dropLast(n)`: all but the last `n` characters.
pub fn drop_last(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    &s[..char_index_to_byte(s, count.saturating_sub(n))]
}

/// `padStart(length, pad)`, counted in `char`s.
pub fn pad_start(s: &str, length: usize, pad: char) -> String {
    let count = s.chars().count();
    let mut out = String::with_capacity(s.len() + length.saturating_sub(count));
    out.extend(std::iter::repeat_n(pad, length.saturating_sub(count)));
    out.push_str(s);
    out
}

/// `length`: the text's length in UTF-16 units, as the JVM, Swift's
/// `utf16.count` and JavaScript count it.
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// The byte offset of a UTF-16 offset (from the JVM, Swift's NSRange or the
/// web page); one inside a surrogate pair moves to the pair's start, one past
/// the end to the end.
pub fn utf16_to_byte(s: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (at, c) in s.char_indices() {
        if units + c.len_utf16() > utf16 {
            return at;
        }
        units += c.len_utf16();
    }
    s.len()
}

/// The UTF-16 offset of a byte offset, for a number that reaches a client.
pub fn byte_to_utf16(s: &str, byte: usize) -> usize {
    let mut end = byte.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    utf16_len(&s[..end])
}

/// `substringBefore(delimiter)`: the whole text when it has none.
pub fn substring_before<'a>(s: &'a str, delimiter: &str) -> &'a str {
    s.find(delimiter).map_or(s, |at| &s[..at])
}

/// `substringAfter(delimiter)`: the whole text when it has none.
pub fn substring_after<'a>(s: &'a str, delimiter: &str) -> &'a str {
    s.find(delimiter).map_or(s, |at| &s[at + delimiter.len()..])
}

/// `substringBeforeLast(delimiter)`: the whole text when it has none.
pub fn substring_before_last<'a>(s: &'a str, delimiter: &str) -> &'a str {
    s.rfind(delimiter).map_or(s, |at| &s[..at])
}

/// `substringAfterLast(delimiter)`: the whole text when it has none.
pub fn substring_after_last<'a>(s: &'a str, delimiter: &str) -> &'a str {
    s.rfind(delimiter)
        .map_or(s, |at| &s[at + delimiter.len()..])
}

/// `removePrefix(prefix)`.
pub fn remove_prefix<'a>(s: &'a str, prefix: &str) -> &'a str {
    s.strip_prefix(prefix).unwrap_or(s)
}

/// `removeSuffix(suffix)`.
pub fn remove_suffix<'a>(s: &'a str, suffix: &str) -> &'a str {
    s.strip_suffix(suffix).unwrap_or(s)
}

/// `String.compareTo`: by UTF-16 unit, which orders characters above U+FFFF
/// before U+E000–U+FFFF, unlike `str`'s `Ord`.
pub fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `String.hashCode()`: Java's `s[0]*31^(n-1) + … + s[n-1]` over UTF-16
/// units, wrapping.
pub fn string_hash_code(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(unit as i32)
    })
}

/// `String(bytes, Charsets.UTF_8)`, as Java decodes it: each malformed
/// sequence becomes one U+FFFD. Well-formed text decodes as with
/// `from_utf8_lossy`, but Java counts some malformed sequences differently:
/// an encoded surrogate (`ED A0..BF ..`) is one U+FFFD for its three bytes,
/// where the maximal-subpart rule gives three.
pub fn string_from_utf8(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut rest = bytes;
    // Well-formed runs go through the standard library; only where it stops
    // does Java's rule say how many bytes the U+FFFD stands for.
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                out.push_str(text);
                break;
            }
            Err(error) => {
                let (valid, malformed) = rest.split_at(error.valid_up_to());
                out.push_str(&String::from_utf8_lossy(valid));
                out.push('\u{FFFD}');
                rest = &malformed[java_malformed_len(malformed)..];
            }
        }
    }
    out
}

fn is_continuation(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

/// How many bytes Java's UTF-8 decoder replaces with one U+FFFD at the start
/// of `bytes`, where a malformed sequence starts. A sequence cut off by the
/// end of the input takes the rest.
fn java_malformed_len(bytes: &[u8]) -> usize {
    let end = bytes.len();
    let b1 = bytes[0];
    if b1 >> 5 == 0b110 && b1 & 0x1e != 0 {
        // C2..DF without a continuation byte after it.
        1
    } else if b1 >> 4 == 0b1110 {
        let overlong_or_cut = |b2: u8| b1 == 0xe0 && b2 & 0xe0 == 0x80 || !is_continuation(b2);
        if end >= 3 {
            let (b2, b3) = (bytes[1], bytes[2]);
            if overlong_or_cut(b2) || !is_continuation(b3) {
                1 + usize::from(!overlong_or_cut(b2))
            } else {
                // A surrogate in three bytes.
                3
            }
        } else if end == 2 && overlong_or_cut(bytes[1]) {
            1
        } else {
            end
        }
    } else if b1 >> 3 == 0b11110 {
        let bad_second = |b2: u8| {
            b1 == 0xf0 && !(0x90..=0xbf).contains(&b2)
                || b1 == 0xf4 && b2 & 0xf0 != 0x80
                || !is_continuation(b2)
        };
        if b1 > 0xf4 || end >= 2 && bad_second(bytes[1]) {
            1
        } else if end >= 4 {
            // The second byte fits, so the third or the fourth does not.
            if is_continuation(bytes[2]) { 3 } else { 2 }
        } else if end >= 3 && !is_continuation(bytes[2]) {
            2
        } else {
            end
        }
    } else {
        // A continuation byte, C0, C1 or F8..FF.
        1
    }
}

/// `toLongOrNull(radix)`: an optional `+` or `-`, then digits of
/// [`digit_value_radix`]; null on overflow.
pub fn to_long_radix_or_null(s: &str, radix: u32) -> Option<i64> {
    let mut chars = s.chars().peekable();
    let first = *chars.peek()?;
    let negative = first == '-';
    if first < '0' {
        if first != '-' && first != '+' {
            return None;
        }
        chars.next();
        chars.peek()?;
    }
    // Accumulated negatively, so `Long.MIN_VALUE` fits.
    let mut result: i64 = 0;
    for c in chars {
        let digit = digit_value_radix(c, radix)? as i64;
        result = result.checked_mul(radix as i64)?.checked_sub(digit)?;
    }
    if negative {
        Some(result)
    } else {
        result.checked_neg()
    }
}

/// `String.toLongOrNull()`.
pub fn to_long_or_null(s: &str) -> Option<i64> {
    to_long_radix_or_null(s, 10)
}

/// `String.toIntOrNull()`.
pub fn to_int_or_null(s: &str) -> Option<i32> {
    to_long_or_null(s).and_then(|value| i32::try_from(value).ok())
}

/// `toIntOrNull(radix)`.
pub fn to_int_radix_or_null(s: &str, radix: u32) -> Option<i32> {
    to_long_radix_or_null(s, radix).and_then(|value| i32::try_from(value).ok())
}

/// `String.toDoubleOrNull()` (Java's `Double.valueOf` grammar): surrounding
/// characters up to U+0020 are ignored; then an optional sign and `NaN`,
/// `Infinity` or a decimal number, which may end in `f`, `F`, `d` or `D`.
/// Hexadecimal floating-point literals ("0x1p3") are not read.
pub fn to_double_or_null(s: &str) -> Option<f64> {
    let text = s.trim_matches(|c: char| c <= ' ');
    let (negative, unsigned) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let value = match unsigned {
        "NaN" => f64::NAN,
        "Infinity" => f64::INFINITY,
        _ => {
            let number = unsigned
                .strip_suffix(['f', 'F', 'd', 'D'])
                .unwrap_or(unsigned);
            let bytes = number.as_bytes();
            let mut i = 0;
            let digits = |i: &mut usize| {
                let start = *i;
                while *i < bytes.len() && bytes[*i].is_ascii_digit() {
                    *i += 1;
                }
                *i - start
            };
            let whole = digits(&mut i);
            let mut fraction = 0;
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
                fraction = digits(&mut i);
            }
            if whole + fraction == 0 {
                return None;
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                if digits(&mut i) == 0 {
                    return None;
                }
            }
            if i != bytes.len() {
                return None;
            }
            number.parse::<f64>().ok()?
        }
    };
    Some(if negative { -value } else { value })
}

/// The shortest digits that read back as `value` (positive, finite, not
/// zero), and the exponent of the first: `value = d.ddd × 10^exponent`.
fn shortest_digits(value: f64) -> (Vec<u8>, i32) {
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let digits = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    (digits, exponent.parse().unwrap_or(0))
}

/// `Double.toString()`: the shortest digits that read back, written plainly
/// from 10^-3 up to 10^7 ("0.001", "123.0") and as "1.2345E7" outside it.
pub fn double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .into();
    }
    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    let magnitude = value.abs();
    let (digits, exponent) = shortest_digits(magnitude);
    let digit = |k: usize| char::from(b'0' + digits.get(k).copied().unwrap_or(0));
    if (1e-3..1e7).contains(&magnitude) {
        if exponent >= 0 {
            let whole = exponent as usize + 1;
            (0..whole).for_each(|k| out.push(digit(k)));
            out.push('.');
            if digits.len() > whole {
                (whole..digits.len()).for_each(|k| out.push(digit(k)));
            } else {
                out.push('0');
            }
        } else {
            out.push_str("0.");
            (1..-exponent).for_each(|_| out.push('0'));
            (0..digits.len()).for_each(|k| out.push(digit(k)));
        }
    } else {
        out.push(digit(0));
        out.push('.');
        if digits.len() > 1 {
            (1..digits.len()).for_each(|k| out.push(digit(k)));
        } else {
            out.push('0');
        }
        out.push('E');
        out.push_str(&exponent.to_string());
    }
    out
}

/// `String.format(Locale.ROOT, "%.<decimals>f", value)`: Java rounds the
/// shortest digits half up ("%.1f" of 0.25 is "0.3", of 0.15 "0.2"), where
/// Rust's `{:.1}` rounds the exact binary value half to even.
pub fn format_fixed(value: f64, decimals: usize) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    let magnitude = value.abs();
    // value = 0.d1d2… × 10^point
    let (mut digits, mut point) = if magnitude == 0.0 {
        (vec![0], 1)
    } else {
        let (digits, exponent) = shortest_digits(magnitude);
        (digits, exponent + 1)
    };
    let keep = point + decimals as i32;
    if keep < 0 {
        digits = vec![0];
        point = 1;
    } else if (keep as usize) < digits.len() {
        let keep = keep as usize;
        let round_up = digits[keep] >= 5;
        digits.truncate(keep);
        if round_up {
            let mut k = digits.len();
            loop {
                if k == 0 {
                    digits.insert(0, 1);
                    point += 1;
                    break;
                }
                k -= 1;
                if digits[k] == 9 {
                    digits[k] = 0;
                } else {
                    digits[k] += 1;
                    break;
                }
            }
        }
        if digits.is_empty() {
            digits = vec![0];
            point = 1;
        }
    }
    let digit = |k: i32| {
        if k < 0 {
            '0'
        } else {
            char::from(b'0' + digits.get(k as usize).copied().unwrap_or(0))
        }
    };
    if point <= 0 {
        out.push('0');
    } else {
        (0..point).for_each(|k| out.push(digit(k)));
    }
    if decimals > 0 {
        out.push('.');
        (point..point + decimals as i32).for_each(|k| out.push(digit(k)));
    }
    out
}

/// `System.currentTimeMillis()`.
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// The 16 bytes of a random version 4 UUID, as `UUID.randomUUID` makes
/// them: from the operating system's random source, with the version and
/// variant bits set.
pub fn random_uuid_bytes() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // No random source at all: std's randomly keyed hasher over a
        // counter and the clock still keeps two names apart.
        use std::hash::{BuildHasher, Hasher, RandomState};
        use std::sync::atomic::{AtomicU64, Ordering};
        static CALLS: AtomicU64 = AtomicU64::new(0);
        for half in bytes.chunks_mut(8) {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u64(CALLS.fetch_add(1, Ordering::Relaxed));
            hasher.write_i64(now_millis());
            half.copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes
}

/// `UUID.randomUUID().toString()`: a random version 4 UUID in lowercase hex.
pub fn random_uuid() -> String {
    let hex: String = random_uuid_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// `Instant.parse(text).toEpochMilli()`: an ISO-8601 instant such as
/// "2026-01-02T03:04:05.678Z" or one with an offset; null where Java throws.
pub fn instant_parse_millis(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|instant| instant.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values below were printed by Kotlin 2.4 on JDK 25.

    #[test]
    fn whitespace_is_kotlins() {
        assert!(is_whitespace('\u{A0}'));
        assert!(is_whitespace('\u{1C}'));
        assert!(!is_whitespace('\u{85}'));
        assert!(!is_whitespace('\u{200B}'));
        assert_eq!(trim("\u{A0} a \u{85}"), "a \u{85}");
        assert!(is_blank(" \u{3000}\t"));
        assert!(!is_blank("\u{200B}"));
    }

    #[test]
    fn lines_keep_a_trailing_empty_line() {
        assert_eq!(lines("a\r\nb\rc\n"), vec!["a", "b", "c", ""]);
        assert_eq!(lines(""), vec![""]);
        assert_eq!(lines("\u{2028}"), vec!["\u{2028}"]);
    }

    #[test]
    fn doubles_print_as_java_does() {
        assert_eq!(double_to_string(12345678.5), "1.23456785E7");
        assert_eq!(double_to_string(0.001), "0.001");
        assert_eq!(double_to_string(1.0E-4), "1.0E-4");
        assert_eq!(double_to_string(1e7), "1.0E7");
        assert_eq!(double_to_string(123.0), "123.0");
        assert_eq!(double_to_string(1e21), "1.0E21");
        assert_eq!(double_to_string(2e-3), "0.002");
        assert_eq!(double_to_string(-0.5), "-0.5");
        assert_eq!(double_to_string(f64::NAN), "NaN");
    }

    #[test]
    fn fixed_formats_round_half_up() {
        assert_eq!(format_fixed(0.25, 1), "0.3");
        assert_eq!(format_fixed(0.15, 1), "0.2");
        assert_eq!(format_fixed(2.675, 2), "2.68");
        assert_eq!(format_fixed(0.06, 1), "0.1");
        assert_eq!(format_fixed(-0.04, 1), "-0.0");
        assert_eq!(format_fixed(0.125, 2), "0.13");
        assert_eq!(format_fixed(9.96, 1), "10.0");
        assert_eq!(format_fixed(1234567.0, 2), "1234567.00");
        assert_eq!(format_fixed(0.004, 1), "0.0");
        assert_eq!(format_fixed(12.0, 0), "12");
    }

    #[test]
    fn numbers_parse_as_kotlin_does() {
        assert_eq!(to_int_or_null("+12"), Some(12));
        assert_eq!(to_int_or_null("\u{663}\u{664}"), Some(34));
        assert_eq!(to_int_or_null("-"), None);
        assert_eq!(to_int_or_null("2147483648"), None);
        assert_eq!(to_int_or_null("-2147483648"), Some(i32::MIN));
        assert_eq!(to_long_radix_or_null("ff", 16), Some(255));
        assert_eq!(to_long_radix_or_null("+FF", 16), Some(255));
        assert_eq!(to_long_or_null("9223372036854775808"), None);
        assert_eq!(to_long_or_null("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(to_double_or_null(" 1.5 "), Some(1.5));
        assert_eq!(to_double_or_null("1.5f"), Some(1.5));
        assert_eq!(to_double_or_null("inf"), None);
        assert_eq!(to_double_or_null("Infinity"), Some(f64::INFINITY));
        assert_eq!(to_double_or_null(".5"), Some(0.5));
        assert_eq!(to_double_or_null("1."), Some(1.0));
        assert_eq!(to_double_or_null("1e5"), Some(100000.0));
        assert_eq!(to_double_or_null(""), None);
        assert_eq!(to_double_or_null("1_0"), None);
    }

    #[test]
    fn characters_as_java_classifies_them() {
        assert!(is_digit('\u{663}'));
        assert!(!is_digit('\u{B2}'));
        assert_eq!(digit_value('\u{FF15}'), Some(5));
        assert!(!is_letter('\u{24B6}') || '\u{24B6}'.is_alphabetic());
        assert_eq!(lowercase_char('\u{130}'), 'i');
        assert_eq!(uppercase_char('\u{DF}'), '\u{DF}');
        assert!(equals_ignore_case("GPT-5", "gpt-5"));
        assert!(contains_ignore_case(
            "Select Model and Effort",
            "model and effort"
        ));
        assert_eq!(index_of_ignore_case("a For b", " for "), Some(1));
    }

    #[test]
    fn hash_codes_and_order_are_javas() {
        assert_eq!(
            string_hash_code("0193e2a1-aaaa-7bbb-8ccc-123456789abc"),
            1992834405
        );
        assert_eq!(string_hash_code("a\u{1F600}"), 1866116);
        assert_eq!(compare_utf16("\u{1F600}", "\u{FF01}"), Ordering::Less);
    }

    #[test]
    fn utf16_offsets_convert() {
        let text = "a\u{1F600}b";
        assert_eq!(utf16_len(text), 4);
        assert_eq!(utf16_to_byte(text, 3), 5);
        assert_eq!(utf16_to_byte(text, 2), 1);
        assert_eq!(byte_to_utf16(text, 5), 3);
        assert_eq!(take("h\u{E9}llo", 2), "h\u{E9}");
        assert_eq!(drop_last("abc", 5), "");
        assert_eq!(substring("abcdef", 4, 2), "");
        assert_eq!(pad_start("7", 3, '0'), "007");
        assert_eq!(
            substring_after_last(".gemini/antigravity-cli", "/"),
            "antigravity-cli"
        );
        assert_eq!(substring_before("no-delimiter", ":"), "no-delimiter");
    }

    #[test]
    fn instants_parse_to_millis() {
        assert_eq!(instant_parse_millis("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(instant_parse_millis("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(instant_parse_millis("yesterday"), None);
    }

    #[test]
    fn random_uuids_are_version_4_and_differ() {
        let first = random_uuid();
        let parts: Vec<&str> = first.split('-').collect();
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
        assert!(
            first
                .bytes()
                .all(|byte| byte == b'-' || byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
        assert_ne!(first, random_uuid());
    }

    /// Each case between `<` and `>`: the text a file holding it came back
    /// as Java's decoder gives it, which the server reading it used.
    #[test]
    fn malformed_utf8_decodes_as_java_decodes_it() {
        let cases: &[(&[u8], &str)] = &[
            (b"\xc0\xae", "\u{FFFD}\u{FFFD}"),
            (b"\xed\xa0\x80", "\u{FFFD}"),
            (b"\xf5\x80\x80\x80", "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}"),
            (b"\xe4\xb8A", "\u{FFFD}A"),
            (b"\xed\xa0A", "\u{FFFD}A"),
            (b"\xe0\x80A", "\u{FFFD}\u{FFFD}A"),
            (b"\xf0\x9fA", "\u{FFFD}A"),
            (b"\xf4\x90\x80\x80", "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}"),
            (b"\xf0\x9f\x98\x80", "\u{1F600}"),
            (b"\xc3\xa9", "\u{e9}"),
            (b"\x80", "\u{FFFD}"),
            (b"\xff", "\u{FFFD}"),
            (b"\xe4\xb8", "\u{FFFD}"),
            (b"\xf0\x9f\x98", "\u{FFFD}"),
            (b"\xf0\x9f", "\u{FFFD}"),
            (b"\xe0\x80", "\u{FFFD}\u{FFFD}"),
            (b"\xed\xa0", "\u{FFFD}"),
        ];
        for (bytes, java) in cases {
            let framed = [b"<".as_slice(), bytes, b">"].concat();
            assert_eq!(string_from_utf8(&framed), format!("<{java}>"), "{bytes:x?}");
        }
    }

    /// Also checked against files read through Java's decoder: a sequence the
    /// file ends inside is one U+FFFD, except one that can start no
    /// sequence at all.
    #[test]
    fn a_sequence_cut_off_by_the_end_is_one_replacement() {
        for cut in [
            &b"\xe4\xb8"[..],
            b"\xf0\x9f\x98",
            b"\xf0\x9f",
            b"\xf0",
            b"\xc3",
            b"\xed\xa0",
        ] {
            assert_eq!(
                string_from_utf8(&[b"a", cut].concat()),
                "a\u{FFFD}",
                "{cut:x?}"
            );
        }
        assert_eq!(string_from_utf8(b"a\xe0\x80"), "a\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn well_formed_text_and_the_text_around_a_bad_byte_come_back_whole() {
        let text = "Plain words, \u{622a}\u{56fe}, caf\u{e9} and \u{1F642}";
        assert_eq!(string_from_utf8(text.as_bytes()), text);
        let mixed = [text.as_bytes(), b"\xed\xa0\x80", text.as_bytes()].concat();
        assert_eq!(string_from_utf8(&mixed), format!("{text}\u{FFFD}{text}"));
        assert_eq!(string_from_utf8(b""), "");
    }
}
