// Port of agent/AgentSettings.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;
use std::cmp::Ordering;

/// What the Setup tab shows from Claude Code's `settings.json`, and the
/// single-key changes its pickers and switches make.
///
/// Kotlin's secondary constructor that reads the fields from the file's bytes
/// is [`AgentClaudeSettings::from_settings`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentClaudeSettings {
    /// `model` as written; `None` when the file leaves it to Claude Code.
    pub model: Option<String>,
    /// `permissions.defaultMode` as written.
    pub permission_mode: Option<String>,
    /// `enabledPlugins`: `"name@marketplace": true | false`.
    pub enabled_plugins: IndexMap<String, bool>,
}

impl AgentClaudeSettings {
    /// Models the picker offers. The raw values are Claude Code's aliases.
    pub const KNOWN_MODELS: &[&str] = &["opus", "sonnet", "haiku", "fable", "opusplan"];

    /// Reads the fields. An empty file is an empty settings object.
    pub fn from_settings(settings: &[u8]) -> Result<Self> {
        Ok(Self::from_root(&AgentSettingsJson::read(settings)?))
    }

    fn from_root(root: &IndexMap<String, AgentSettingsJsonValue>) -> Self {
        let mut enabled_plugins = IndexMap::new();
        if let Some(plugins) = root
            .get("enabledPlugins")
            .and_then(AgentSettingsJsonValue::as_obj)
        {
            for (key, value) in plugins {
                if let Some(on) = AgentSettingsJson::bool(value) {
                    enabled_plugins.insert(key.clone(), on);
                }
            }
        }
        AgentClaudeSettings {
            model: root
                .get("model")
                .and_then(AgentSettingsJsonValue::as_str)
                .filter(|model| !model.is_empty())
                .map(str::to_string),
            permission_mode: root
                .get("permissions")
                .and_then(AgentSettingsJsonValue::as_obj)
                .and_then(|permissions| permissions.get("defaultMode"))
                .and_then(AgentSettingsJsonValue::as_str)
                .map(str::to_string),
            enabled_plugins,
        }
    }

    /// The row that stands for the file's model: "default" is the same as none.
    pub fn selected_model(&self) -> Option<&str> {
        match self.model.as_deref() {
            Some("default") => None,
            other => other,
        }
    }

    /// The rows to offer: not set, the known aliases, and the file's own value
    /// when it is another.
    pub fn offered_models(&self) -> Vec<Option<String>> {
        let mut known: Vec<Option<String>> = std::iter::once(None)
            .chain(
                Self::KNOWN_MODELS
                    .iter()
                    .map(|model| Some(model.to_string())),
            )
            .collect();
        if let Some(selected) = self.selected_model() {
            if !Self::KNOWN_MODELS.contains(&selected) {
                known.push(Some(selected.to_string()));
            }
        }
        known
    }

    /// Sets or clears `model`, keeping the rest of the file.
    pub fn applying(model: Option<&str>, settings: &[u8]) -> Result<Vec<u8>> {
        let mut root = AgentSettingsJson::read(settings)?;
        match model.filter(|model| !model.is_empty()) {
            Some(model) => {
                root.insert(
                    "model".to_string(),
                    AgentSettingsJsonValue::Str(model.to_string()),
                );
            }
            None => {
                root.shift_remove("model");
            }
        }
        Ok(AgentSettingsJson::data(&root))
    }

    /// Turns one plugin on or off, keeping the rest of the file.
    pub fn applying_plugin(key: &str, enabled: bool, settings: &[u8]) -> Result<Vec<u8>> {
        let mut root = AgentSettingsJson::read(settings)?;
        let mut plugins = root
            .get("enabledPlugins")
            .and_then(AgentSettingsJsonValue::as_obj)
            .cloned()
            .unwrap_or_default();
        plugins.insert(key.to_string(), AgentSettingsJsonValue::Bool(enabled));
        root.insert(
            "enabledPlugins".to_string(),
            AgentSettingsJsonValue::Obj(plugins),
        );
        Ok(AgentSettingsJson::data(&root))
    }
}

/// Plugins Claude Code installed, from `plugins/installed_plugins.json`
/// (`{"version": 2, "plugins": {"name@marketplace": [...]}}`).
pub struct AgentPlugins;

impl AgentPlugins {
    pub fn installed(data: &[u8]) -> Vec<String> {
        let Ok(root) = AgentSettingsJson::read(data) else {
            return Vec::new();
        };
        let Some(plugins) = root.get("plugins").and_then(AgentSettingsJsonValue::as_obj) else {
            return Vec::new();
        };
        let mut keys: Vec<String> = plugins.keys().cloned().collect();
        keys.sort_by(|a, b| AgentSettingsJsonKeyOrder::compare(a, b));
        keys
    }

