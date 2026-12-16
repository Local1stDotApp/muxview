//! JSON, as the agents' logs and settings hold it and as the clients are
//! sent it.
//!
//! The reader is the core's own for one reason: a CLI can cut a string
//! between the two halves of an emoji, and its log then holds `"\ud83d"`
//! alone. serde_json refuses such a line; here the half reads as U+FFFD and
//! the rest of the line is kept.

use crate::prelude::*;
use std::fmt::{self, Display, Formatter, Write};

/// A JSON value. `to_string()` writes it as compact JSON.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(JsonObject),
}

/// An object's members, in the order the text has them.
pub type JsonObject = IndexMap<String, Json>;

/// How deep objects and arrays may nest. Reading one calls itself, and Rust
/// cannot catch a stack overflow, so the reader stops here first. No real log
/// nests anywhere near this deep.
pub(crate) const MAX_DEPTH: usize = 512;

impl Json {
    /// The first value in `text`, `Null` when the text is blank. What follows
    /// it is not read; [`Json::parse_whole`] refuses it.
    pub fn parse(text: &str) -> Result<Json> {
        Parser::new(text).value()
    }

    /// The one value `text` is, with nothing after it.
    pub fn parse_whole(text: &str) -> Result<Json> {
        let mut parser = Parser::new(text);
        let value = parser.value()?;
        parser.skip_space();
        if parser.at < text.len() {
            return Err(parser.error("more after the value"));
        }
        Ok(value)
    }

