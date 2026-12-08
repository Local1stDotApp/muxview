// Port of json/Json.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: F

use crate::prelude::*;
use std::collections::BTreeMap;

/// A JSON value, as [`Json::parse`] reads it. Kotlin's sealed `JsonVal`:
/// each variant holds its one value directly, so `JsonVal.Str(value)` is
/// `JsonVal::Str(value)` and `(x as? JsonVal.Obj)?.map` is `x.as_obj()`.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonVal {
    Obj(IndexMap<String, JsonVal>),
    Arr(Vec<JsonVal>),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
}

/// The members of a `JsonVal.Obj`, in the order the text has them: the type
/// a Kotlin parameter of type `JsonVal.Obj` takes.
pub type JsonValObj = IndexMap<String, JsonVal>;

static NO_MEMBERS: LazyLock<JsonValObj> = LazyLock::new(IndexMap::new);

impl JsonVal {
    /// `obj()`: the object's members, or none for any other value.
    pub fn obj(&self) -> &JsonValObj {
        match self {
            JsonVal::Obj(map) => map,
            _ => &NO_MEMBERS,
        }
    }

    /// `arr()`: the array's items, or none for any other value.
    pub fn arr(&self) -> &[JsonVal] {
        match self {
            JsonVal::Arr(items) => items,
            _ => &[],
        }
    }

    /// `str()`: a string's value, a number or boolean as text, else "".
    pub fn str(&self) -> String {
        self.str_or("")
    }

    /// `str(default)`: a string's value, a number ("12", "1.5") or boolean
    /// as text, else `default`.
    pub fn str_or(&self, default: &str) -> String {
        match self {
            JsonVal::Str(value) => value.clone(),
            JsonVal::Num(value) => Json::number(*value),
            JsonVal::Bool(value) => value.to_string(),
            _ => default.to_string(),
        }
    }

    /// `long()`: a number (truncated) or a string of digits, else 0.
    pub fn long(&self) -> i64 {
        self.long_or(0)
    }

    /// `long(default)`.
    pub fn long_or(&self, default: i64) -> i64 {
        match self {
            // Kotlin's Double.toLong(): toward zero, saturating, NaN → 0, as `as`.
            JsonVal::Num(value) => *value as i64,
            JsonVal::Str(value) => kt::to_long_or_null(value).unwrap_or(default),
            _ => default,
        }
    }

    /// `bool()`: a boolean's value, else false.
    pub fn bool(&self) -> bool {
        self.bool_or(false)
    }

    /// `bool(default)`.
    pub fn bool_or(&self, default: bool) -> bool {
        match self {
            JsonVal::Bool(value) => *value,
            _ => default,
        }
    }

    /// `this[key]`: an object's member; null for a missing one or any other
    /// value.
    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(map) => map.get(key),
            _ => None,
        }
    }

    /// `as? JsonVal.Obj`, its map.
    pub fn as_obj(&self) -> Option<&JsonValObj> {
        match self {
            JsonVal::Obj(map) => Some(map),
            _ => None,
        }
    }

    /// `as? JsonVal.Arr`, its items.
    pub fn as_arr(&self) -> Option<&Vec<JsonVal>> {
        match self {
            JsonVal::Arr(items) => Some(items),
            _ => None,
        }
    }

    /// `(x as? JsonVal.Str)?.value`: only a string; unlike [`JsonVal::str`]
    /// it gives no text for a number or boolean.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(value) => Some(value),
            _ => None,
        }
    }

    /// `(x as? JsonVal.Num)?.value`.
    pub fn as_num(&self) -> Option<f64> {
        match self {
            JsonVal::Num(value) => Some(*value),
            _ => None,
        }
    }

    /// `(x as? JsonVal.Bool)?.value`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// `x is JsonVal.Null`.
    pub fn is_null(&self) -> bool {
        matches!(self, JsonVal::Null)
    }

    /// `as? JsonVal.Obj`, taking the map.
    pub fn into_obj(self) -> Option<JsonValObj> {
        match self {
            JsonVal::Obj(map) => Some(map),
            _ => None,
        }
    }

    /// `as? JsonVal.Arr`, taking the items.
    pub fn into_arr(self) -> Option<Vec<JsonVal>> {
        match self {
            JsonVal::Arr(items) => Some(items),
            _ => None,
        }
    }

    /// `(x as? JsonVal.Str)?.value`, taking the string.
    pub fn into_str(self) -> Option<String> {
        match self {
            JsonVal::Str(value) => Some(value),
            _ => None,
        }
    }
}