    /// `name@marketplace` split for display; a key without `@` is all name.
    pub fn split(key: &str) -> (String, Option<String>) {
        match AgentText::last_index(key, '@') {
            // The character found is the one-byte `@` itself.
            Some(at) if at > 0 => (key[..at].to_string(), Some(key[at + 1..].to_string())),
            _ => (key.to_string(), None),
        }
    }
}

/// Reads and writes `settings.json` the way Foundation's `JSONSerialization`
/// does on iOS, so the same file saved from either platform comes out the
/// same: two-space indent, `"key": value`, sorted keys, `/` not escaped, an
/// empty object as an open and a close brace with a blank line between.
/// Everything a form does not touch goes through unchanged.
///
/// The crate's `Json` codec is not used here because it turns every number
/// into an `f64` and prints compact text. Numbers are kept as written.
pub struct AgentSettingsJson;

/// A number exactly as the file spells it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentSettingsJsonNumeral {
    pub text: String,
}

/// A value `AgentSettingsJson` reads or writes: Kotlin's `Any?` there, which
/// holds a `Map<String, Any?>`, a `List<Any?>`, a `String`, a `Numeral`, a
/// `Boolean` or null. Named like `JsonVal`'s variants; `Num` keeps the
/// number's own spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentSettingsJsonValue {
    Obj(IndexMap<String, AgentSettingsJsonValue>),
    Arr(Vec<AgentSettingsJsonValue>),
    Str(String),
    Num(AgentSettingsJsonNumeral),
    Bool(bool),
    Null,
}

impl AgentSettingsJsonValue {
    /// `as? Map<*, *>`: an object's members.
    pub fn as_obj(&self) -> Option<&IndexMap<String, AgentSettingsJsonValue>> {
        match self {
            AgentSettingsJsonValue::Obj(map) => Some(map),
            _ => None,
        }
    }

    /// `as? List<*>`: an array's items.
    pub fn as_arr(&self) -> Option<&Vec<AgentSettingsJsonValue>> {
        match self {
            AgentSettingsJsonValue::Arr(items) => Some(items),
            _ => None,
        }
    }

    /// `as? String`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            AgentSettingsJsonValue::Str(text) => Some(text),
            _ => None,
        }
    }
}

impl AgentSettingsJson {
    /// The root object. An empty or blank file is an empty settings object.
    pub fn read(data: &[u8]) -> Result<IndexMap<String, AgentSettingsJsonValue>> {
        if data
            .iter()
            .all(|&byte| byte == b' ' || byte == b'\n' || byte == b'\r' || byte == b'\t')
        {
            return Ok(IndexMap::new());
        }
        let text = Self::decode(data)?;
        let mut reader = SettingsReader {
            text: text.encode_utf16().collect(),
            at: 0,
            depth: 0,
        };
        match reader.document()? {
            AgentSettingsJsonValue::Obj(root) => Ok(root),
            _ => Err(AgentError::io("settings.json is not a JSON object")),
        }
    }

    /// The file's text, with the line break it ends in. Kotlin's can throw
    /// for a value of a type it cannot write; every value here can be.
    pub fn data(root: &IndexMap<String, AgentSettingsJsonValue>) -> Vec<u8> {
        let mut text = Self::write(root);
        text.push('\n');
        text.into_bytes()
    }

    pub fn write(root: &IndexMap<String, AgentSettingsJsonValue>) -> String {
        let mut out = String::new();
        Self::write_object(root, 0, &mut out);
        out
    }

