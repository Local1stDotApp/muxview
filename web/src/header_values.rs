//! Ktor's reading of a header value with parameters (`parseHeaderValue`,
//! `ContentType.parse`, `ContentDisposition.parse`), which decides when an
//! upload is multipart and what a part's file is called.

use std::fmt;

use muxview_core::kt;

/// One comma-separated item of a header value and its `;` parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub value: String,
    pub params: Vec<(String, String)>,
}

/// Ktor's `parseHeaderValue(text)`: the items in order, each value and
/// parameter trimmed, quoted values unescaped.
pub fn parse(text: &str) -> Vec<Item> {
    let chars: Vec<char> = text.chars().collect();
    let mut items = Vec::new();
    let mut position = 0;
    while position < chars.len() {
        position = item(&chars, position, &mut items);
    }
    items
}

/// The first parameter called `name`, compared as Ktor does, ignoring case.
pub fn parameter<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(known, _)| kt::equals_ignore_case(known, name))
        .map(|(_, value)| value.as_str())
}

fn subtrim(chars: &[char], start: usize, end: usize) -> String {
    let text: String = chars[start..end].iter().collect();
    kt::trim(&text).to_string()
}

fn item(chars: &[char], start: usize, items: &mut Vec<Item>) -> usize {
    let mut position = start;
    let mut params = Vec::new();
    let mut value_end = None;
    while position < chars.len() {
        match chars[position] {
            ',' => {
                let value = subtrim(chars, start, value_end.unwrap_or(position));
                items.push(Item { value, params });
                return position + 1;
            }
            ';' => {
                value_end.get_or_insert(position);
                position = parameter_at(chars, position + 1, &mut params);
            }
            _ => position += 1,
        }
    }
    let value = subtrim(chars, start, value_end.unwrap_or(position));
    items.push(Item { value, params });
    position
}

fn parameter_at(chars: &[char], start: usize, params: &mut Vec<(String, String)>) -> usize {
    let add = |params: &mut Vec<(String, String)>, end: usize, value: String| {
        let name = subtrim(chars, start, end);
        if !name.is_empty() {
            params.push((name, value));
        }
    };
    let mut position = start;
    while position < chars.len() {
        match chars[position] {
            '=' => {
                let (end, value) = parameter_value(chars, position + 1);
                add(params, position, value);
                return end;
            }
            ';' | ',' => {
                add(params, position, String::new());
                return position;
            }
            _ => position += 1,
        }
    }
    add(params, position, String::new());
    position
}

fn parameter_value(chars: &[char], start: usize) -> (usize, String) {
    if chars.len() == start {
        return (start, String::new());
    }
    if chars[start] == '"' {
        return quoted(chars, start + 1);
    }
    let mut position = start;
    while position < chars.len() {
        match chars[position] {
            ';' | ',' => return (position, subtrim(chars, start, position)),
            _ => position += 1,
        }
    }
    (position, subtrim(chars, start, position))
}

/// A quote ends a value only before spaces and then `;`, `,` or the end; a
/// value that never ends that way is taken as it is, its quote included.
fn quoted(chars: &[char], start: usize) -> (usize, String) {
    let mut position = start;
    let mut value = String::new();
    while position < chars.len() {
        let c = chars[position];
        if c == '"' && delimiter_or_end_after(chars, position) {
            return (position + 1, value);
        }
        if c == '\\' && position + 1 < chars.len() {
            value.push(chars[position + 1]);
            position += 2;
            continue;
        }
        value.push(c);
        position += 1;
    }
    (position, chars[start - 1..position].iter().collect())
}

fn delimiter_or_end_after(chars: &[char], at: usize) -> bool {
    let mut position = at + 1;
    while position < chars.len() && chars[position] == ' ' {
        position += 1;
    }
    position == chars.len() || chars[position] == ';' || chars[position] == ','
}

/// A `Content-Type` as Ktor's `ContentType.parse` reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentType {
    pub kind: String,
    pub subtype: String,
    pub params: Vec<(String, String)>,
}

impl ContentType {
    /// `*/*`, what a missing or blank header reads as.
    pub fn any() -> ContentType {
        ContentType {
            kind: "*".to_string(),
            subtype: "*".to_string(),
            params: Vec::new(),
        }
    }

    /// The type of the last item; `Err` holds the message of Ktor's
    /// `BadContentTypeFormatException`.
    pub fn parse(value: &str) -> Result<ContentType, String> {
        if kt::is_blank(value) {
            return Ok(ContentType::any());
        }
        let bad = || format!("Bad Content-Type format: {value}");
        let Some(last) = parse(value).pop() else {
            return Ok(ContentType::any());
        };
        let Some(slash) = last.value.find('/') else {
            return if kt::trim(&last.value) == "*" {
                Ok(ContentType::any())
            } else {
                Err(bad())
            };
        };
        let kind = kt::trim(&last.value[..slash]);
        let subtype = kt::trim(&last.value[slash + 1..]);
        if kind.is_empty()
            || kind.contains(' ')
            || subtype.contains(' ')
            || subtype.is_empty()
            || subtype.contains('/')
        {
            return Err(bad());
        }
        Ok(ContentType {
            kind: kind.to_string(),
            subtype: subtype.to_string(),
            params: last.params,
        })
    }

    /// `match(ContentType(kind, subtype))` for a pattern without
    /// parameters or wildcards.
    pub fn is(&self, kind: &str, subtype: &str) -> bool {
        kt::equals_ignore_case(&self.kind, kind) && kt::equals_ignore_case(&self.subtype, subtype)
    }
}

/// Ktor's `toString`: each parameter after `; `, its value quoted when it
/// holds a separator.
impl fmt::Display for ContentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.kind, self.subtype)?;
        for (name, value) in &self.params {
            write!(f, "; {name}=")?;
            if needs_quotes(value) {
                f.write_str(&quote(value))?;
            } else {
                f.write_str(value)?;
            }
        }
        Ok(())
    }
}

fn needs_quotes(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if quoted_already(value) {
        return false;
    }
    value
        .chars()
        .any(|c| "()<>@,;:\\\"/[]?={} \t\n\r".contains(c))
}

/// Ktor's `isQuoted`: in quotes, with every quote inside escaped.
fn quoted_already(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() < 2 || chars[0] != '"' || chars[chars.len() - 1] != '"' {
        return false;
    }
    let last = chars.len() - 1;
    let mut start = 1;
    loop {
        let Some(index) = chars[start..]
            .iter()
            .position(|&c| c == '"')
            .map(|at| at + start)
        else {
            return true;
        };
        if index == last {
            return true;
        }
        let slashes = chars[..index]
            .iter()
            .rev()
            .take_while(|&&c| c == '\\')
            .count();
        if slashes % 2 == 0 {
            return false;
        }
        start = index + 1;
        if start >= chars.len() {
            return true;
        }
    }
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