impl From<&str> for JsonVal {
    fn from(value: &str) -> Self {
        JsonVal::Str(value.to_string())
    }
}

impl From<String> for JsonVal {
    fn from(value: String) -> Self {
        JsonVal::Str(value)
    }
}

impl From<bool> for JsonVal {
    fn from(value: bool) -> Self {
        JsonVal::Bool(value)
    }
}

impl From<f64> for JsonVal {
    fn from(value: f64) -> Self {
        JsonVal::Num(value)
    }
}

impl From<i32> for JsonVal {
    fn from(value: i32) -> Self {
        JsonVal::Num(value as f64)
    }
}

impl From<i64> for JsonVal {
    fn from(value: i64) -> Self {
        JsonVal::Num(value as f64)
    }
}

impl From<Vec<JsonVal>> for JsonVal {
    fn from(items: Vec<JsonVal>) -> Self {
        JsonVal::Arr(items)
    }
}

impl From<JsonValObj> for JsonVal {
    fn from(map: JsonValObj) -> Self {
        JsonVal::Obj(map)
    }
}

/// A value [`Json::stringify`] can write: Kotlin's `stringify(value: Any?)`
/// takes JSON values, strings, numbers, booleans, null (`None`), maps and
/// lists of them.
pub trait ToJson {
    fn write_json(&self, out: &mut String);
}

impl ToJson for JsonVal {
    fn write_json(&self, out: &mut String) {
        match self {
            JsonVal::Obj(map) => map.write_json(out),
            JsonVal::Arr(items) => items.write_json(out),
            JsonVal::Str(value) => Json::quote_into(value, out),
            JsonVal::Num(value) => out.push_str(&Json::number(*value)),
            JsonVal::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            JsonVal::Null => out.push_str("null"),
        }
    }
}

impl ToJson for str {
    fn write_json(&self, out: &mut String) {
        Json::quote_into(self, out);
    }
}

impl ToJson for String {
    fn write_json(&self, out: &mut String) {
        Json::quote_into(self, out);
    }
}

impl ToJson for char {
    fn write_json(&self, out: &mut String) {
        Json::quote_into(self.encode_utf8(&mut [0; 4]), out);
    }
}

impl ToJson for bool {
    fn write_json(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }
}

macro_rules! integer_to_json {
    ($($t:ty),*) => {
        $(impl ToJson for $t {
            fn write_json(&self, out: &mut String) {
                out.push_str(&self.to_string());
            }
        })*
    };
}

integer_to_json!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl ToJson for f64 {
    fn write_json(&self, out: &mut String) {
        out.push_str(&Json::number(*self));
    }
}

impl ToJson for f32 {
    fn write_json(&self, out: &mut String) {
        out.push_str(&Json::number(*self as f64));
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn write_json(&self, out: &mut String) {
        match self {
            Some(value) => value.write_json(out),
            None => out.push_str("null"),
        }
    }
}

impl<T: ToJson> ToJson for [T] {
    fn write_json(&self, out: &mut String) {
        out.push('[');
        for (k, item) in self.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            item.write_json(out);
        }
        out.push(']');
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn write_json(&self, out: &mut String) {
        self.as_slice().write_json(out);
    }
}

fn write_members<'a, K: AsRef<str> + 'a, V: ToJson + 'a>(
    members: impl Iterator<Item = (&'a K, &'a V)>,
    out: &mut String,
) {
    out.push('{');
    for (k, (key, value)) in members.enumerate() {
        if k > 0 {
            out.push(',');
        }
        Json::quote_into(key.as_ref(), out);
        out.push(':');
        value.write_json(out);
    }
    out.push('}');
}

impl<K: AsRef<str>, V: ToJson> ToJson for IndexMap<K, V> {
    fn write_json(&self, out: &mut String) {
        write_members(self.iter(), out);
    }
}

/// A sorted map, as Kotlin's `toSortedMap()` gives.
impl<K: AsRef<str>, V: ToJson> ToJson for BTreeMap<K, V> {
    fn write_json(&self, out: &mut String) {
        write_members(self.iter(), out);
    }
}

impl<K: AsRef<str>, V: ToJson, S> ToJson for HashMap<K, V, S> {
    fn write_json(&self, out: &mut String) {
        write_members(self.iter(), out);
    }
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn write_json(&self, out: &mut String) {
        (**self).write_json(out);
    }
}

impl<T: ToJson + ?Sized> ToJson for Box<T> {
    fn write_json(&self, out: &mut String) {
        (**self).write_json(out);
    }
}

impl<T: ToJson + ?Sized> ToJson for Arc<T> {
    fn write_json(&self, out: &mut String) {
        (**self).write_json(out);
    }
}

