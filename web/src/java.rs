//! Java's string behaviour where sshj and Ktor rely on it and Kotlin's `kt`
//! helpers in the core differ: Java's `trim`, `split` and `parseInt`.

use muxview_core::kt;

/// `String.trim()` in Java: every char up to U+0020 goes from both ends,
/// which is not Kotlin's `trim()`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

/// Java's `\s`: space, tab, line feed, vertical tab, form feed, return.
pub fn is_regex_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

/// `text.split("\\s+", limit)` with a positive limit: at most `limit` parts,
/// the last holding the rest as it is.
pub fn split_whitespace(text: &str, limit: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while parts.len() + 1 < limit {
        let Some(start) = rest.find(is_regex_space) else {
            break;
        };
        let after = rest[start..]
            .find(|c: char| !is_regex_space(c))
            .map_or(rest.len(), |offset| start + offset);
        parts.push(&rest[..start]);
        rest = &rest[after..];
    }
    parts.push(rest);
    parts
}

/// `text.split(separator)` with Java's default limit: trailing empty parts
/// are dropped, a leading one is kept.
pub fn split(text: &str, separator: char) -> Vec<&str> {
    let mut parts: Vec<&str> = text.split(separator).collect();
    while parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    if parts == [""] && !text.is_empty() {
        parts.clear();
    }
    parts
}

/// `Integer.parseInt(text)`: an optional sign, then digits of any script.
pub fn parse_int(text: &str) -> Option<i32> {
    kt::to_int_or_null(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_as_java_splits() {
        assert_eq!(split_whitespace("a  b\tc d e", 4), ["a", "b", "c", "d e"]);
        assert_eq!(split_whitespace("a b", 4), ["a", "b"]);
        assert_eq!(split_whitespace("", 4), [""]);
        assert_eq!(split("|1|salt|hash", '|'), ["", "1", "salt", "hash"]);
        assert_eq!(split("|1|salt|", '|'), ["", "1", "salt"]);
        assert_eq!(split("a,b,", ','), ["a", "b"]);
        assert_eq!(split(",,", ','), Vec::<&str>::new());
    }
}