    /// Foundation's `as? Bool` on a value it read: true and false, and also a
    /// number equal to 1 or 0 (`"x": 1` reads as on).
    pub fn bool(value: &AgentSettingsJsonValue) -> Option<bool> {
        match value {
            AgentSettingsJsonValue::Bool(value) => Some(*value),
            AgentSettingsJsonValue::Num(numeral) => {
                let number = kt::to_double_or_null(&numeral.text)?;
                if number == 1.0 {
                    Some(true)
                } else if number == 0.0 {
                    Some(false)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn decode(data: &[u8]) -> Result<String> {
        let start = if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        // Decoding leniently would write replacement characters back into the file.
        std::str::from_utf8(&data[start..])
            .map(str::to_string)
            .map_err(|_| AgentError::io("settings.json is not valid UTF-8"))
    }

    fn write_value(value: &AgentSettingsJsonValue, depth: usize, out: &mut String) {
        match value {
            AgentSettingsJsonValue::Null => out.push_str("null"),
            AgentSettingsJsonValue::Str(text) => Self::quote(text, out),
            AgentSettingsJsonValue::Bool(value) => {
                out.push_str(if *value { "true" } else { "false" })
            }
            AgentSettingsJsonValue::Num(numeral) => out.push_str(&numeral.text),
            AgentSettingsJsonValue::Obj(map) => Self::write_object(map, depth, out),
            AgentSettingsJsonValue::Arr(items) => {
                Self::block('[', ']', items.len(), depth, out, |index, out| {
                    Self::write_value(&items[index], depth + 1, out)
                })
            }
        }
    }

    fn write_object(
        map: &IndexMap<String, AgentSettingsJsonValue>,
        depth: usize,
        out: &mut String,
    ) {
        let mut entries: Vec<(&String, &AgentSettingsJsonValue)> = map.iter().collect();
        entries.sort_by(|a, b| AgentSettingsJsonKeyOrder::compare(a.0, b.0));
        Self::block('{', '}', entries.len(), depth, out, |index, out| {
            let (key, value) = entries[index];
            Self::quote(key, out);
            out.push_str(": ");
            Self::write_value(value, depth + 1, out);
        });
    }

    fn block(
        open: char,
        close: char,
        count: usize,
        depth: usize,
        out: &mut String,
        mut item: impl FnMut(usize, &mut String),
    ) {
        out.push(open);
        out.push('\n');
        for index in 0..count {
            for _ in 0..=depth {
                out.push_str("  ");
            }
            item(index, out);
            if index + 1 < count {
                out.push(',');
            }
            out.push('\n');
        }
        // Foundation prints an empty object or array with a blank line inside.
        if count == 0 {
            out.push('\n');
        }
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push(close);
    }

    fn quote(text: &str, out: &mut String) {
        out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{8}' => out.push_str("\\b"),
                '\u{C}' => out.push_str("\\f"),
                _ if ch < ' ' => out.push_str(&format!("\\u00{:02x}", ch as u32)),
                _ => out.push(ch),
            }
        }
        out.push('"');
    }
}

/// Kotlin's `AgentSettingsJson.Reader`. It walks the text's UTF-16 units, as
/// the Kotlin does, so a file it refuses names the same character.
struct SettingsReader {
    text: Vec<u16>,
    at: usize,
    /// How deep the objects and arrays around `at` nest. The Kotlin recurses
    /// until the JVM's stack runs out; Rust cannot catch a stack overflow, so
    /// a file nested deeper than `Json::MAX_DEPTH` is refused instead. No
    /// settings file comes near it.
    depth: usize,
}

impl SettingsReader {
    fn document(&mut self) -> Result<AgentSettingsJsonValue> {
        self.skip_space();
        let value = self.value()?;
        self.skip_space();
        if self.at != self.text.len() {
            return Err(self.fail());
        }
        Ok(value)
    }

    fn value(&mut self) -> Result<AgentSettingsJsonValue> {
        match self.peek_char()? {
            '{' => self.obj(),
            '[' => self.array(),
            '"' => Ok(AgentSettingsJsonValue::Str(self.string()?)),
            't' => self.word("true", AgentSettingsJsonValue::Bool(true)),
            'f' => self.word("false", AgentSettingsJsonValue::Bool(false)),
            'n' => self.word("null", AgentSettingsJsonValue::Null),
            _ => self.number(),
        }
    }

    fn enter(&mut self) -> Result<()> {
        if self.depth >= Json::MAX_DEPTH {
            return Err(self.fail());
        }
        self.depth += 1;
        Ok(())
    }

    fn obj(&mut self) -> Result<AgentSettingsJsonValue> {
        self.enter()?;
        let mut map = IndexMap::new();
        self.at += 1;
        self.skip_space();
        if self.peek_char()? == '}' {
            self.at += 1;
            self.depth -= 1;
            return Ok(AgentSettingsJsonValue::Obj(map));
        }
        loop {
            if self.peek_char()? != '"' {
                return Err(self.fail());
            }
            let key = self.string()?;
            self.skip_space();
            if self.peek_char()? != ':' {
                return Err(self.fail());
            }
            self.at += 1;
            self.skip_space();
            let value = self.value()?;
            // Foundation keeps the first of a repeated key.
            map.entry(key).or_insert(value);
            if self.closes('}')? {
                self.depth -= 1;
                return Ok(AgentSettingsJsonValue::Obj(map));
            }
        }
    }

    fn array(&mut self) -> Result<AgentSettingsJsonValue> {
        self.enter()?;
        let mut items = Vec::new();
        self.at += 1;
        self.skip_space();
        if self.peek_char()? == ']' {
            self.at += 1;
            self.depth -= 1;
            return Ok(AgentSettingsJsonValue::Arr(items));
        }
        loop {
            items.push(self.value()?);
            if self.closes(']')? {
                self.depth -= 1;
                return Ok(AgentSettingsJsonValue::Arr(items));
            }
        }
    }

    /// After a value: true at the closing bracket, false when another value
    /// follows.
    fn closes(&mut self, bracket: char) -> Result<bool> {
        self.skip_space();
        let ch = self.peek_char()?;
        if ch == bracket {
            self.at += 1;
        } else if ch == ',' {
            self.at += 1;
            self.skip_space();
            // Foundation lets one comma before the closing bracket pass.
            if self.peek_char()? != bracket {
                return Ok(false);
            }
            self.at += 1;
        } else {
            return Err(self.fail());
        }
        Ok(true)
    }

    fn string(&mut self) -> Result<String> {
        let mut out: Vec<u16> = Vec::new();
        self.at += 1;
        loop {
            let unit = self.peek()?;
            self.at += 1;
            if unit == u16::from(b'"') {
                // Escapes pair their surrogates, so the units always decode.
                return Ok(String::from_utf16_lossy(&out));
            } else if unit == u16::from(b'\\') {
                self.escape(&mut out)?;
            } else if unit < 0x20 {
                return Err(self.fail());
            } else {
                out.push(unit);
            }
        }
    }

    fn escape(&mut self, out: &mut Vec<u16>) -> Result<()> {
        let ch = self.peek_char()?;
        self.at += 1;
        match ch {
            '"' | '\\' | '/' => out.push(ch as u16),
            'b' => out.push(0x08),
            'f' => out.push(0x0C),
            'n' => out.push(0x0A),
            'r' => out.push(0x0D),
            't' => out.push(0x09),
            'u' => {
                let unit = self.hex()?;
                if is_low_surrogate(unit) {
                    return Err(self.fail());
                }
                out.push(unit);
                if is_high_surrogate(unit) {
                    if !self.starts_with("\\u") {
                        return Err(self.fail());
                    }
                    self.at += 2;
                    let low = self.hex()?;
                    if !is_low_surrogate(low) {
                        return Err(self.fail());
                    }
                    out.push(low);
                }
            }
            _ => return Err(self.fail()),
        }
        Ok(())
    }

    fn hex(&mut self) -> Result<u16> {
        if self.at + 4 > self.text.len() {
            return Err(self.fail());
        }
        let mut code: u16 = 0;
        for _ in 0..4 {
            let digit = char::from_u32(u32::from(self.text[self.at]))
                .filter(char::is_ascii)
                .and_then(|ch| ch.to_digit(16));
            let Some(digit) = digit else {
                return Err(self.fail());
            };
            code = code * 16 + digit as u16;
            self.at += 1;
        }
        Ok(code)
    }

    fn number(&mut self) -> Result<AgentSettingsJsonValue> {
        let start = self.at;
        if self.peek_char()? == '-' {
            self.at += 1;
        }
        let whole = self.digits();
        if whole == 0 || (whole > 1 && self.text[self.at - whole] == u16::from(b'0')) {
            return Err(self.fail());
        }
        if self.unit_is(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return Err(self.fail());
            }
        }
        if self.unit_is(b'e') || self.unit_is(b'E') {
            self.at += 1;
            if self.unit_is(b'+') || self.unit_is(b'-') {
                self.at += 1;
            }
            if self.digits() == 0 {
                return Err(self.fail());
            }
        }
        Ok(AgentSettingsJsonValue::Num(AgentSettingsJsonNumeral {
            text: String::from_utf16_lossy(&self.text[start..self.at]),
        }))
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|&unit| (u16::from(b'0')..=u16::from(b'9')).contains(&unit))
        {
            self.at += 1;
        }
        self.at - start
    }