/// Small JSON object/array codec, Kotlin's `object Json`: its own reader and
/// writer, so every client reads a log the same way.
pub struct Json;

impl Json {
    /// How deep objects and arrays may nest. The Kotlin reader recurses until
    /// the JVM's stack runs out and its callers catch that; Rust cannot catch
    /// a stack overflow, so the reader stops here first. No real log nests
    /// anywhere near this deep.
    pub const MAX_DEPTH: usize = 512;

    /// `parse(text)`: the first JSON value in `text` (`Null` for blank text);
    /// what follows it is not read. Fails where the Kotlin reader throws.
    pub fn parse(text: &str) -> Result<JsonVal> {
        Parser::new(text).parse_value()
    }

    /// `parseWhole(text)`: like [`Json::parse`], but only a text that is one
    /// JSON value and nothing more.
    pub fn parse_whole(text: &str) -> Result<JsonVal> {
        Parser::new(text).parse_whole()
    }

    /// `obj(vararg pairs)`: one JSON object; a key given twice keeps its
    /// first place and its last value, as Kotlin's `toMap()` does.
    pub fn obj(pairs: &[(&str, &dyn ToJson)]) -> String {
        let mut map: IndexMap<&str, &dyn ToJson> = IndexMap::new();
        for (key, value) in pairs {
            map.insert(*key, *value);
        }
        Json::stringify(&map)
    }

    /// `stringify(value)`.
    pub fn stringify<T: ToJson + ?Sized>(value: &T) -> String {
        let mut out = String::new();
        value.write_json(&mut out);
        out
    }

    /// A number as Kotlin writes it: whole numbers without a fraction ("12"),
    /// others as `Double.toString()` ("1.5", "1.0E-5").
    fn number(value: f64) -> String {
        let whole = value as i64;
        if value == whole as f64 {
            whole.to_string()
        } else {
            kt::double_to_string(value)
        }
    }

    fn quote_into(text: &str, out: &mut String) {
        out.reserve(text.len() + 2);
        out.push('"');
        for ch in text.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
                _ => out.push(ch),
            }
        }
        out.push('"');
    }
}