    /// An object's member; `None` for a missing one and for any other value.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?.get(key)
    }

    pub fn as_object(&self) -> Option<&JsonObject> {
        match self {
            Json::Object(members) => Some(members),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        *self == Json::Null
    }

    pub fn into_object(self) -> Option<JsonObject> {
        match self {
            Json::Object(members) => Some(members),
            _ => None,
        }
    }

    pub fn into_array(self) -> Option<Vec<Json>> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn into_string(self) -> Option<String> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    /// A string's value, or a number or boolean as text; empty for the rest.
    /// For a field people may write either way, such as `"port": "22"`.
    pub fn text(&self) -> String {
        match self {
            Json::String(value) => value.clone(),
            Json::Number(_) | Json::Bool(_) => self.to_string(),
            _ => String::new(),
        }
    }

    /// A number without its fraction, or the one a string spells.
    pub fn to_i64(&self) -> Option<i64> {
        match self {
            Json::Number(value) => Some(*value as i64),
            Json::String(value) => value.parse().ok(),
            _ => None,
        }
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Json {
        Json::Bool(value)
    }
}

impl From<f64> for Json {
    fn from(value: f64) -> Json {
        Json::Number(value)
    }
}

impl From<i32> for Json {
    fn from(value: i32) -> Json {
        Json::Number(value.into())
    }
}

/// Exact up to 2^53, far past any count, size or time the core sends.
impl From<i64> for Json {
    fn from(value: i64) -> Json {
        Json::Number(value as f64)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Json {
        Json::Number(value as f64)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Json {
        Json::String(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Json {
        Json::String(value)
    }
}

impl From<&String> for Json {
    fn from(value: &String) -> Json {
        Json::String(value.clone())
    }
}

impl From<JsonObject> for Json {
    fn from(members: JsonObject) -> Json {
        Json::Object(members)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(items: Vec<T>) -> Json {
        Json::Array(items.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Json> + Clone> From<&[T]> for Json {
    fn from(items: &[T]) -> Json {
        Json::Array(items.iter().cloned().map(Into::into).collect())
    }
}

/// `None` is `null`.
impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Json {
        value.map_or(Json::Null, Into::into)
    }
}

impl Display for Json {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Json::Null => out.write_str("null"),
            Json::Bool(value) => write!(out, "{value}"),
            Json::Number(value) => write_number(*value, out),
            Json::String(value) => write_quoted(value, out),
            Json::Array(items) => {
                out.write_char('[')?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.write_char(',')?;
                    }
                    item.fmt(out)?;
                }
                out.write_char(']')
            }
            Json::Object(members) => {
                out.write_char('{')?;
                for (index, (key, value)) in members.iter().enumerate() {
                    if index > 0 {
                        out.write_char(',')?;
                    }
                    write_quoted(key, out)?;
                    out.write_char(':')?;
                    value.fmt(out)?;
                }
                out.write_char('}')
            }
        }
    }
}

/// A number as JavaScript writes it, so a tool's input reads as its CLI
/// prints it: `12`, `1.5`, `0.00001`, `1e-7`, `1e+21`.
fn write_number(value: f64, out: &mut Formatter<'_>) -> fmt::Result {
    if !value.is_finite() {
        out.write_str("null")
    } else if value == 0.0 {
        out.write_char('0')
    } else if (1e-6..1e21).contains(&value.abs()) {
        write!(out, "{value}")
    } else if value.abs() < 1.0 {
        write!(out, "{value:e}")
    } else {
        out.write_str(&format!("{value:e}").replacen('e', "e+", 1))
    }
}

fn write_quoted(text: &str, out: &mut Formatter<'_>) -> fmt::Result {
    out.write_char('"')?;
    let mut written = 0;
    for (at, byte) in text.bytes().enumerate() {
        if byte >= 0x20 && byte != b'"' && byte != b'\\' {
            continue;
        }
        out.write_str(&text[written..at])?;
        written = at + 1;
        match byte {
            b'"' => out.write_str("\\\"")?,
            b'\\' => out.write_str("\\\\")?,
            b'\n' => out.write_str("\\n")?,
            b'\r' => out.write_str("\\r")?,
            b'\t' => out.write_str("\\t")?,
            _ => write!(out, "\\u{byte:04x}")?,
        }
    }
    out.write_str(&text[written..])?;
    out.write_char('"')
}

struct Parser<'a> {
    text: &'a str,
    /// The byte to read next, always at a character's start.
    at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Parser<'a> {
        Parser {
            text,
            at: 0,
            depth: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn error(&self, what: &str) -> AgentError {
        AgentError::other(format!("JSON: {what} at byte {}", self.at))
    }

    fn skip_space(&mut self) {
        // The logs are written without spaces: the next byte is seldom one.
        let next = self.text.as_bytes().get(self.at);
        if !next.is_some_and(u8::is_ascii_graphic) {
            self.at = self.text.len() - self.rest().trim_start().len();
        }
    }

    fn takes(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    /// Reads `token`, after any space.
    fn expect(&mut self, token: &str) -> Result<()> {
        self.skip_space();
        if self.takes(token) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {token}")))
        }
    }

    fn value(&mut self) -> Result<Json> {
        self.skip_space();
        let Some(&first) = self.rest().as_bytes().first() else {
            return Ok(Json::Null);
        };
        match first {
            b'{' => self.nested(Self::object),
            b'[' => self.nested(Self::array),
            b'"' => self.string().map(Json::String),
            b't' => self.expect("true").map(|()| Json::Bool(true)),
            b'f' => self.expect("false").map(|()| Json::Bool(false)),
            b'n' => self.expect("null").map(|()| Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(self.error("no value")),
        }
    }

    fn nested(&mut self, read: fn(&mut Self) -> Result<Json>) -> Result<Json> {
        if self.depth == MAX_DEPTH {
            return Err(self.error("nested too deep"));
        }
        self.depth += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    fn object(&mut self) -> Result<Json> {
        self.expect("{")?;
        let mut members = JsonObject::new();
        self.skip_space();
        if self.takes("}") {
            return Ok(Json::Object(members));
        }
        loop {
            let key = self.string()?;
            self.expect(":")?;
            let value = self.value()?;
            members.insert(key, value);
            self.skip_space();
            if self.takes("}") {
                return Ok(Json::Object(members));
            }
            self.expect(",")?;
        }
    }

    fn array(&mut self) -> Result<Json> {
        self.expect("[")?;
        let mut items = Vec::new();
        self.skip_space();
        if self.takes("]") {
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_space();
            if self.takes("]") {
                return Ok(Json::Array(items));
            }
            self.expect(",")?;
        }
    }

    fn string(&mut self) -> Result<String> {
        self.expect("\"")?;
        let mut out = String::new();
        loop {
            let rest = self.rest();
            let Some(run) = memchr::memchr2(b'"', b'\\', rest.as_bytes()) else {
                return Err(self.error("unterminated string"));
            };
            out.push_str(&rest[..run]);
            self.at += run + 1;
            if rest.as_bytes()[run] == b'"' {
                return Ok(out);
            }
            let Some(escaped) = self.rest().chars().next() else {
                return Err(self.error("unterminated escape"));
            };
            self.at += escaped.len_utf8();
            out.push(match escaped {
                'b' => '\u{8}',
                'f' => '\u{C}',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'u' => self.unicode_escape()?,
                // `"`, `\` and `/`; anything else stands for itself too.
                _ => escaped,
            });
        }
    }

    /// What follows `\u`. The first half of a surrogate pair takes the second
    /// from the escape right after it; a half alone is U+FFFD.
    fn unicode_escape(&mut self) -> Result<char> {
        let unit = self.hex_unit()?;
        let after = self.at;
        if (0xD800..0xDC00).contains(&unit) && self.takes("\\u") {
            let low = self.hex_unit().unwrap_or_default();
            if let Some(Ok(pair)) = char::decode_utf16([unit, low]).next() {
                return Ok(pair);
            }
            self.at = after;
        }
        Ok(char::from_u32(unit.into()).unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    fn hex_unit(&mut self) -> Result<u16> {
        let digits = self.rest().get(..4);
        let Some(unit) = digits.and_then(hex_unit) else {
            return Err(self.error("no four hex digits"));
        };
        self.at += 4;
        Ok(unit)
    }

    fn number(&mut self) -> Result<Json> {
        let rest = self.rest();
        let length = rest
            .bytes()
            .position(|byte| !matches!(byte, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'))
            .unwrap_or(rest.len());
        let Ok(value) = rest[..length].parse() else {
            return Err(self.error("no number"));
        };
        self.at += length;
        Ok(Json::Number(value))
    }
}

/// The UTF-16 unit a `\u` escape's four hex digits name.
pub(crate) fn hex_unit(digits: &str) -> Option<u16> {
    let hex = digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    hex.then(|| u16::from_str_radix(digits, 16).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Json {
        Json::parse_whole(text).unwrap()
    }

    #[test]
    fn values_read_in_order() {
        let value = read(r#" {"b": [1, 2.5, -3e2], "a": "x", "t": true, "n": null} "#);
        let keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["b", "a", "t", "n"]);
        let list = value.get("b").and_then(Json::as_array).unwrap();
        assert_eq!(list[2], Json::Number(-300.0));
        assert_eq!(value.get("a").and_then(Json::as_str), Some("x"));
        assert_eq!(value.get("t").and_then(Json::as_bool), Some(true));
        assert!(value.get("n").is_some_and(Json::is_null));
        assert_eq!(value.get("missing"), None);
        assert_eq!(list[0].get("a"), None);
    }

    #[test]
    fn a_key_given_twice_keeps_its_place_and_its_last_value() {
        assert_eq!(
            read(r#"{"a": 1, "b": 2, "a": 3}"#).to_string(),
            r#"{"a":3,"b":2}"#
        );
    }

    #[test]
    fn parse_reads_the_first_value_and_parse_whole_the_only_one() {
        assert_eq!(Json::parse("1 2").unwrap(), Json::Number(1.0));
        assert!(Json::parse_whole("1 2").is_err());
        assert_eq!(Json::parse("").unwrap(), Json::Null);
        // A file edited by hand may hold a no-break space.
        assert_eq!(read("\u{A0}[]\u{3000}"), Json::Array(vec![]));
    }

    #[test]
    fn broken_text_is_refused() {
        for text in [
            "{",
            "[1,]",
            "\"abc",
            "\"\\",
            "-",
            "1e",
            "{\"a\"}",
            "{\"a\":}",
            "tru",
            "\"\\u12\"",
            "\"\\u+123\"",
            "\u{663}",
            "é",
        ] {
            assert!(Json::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn strings_read_their_escapes() {
        assert_eq!(
            read(r#""a\"b\\c\/d\n\t\u00e9\ud83d\ude00\q""#).text(),
            "a\"b\\c/d\n\té\u{1F600}q"
        );
        // Half an emoji, where a CLI cut a string: serde_json refuses the line.
        assert_eq!(read(r#""\ud83dx""#).text(), "\u{FFFD}x");
        assert_eq!(read(r#""\ud83d\u0041""#).text(), "\u{FFFD}A");
        assert_eq!(read(r#""\ud83d\n""#).text(), "\u{FFFD}\n");
        assert_eq!(read(r#""\ude00""#).text(), "\u{FFFD}");
    }

    #[test]
    fn numbers_read_as_javascript_writes_them() {
        for (value, text) in [
            (12.0, "12"),
            (-0.0, "0"),
            (1.5, "1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e-5, "0.00001"),
            (1.5e-7, "1.5e-7"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (-2.5e30, "-2.5e+30"),
            (f64::NAN, "null"),
        ] {
            assert_eq!(Json::Number(value).to_string(), text);
        }
    }

    #[test]
    fn fields_written_either_way_read_the_same() {
        assert_eq!(Json::Number(22.0).text(), "22");
        assert_eq!(Json::Bool(true).text(), "true");
        assert_eq!(Json::Null.text(), "");
        assert_eq!(Json::Number(-2.9).to_i64(), Some(-2));
        assert_eq!(Json::from("42").to_i64(), Some(42));
        assert_eq!(Json::from("x").to_i64(), None);
    }

    #[test]
    fn values_write_as_compact_json() {
        let value = Json::from(JsonObject::from_iter([
            ("text".to_string(), Json::from("a\"\\\n\r\t\u{1}é")),
            ("whole".to_string(), 3.into()),
            ("list".to_string(), vec![None, Some(false)].into()),
        ]));
        assert_eq!(
            value.to_string(),
            r#"{"text":"a\"\\\n\r\t\u0001é","whole":3,"list":[null,false]}"#
        );
        assert_eq!(read(&value.to_string()), value);
    }

    #[test]
    fn nesting_stops_before_the_stack_runs_out() {
        let nested = |depth| "[".repeat(depth) + &"]".repeat(depth);
        assert!(Json::parse(&nested(MAX_DEPTH)).is_ok());
        assert!(Json::parse(&nested(MAX_DEPTH + 1)).is_err());
        assert!(Json::parse(&"[".repeat(100_000)).is_err());
    }
}