    fn word(
        &mut self,
        word: &str,
        value: AgentSettingsJsonValue,
    ) -> Result<AgentSettingsJsonValue> {
        if !self.starts_with(word) {
            return Err(self.fail());
        }
        self.at += word.len();
        Ok(value)
    }

    /// The text has the ASCII `word` at `at`.
    fn starts_with(&self, word: &str) -> bool {
        self.text
            .get(self.at..self.at + word.len())
            .is_some_and(|units| units.iter().copied().eq(word.encode_utf16()))
    }

    fn unit_is(&self, ch: u8) -> bool {
        self.text.get(self.at) == Some(&u16::from(ch))
    }

    fn skip_space(&mut self) {
        while self.text.get(self.at).is_some_and(|&unit| {
            unit == u16::from(b' ')
                || unit == u16::from(b'\n')
                || unit == u16::from(b'\r')
                || unit == u16::from(b'\t')
        }) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Result<u16> {
        self.text.get(self.at).copied().ok_or_else(|| self.fail())
    }

    /// The unit at `at` as a character, for matching the ASCII the grammar is
    /// made of; half of a surrogate pair matches none of it.
    fn peek_char(&self) -> Result<char> {
        Ok(char::from_u32(u32::from(self.peek()?)).unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    fn fail(&self) -> AgentError {
        AgentError::io(format!(
            "settings.json is not valid JSON (character {})",
            self.at
        ))
    }
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// The order Foundation's `.sortedKeys` gives on iOS, which is also what
/// `localizedStandardCompare` gives and not plain code order: punctuation,
/// then digits, then letters; letters without regard to case; runs of digits
/// by their value (`item2` before `item10`). When that leaves two keys level,
/// the first place they differ decides: lowercase before uppercase, fewer
/// leading zeros first.
///
/// Checked against Foundation for printable ASCII. Other characters sort
/// after the letters in UTF-16 code order, where Foundation would file `é`
/// next to `e`. Kotlin's `Comparator<String>` object: [`Self::compare`]
/// returns an `Ordering` for `sort_by`.
pub struct AgentSettingsJsonKeyOrder;

impl AgentSettingsJsonKeyOrder {
    const MARKS: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

    /// Compared by UTF-16 unit, as the Kotlin compares its `Char`s.
    pub fn compare(a: &str, b: &str) -> Ordering {
        let a: Vec<u16> = a.encode_utf16().collect();
        let b: Vec<u16> = b.encode_utf16().collect();
        let (mut i, mut j) = (0, 0);
        let mut tie = Ordering::Equal;
        while i < a.len() && j < b.len() {
            if is_digit_unit(a[i]) && is_digit_unit(b[j]) {
                let end_a = Self::digits_end(&a, i);
                let end_b = Self::digits_end(&b, j);
                let start_a = Self::zeros_end(&a, i, end_a);
                let start_b = Self::zeros_end(&b, j, end_b);
                let order = (end_a - start_a).cmp(&(end_b - start_b));
                if order != Ordering::Equal {
                    return order;
                }
                for offset in 0..end_a - start_a {
                    if a[start_a + offset] != b[start_b + offset] {
                        return a[start_a + offset].cmp(&b[start_b + offset]);
                    }
                }
                if tie == Ordering::Equal {
                    tie = (end_a - i).cmp(&(end_b - j));
                }
                i = end_a;
                j = end_b;
                continue;
            }
            let order = Self::rank(a[i]).cmp(&Self::rank(b[j]));
            if order != Ordering::Equal {
                return order;
            }
            if tie == Ordering::Equal && a[i] != b[j] {
                tie = if (u16::from(b'a')..=u16::from(b'z')).contains(&a[i]) {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
            }
            i += 1;
            j += 1;
        }
        let rest = (a.len() - i).cmp(&(b.len() - j));
        if rest != Ordering::Equal { rest } else { tie }
    }

    fn rank(ch: u16) -> u32 {
        if let Some(mark) = Self::MARKS.bytes().position(|mark| u16::from(mark) == ch) {
            return mark as u32;
        }
        let code = u32::from(ch);
        match u8::try_from(ch) {
            Ok(b'0'..=b'9') => 100,
            Ok(letter @ b'a'..=b'z') => 200 + u32::from(letter - b'a'),
            Ok(letter @ b'A'..=b'Z') => 200 + u32::from(letter - b'A'),
            _ => 1000 + code,
        }
    }

    fn digits_end(text: &[u16], from: usize) -> usize {
        let mut end = from;
        while end < text.len() && is_digit_unit(text[end]) {
            end += 1;
        }
        end
    }

    fn zeros_end(text: &[u16], from: usize, end: usize) -> usize {
        let mut start = from;
        while start < end && text[start] == u16::from(b'0') {
            start += 1;
        }
        start
    }
}

/// `ch in '0'..'9'` on a UTF-16 unit.
fn is_digit_unit(unit: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&unit)
}