/// The Kotlin parser, over the text's bytes: every token it looks for is
/// ASCII, so a byte offset always sits on a character boundary there.
struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    i: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Parser {
            src,
            bytes: src.as_bytes(),
            i: 0,
            depth: 0,
        }
    }

    /// The Kotlin message's position, a UTF-16 offset.
    fn at(&self) -> usize {
        kt::byte_to_utf16(self.src, self.i)
    }

    fn error(&self, message: String) -> AgentError {
        AgentError::Other(message)
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.src.get(i..)?.chars().next()
    }

    fn parse_whole(&mut self) -> Result<JsonVal> {
        let value = self.parse_value()?;
        self.skip();
        if self.i != self.bytes.len() {
            return Err(self.error(format!("JSON has more after the value at {}", self.at())));
        }
        Ok(value)
    }

    fn parse_value(&mut self) -> Result<JsonVal> {
        self.skip();
        let Some(&byte) = self.bytes.get(self.i) else {
            return Ok(JsonVal::Null);
        };
        match byte {
            b'{' => self.nested(Self::parse_obj),
            b'[' => self.nested(Self::parse_arr),
            b'"' => Ok(JsonVal::Str(self.parse_string()?)),
            b't' => {
                self.expect("true")?;
                Ok(JsonVal::Bool(true))
            }
            b'f' => {
                self.expect("false")?;
                Ok(JsonVal::Bool(false))
            }
            b'n' => {
                self.expect("null")?;
                Ok(JsonVal::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => {
                let ch = self.char_at(self.i).unwrap_or('\u{FFFD}');
                Err(self.error(format!("JSON unexpected '{ch}' at {}", self.at())))
            }
        }
    }

    fn nested(&mut self, parse: fn(&mut Self) -> Result<JsonVal>) -> Result<JsonVal> {
        if self.depth >= Json::MAX_DEPTH {
            return Err(self.error(format!("JSON nests too deep at {}", self.at())));
        }
        self.depth += 1;
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn parse_obj(&mut self) -> Result<JsonVal> {
        self.expect("{")?;
        let mut map = IndexMap::new();
        self.skip();
        if self.peek(b'}') {
            self.i += 1;
            return Ok(JsonVal::Obj(map));
        }
        loop {
            self.skip();
            let key = self.parse_string()?;
            self.skip();
            self.expect(":")?;
            self.skip();
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip();
            if self.peek(b'}') {
                self.i += 1;
                return Ok(JsonVal::Obj(map));
            }
            self.expect(",")?;
        }
    }

    fn parse_arr(&mut self) -> Result<JsonVal> {
        self.expect("[")?;
        let mut items = Vec::new();
        self.skip();
        if self.peek(b']') {
            self.i += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip();
            if self.peek(b']') {
                self.i += 1;
                return Ok(JsonVal::Arr(items));
            }
            self.expect(",")?;
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        self.expect("\"")?;
        let mut out = String::new();
        while self.i < self.bytes.len() {
            let run = self.bytes[self.i..]
                .iter()
                .position(|&b| b == b'"' || b == b'\\')
                .map_or(self.bytes.len(), |n| self.i + n);
            out.push_str(&self.src[self.i..run]);
            self.i = run;
            let Some(&byte) = self.bytes.get(self.i) else {
                break;
            };
            self.i += 1;
            if byte == b'"' {
                return Ok(out);
            }
            let Some(escape) = self.char_at(self.i) else {
                return Err(self.error("unterminated escape".into()));
            };
            self.i += escape.len_utf8();
            match escape {
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{C}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let unit = self.hex_unit()?;
                    out.push(self.scalar(unit));
                }
                // '"', '\\', '/' and any other escaped character stand for themselves.
                _ => out.push(escape),
            }
        }
        Err(self.error("unterminated string".into()))
    }

    /// The four characters after `\u` as Kotlin reads them: `toInt(16)`
    /// (which takes a sign), then `toChar()`, which keeps the low 16 bits.
    fn hex_unit(&mut self) -> Result<u16> {
        let rest = &self.src[self.i..];
        let end = rest.char_indices().nth(4).map_or(rest.len(), |(at, _)| at);
        let hex = &rest[..end];
        if hex.chars().count() < 4 {
            return Err(self.error(format!("JSON escape cut short at {}", self.at())));
        }
        let value = kt::to_int_radix_or_null(hex, 16)
            .ok_or_else(|| self.error(format!("For input string: \"{hex}\"")))?;
        self.i += end;
        Ok(value as u16)
    }

    /// One UTF-16 unit as a character: a high surrogate takes the low one of
    /// a `\u` escape right after it. A lone surrogate, which a Kotlin string
    /// keeps but a Rust one cannot hold, becomes U+FFFD.
    fn scalar(&mut self, unit: u16) -> char {
        if (0xD800..0xDC00).contains(&unit) && self.src[self.i..].starts_with("\\u") {
            let saved = self.i;
            self.i += 2;
            match self.hex_unit() {
                Ok(low) if (0xDC00..0xE000).contains(&low) => {
                    let code = 0x10000 + ((unit as u32 - 0xD800) << 10) + (low as u32 - 0xDC00);
                    return char::from_u32(code).unwrap_or('\u{FFFD}');
                }
                _ => self.i = saved,
            }
        }
        char::from_u32(unit as u32).unwrap_or('\u{FFFD}')
    }

    fn parse_number(&mut self) -> Result<JsonVal> {
        let start = self.i;
        if self.peek(b'-') {
            self.i += 1;
        }
        self.digits();
        if self.peek(b'.') {
            self.i += 1;
            self.digits();
        }
        if self.peek(b'e') || self.peek(b'E') {
            self.i += 1;
            if self.peek(b'+') || self.peek(b'-') {
                self.i += 1;
            }
            self.digits();
        }
        let text = &self.src[start..self.i];
        // Kotlin's `toDouble()` reads only ASCII digits, though `isDigit()`
        // let other scripts' digits into the number: those fail here too.
        if !text.is_ascii() {
            return Err(self.error(format!("For input string: \"{text}\"")));
        }
        text.parse::<f64>()
            .map(JsonVal::Num)
            .map_err(|_| self.error(format!("For input string: \"{text}\"")))
    }

    /// Kotlin's `while (src[i].isDigit()) i++`: digits of any script.
    fn digits(&mut self) {
        while let Some(ch) = self.char_at(self.i) {
            if !kt::is_digit(ch) {
                break;
            }
            self.i += ch.len_utf8();
        }
    }

    fn skip(&mut self) {
        while let Some(&byte) = self.bytes.get(self.i) {
            if byte < 0x80 {
                if !kt::is_whitespace(byte as char) {
                    return;
                }
                self.i += 1;
            } else {
                match self.char_at(self.i) {
                    Some(ch) if kt::is_whitespace(ch) => self.i += ch.len_utf8(),
                    _ => return,
                }
            }
        }
    }

    fn peek(&self, byte: u8) -> bool {
        self.bytes.get(self.i) == Some(&byte)
    }

    fn expect(&mut self, token: &str) -> Result<()> {
        self.skip();
        if !self.src[self.i..].starts_with(token) {
            return Err(self.error(format!("expected {token} at {}", self.at())));
        }
        self.i += token.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_values_in_order() {
        let value =
            Json::parse(r#" {"b": [1, 2.5, -3e2], "a": "x", "t": true, "n": null} "#).unwrap();
        let keys = value.obj().keys().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(keys, vec!["b", "a", "t", "n"]);
        assert_eq!(value.get("b").unwrap().arr()[2], JsonVal::Num(-300.0));
        assert_eq!(value.get("a").unwrap().str(), "x");
        assert!(value.get("t").unwrap().bool());
        assert!(value.get("n").unwrap().is_null());
        assert_eq!(value.get("missing"), None);
    }

    #[test]
    fn reads_what_kotlin_reads() {
        assert_eq!(Json::parse("").unwrap(), JsonVal::Null);
        assert_eq!(Json::parse("1 2").unwrap(), JsonVal::Num(1.0));
        assert!(Json::parse_whole("1 2").is_err());
        assert_eq!(
            Json::parse_whole("\u{A0}[]\u{3000}").unwrap(),
            JsonVal::Arr(vec![])
        );
        assert!(Json::parse("{").is_err());
        assert!(Json::parse("[1,]").is_err());
        assert!(Json::parse("\"abc").is_err());
        assert!(Json::parse("-").is_err());
        assert!(Json::parse("1\u{663}").is_err());
        let duplicate = Json::parse(r#"{"a": 1, "b": 2, "a": 3}"#).unwrap();
        assert_eq!(duplicate.obj().keys().collect::<Vec<_>>(), vec!["a", "b"]);
        assert_eq!(duplicate.get("a"), Some(&JsonVal::Num(3.0)));
    }

    #[test]
    fn unescapes_strings() {
        let text = Json::parse(r#""a\"b\\c\/d\n\t\u00e9\ud83d\ude00\q""#).unwrap();
        assert_eq!(text.str(), "a\"b\\c/d\n\té\u{1F600}q");
        assert_eq!(Json::parse(r#""\ud83dx""#).unwrap().str(), "\u{FFFD}x");
        assert!(Json::parse(r#""\u12""#).is_err());
    }

    #[test]
    fn values_read_as_kotlin_reads_them() {
        assert_eq!(JsonVal::Num(12.0).str(), "12");
        assert_eq!(JsonVal::Num(1.5).str(), "1.5");
        assert_eq!(JsonVal::Num(1e-5).str(), "1.0E-5");
        assert_eq!(JsonVal::Bool(true).str(), "true");
        assert_eq!(JsonVal::Null.str_or("none"), "none");
        assert_eq!(JsonVal::Num(-2.9).long(), -2);
        assert_eq!(JsonVal::Str("42".into()).long(), 42);
        assert_eq!(JsonVal::Str("x".into()).long_or(7), 7);
        assert_eq!(JsonVal::Num(f64::NAN).long(), 0);
    }

    #[test]
    fn writes_as_kotlin_writes() {
        let mut map: IndexMap<String, JsonVal> = IndexMap::new();
        map.insert("text".into(), "a\"\\\n\r\t\u{1}é".into());
        map.insert("whole".into(), JsonVal::Num(3.0));
        map.insert("half".into(), JsonVal::Num(0.5));
        map.insert(
            "list".into(),
            JsonVal::Arr(vec![JsonVal::Null, JsonVal::Bool(false)]),
        );
        assert_eq!(
            Json::stringify(&JsonVal::Obj(map)),
            r#"{"text":"a\"\\\n\r\t\u0001é","whole":3,"half":0.5,"list":[null,false]}"#
        );
        let none: Option<&str> = None;
        assert_eq!(
            Json::obj(&[
                ("a", &1),
                ("b", &"x"),
                ("a", &2.5),
                ("c", &none),
                ("d", &vec![1i64, 2])
            ]),
            r#"{"a":2.5,"b":"x","c":null,"d":[1,2]}"#
        );
        assert_eq!(Json::stringify(&1e21), "1.0E21");
        assert_eq!(Json::stringify(&i64::MAX), "9223372036854775807");
    }

    #[test]
    fn stops_before_the_stack_runs_out() {
        let deep = "[".repeat(Json::MAX_DEPTH) + &"]".repeat(Json::MAX_DEPTH);
        assert!(Json::parse(&deep).is_ok());
        let deeper = "[".repeat(100_000);
        assert!(Json::parse(&deeper).is_err());
    }
}
