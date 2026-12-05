//! The strings in a log line, read as the apps read them. Whitespace is
//! Foundation's (`CharacterSet.whitespaces`, `.whitespacesAndNewlines`), as
//! the Kotlin port spells it out, so the three trim alike.

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Number, Value};

use super::{MESSAGE_LIMIT, NOTE_LIMIT, TOOL_INPUT_LIMIT, TOOL_RESULT_LIMIT};

pub(super) type Object = Map<String, Value>;

// MARK: - JSON

/// The string at `key`; `None` for anything else.
pub(super) fn string<'a>(object: &'a Object, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// A JSON `true` at `key`.
pub(super) fn is_true(object: &Object, key: &str) -> bool {
    matches!(object.get(key), Some(Value::Bool(true)))
}

/// The items of an array of objects; `None` when any item is something
/// else, as Swift's `as? [[String: Any]]` gives.
pub(super) fn objects(value: Option<&Value>) -> Option<Vec<&Object>> {
    let Some(Value::Array(items)) = value else {
        return None;
    };
    items.iter().map(Value::as_object).collect()
}

/// The items of an array of strings; `None` when any item is something else.
pub(super) fn strings(value: Option<&Value>) -> Option<Vec<&str>> {
    let Some(Value::Array(items)) = value else {
        return None;
    };
    items.iter().map(Value::as_str).collect()
}

/// A string, or the `text` of each block in an array, one per line.
fn joined_texts(content: Option<&Value>) -> String {
    if let Some(Value::String(text)) = content {
        return text.clone();
    }
    objects(content)
        .map(|blocks| {
            let texts: Vec<&str> = blocks.iter().filter_map(|b| string(b, "text")).collect();
            texts.join("\n")
        })
        .unwrap_or_default()
}

// MARK: - Characters

/// Foundation's `CharacterSet.whitespaces`.
pub(super) fn is_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200B}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Swift's `Character.isNewline`.
pub(super) fn is_newline(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Foundation's `CharacterSet.whitespacesAndNewlines`.
fn is_space_or_newline(c: char) -> bool {
    is_space(c) || is_newline(c)
}

/// `text` without the whitespace and line ends around it.
pub(super) fn trim(text: &str) -> &str {
    text.trim_matches(is_space_or_newline)
}

/// Where `text` is cut to `limit` characters; `None` when it fits.
fn cut_at(text: &str, limit: usize) -> Option<usize> {
    if text.len() <= limit {
        return None;
    }
    text.char_indices().nth(limit).map(|(end, _)| end)
}

/// At most `limit` characters of `text`, with an ellipsis when cut. Counts
/// code points, as the Kotlin port does, so a character is never cut in
/// half (Swift counts grapheme clusters).
pub fn clipped(text: &str, limit: usize) -> String {
    match cut_at(text, limit) {
        Some(end) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// [`clipped`], reusing the string.
pub(super) fn clip(mut text: String, limit: usize) -> String {
    if let Some(end) = cut_at(&text, limit) {
        text.truncate(end);
        text.push('…');
    }
    text
}

// MARK: - Tags

/// `needle` in `text` at or after `from`, as the range it covers.
fn find_from(text: &str, needle: &str, from: usize) -> Option<(usize, usize)> {
    let start = from + text[from..].find(needle)?;
    Some((start, start + needle.len()))
}

/// The text inside the first `<tag>…</tag>`, trimmed.
pub(super) fn span<'a>(tag: &str, text: &'a str) -> Option<&'a str> {
    let (_, start) = find_from(text, &format!("<{tag}>"), 0)?;
    let (end, _) = find_from(text, &format!("</{tag}>"), start)?;
    Some(trim(&text[start..end]))
}

/// The text inside the first `tag` element, trimmed; the tag may carry
/// attributes (`<cross-session-message from="…">`).
pub(super) fn element<'a>(tag: &str, text: &'a str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some((_, after)) = find_from(text, &open, from) {
        if matches!(text[after..].chars().next(), Some('>' | ' ' | '\n'))
            && let Some(tag_end) = text[after..].find('>').map(|n| after + n)
            && let Some((end, _)) = find_from(text, &close, tag_end + 1)
        {
            return Some(trim(&text[tag_end + 1..end]));
        }
        from = after;
    }
    None
}

/// `text` without each `<tag>…</tag>` and what it holds; an unclosed tag
/// takes the rest with it.
pub(super) fn removing_spans(tag: &str, text: &str) -> String {
    let open_tag = format!("<{tag}>");
    let close_tag = format!("</{tag}>");
    let mut out = text.to_owned();
    while let Some((open, body)) = find_from(&out, &open_tag, 0) {
        match find_from(&out, &close_tag, body) {
            Some((_, end)) => out.replace_range(open..end, ""),
            None => {
                out.truncate(open);
                break;
            }
        }
    }
    out
}

/// The text inside each `tag` wrapper, without the wrapper. Claude Code
/// 2.1.3xx sends a paste, and a prompt given at start, as
/// `<pasted_content id="313e">…</pasted_content id="313e">`; the text
/// inside is what the person sent. A tag with no matching close is left
/// as written, so a paste that quotes the tag is not cut.
pub(super) fn unwrapping(tag: &str, text: &str) -> String {
    let open_prefix = format!("<{tag}");
    if !text.contains(&open_prefix) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((open, after)) = find_from(rest, &open_prefix, 0) {
        let Some((tag_end, body_start)) = find_from(rest, ">", after) else {
            break;
        };
        let attributes = &rest[after..tag_end];
        let close = if attributes.chars().next().is_none_or(char::is_whitespace) {
            find_from(rest, &format!("</{tag}{attributes}>"), body_start)
                .or_else(|| find_from(rest, &format!("</{tag}>"), body_start))
        } else {
            None
        };
        let Some((close_start, close_end)) = close else {
            out.push_str(&rest[..body_start]);
            rest = &rest[body_start..];
            continue;
        };
        // The tags sit on their own lines.
        let body = without_line_end_after(without_line_end_before(&rest[body_start..close_start]));
        out.push_str(&rest[..open]);
        out.push_str(body);
        rest = &rest[close_end..];
    }
    out.push_str(rest);
    out
}

/// `text` without one line end at its start ("\r\n" is one, as a Swift
/// `Character`).
fn without_line_end_before(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix("\r\n") {
        return rest;
    }
    match text.chars().next() {
        Some(c) if is_newline(c) => &text[c.len_utf8()..],
        _ => text,
    }
}

/// `text` without one line end at its end.
fn without_line_end_after(text: &str) -> &str {
    if let Some(rest) = text.strip_suffix("\r\n") {
        return rest;
    }
    match text.chars().next_back() {
        Some(c) if is_newline(c) => &text[..text.len() - c.len_utf8()],
        _ => text,
    }
}

// MARK: - What lines hold

/// A command's output without its terminal colours.
pub(super) fn note_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1B}' {
            text.push(c);
            continue;
        }
        // ESC [ parameters final-byte: a colour or cursor code.
        if chars.next() != Some('[') {
            continue;
        }
        for next in chars.by_ref() {
            if ('\u{40}'..='\u{7E}').contains(&next) {
                break;
            }
        }
    }
    clipped(trim(&removing_spans("system-reminder", &text)), NOTE_LIMIT)
}

/// The summary Claude Code wrote for the model, without its notes to the
/// model before and after it.
pub(super) fn compact_summary(content: Option<&Value>) -> String {
    let mut text = removing_spans("system-reminder", &joined_texts(content));
    if text.starts_with("This session is being continued from a previous conversation")
        && let Some((_, end)) = find_from(&text, "\n\n", 0)
    {
        text.replace_range(..end, "");
    }
    if let Some((tail, _)) = find_from(
        &text,
        "\nIf you need specific details from before compaction",
        0,
    ) {
        text.truncate(tail);
    }
    let trimmed = trim(&text);
    clipped(
        trim(trimmed.strip_prefix("Summary:").unwrap_or(trimmed)),
        MESSAGE_LIMIT,
    )
}

/// What a tool gave back, without the notes for the model in it.
pub(super) fn result_text(content: Option<&Value>) -> String {
    let text = removing_spans("system-reminder", &joined_texts(content));
    clipped(trim(&text), TOOL_RESULT_LIMIT)
}

/// Background work that ended: its task id, and Claude Code's summary of it.
pub(super) struct TaskNotice<'a> {
    pub id: Option<&'a str>,
    pub summary: &'a str,
}

/// `<task-notification><task-id>…</task-id>…<summary>…</summary>…`.
pub(super) fn task_notification(text: &str) -> Option<TaskNotice<'_>> {
    let trimmed = trim(text);
    if !trimmed.starts_with("<task-notification>") {
        return None;
    }
    // Without a summary there is nothing to show; a bare status ("failed")
    // says nothing on its own.
    Some(TaskNotice {
        id: span("task-id", trimmed),
        summary: span("summary", trimmed).unwrap_or(""),
    })
}

// MARK: - Tool input

const SUMMARY_KEYS: [&str; 9] = [
    "command",
    "file_path",
    "path",
    "pattern",
    "query",
    "url",
    "description",
    "prompt",
    "skill",
];

/// The one argument that says what a tool call did, whole and in its own
/// lines (`Transcript::one_line` folds it).
pub(super) fn input_summary(input: Option<&Value>) -> String {
    let fields = match input {
        Some(Value::String(text)) => return whole(text),
        Some(Value::Object(fields)) => fields,
        _ => return String::new(),
    };
    for key in SUMMARY_KEYS {
        let value = fields.get(key);
        if let Some(Value::String(text)) = value
            && !text.is_empty()
        {
            return whole(text);
        }
        if let Some(parts) = strings(value)
            && !parts.is_empty()
        {
            // ["bash", "-lc", "the command"]: the script is what ran.
            if parts.len() == 3 && parts[1].starts_with('-') {
                return whole(parts[2]);
            }
            return whole(&parts.join(" "));
        }
    }
    if fields.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    write_object(fields, &mut out);
    clip(out, TOOL_INPUT_LIMIT)
}

/// A tool call's input as it was given, without the blank lines around it.
pub(super) fn whole(text: &str) -> String {
    // Cut first so a huge argument is not walked end to end.
    trim(&clipped(text, TOOL_INPUT_LIMIT)).to_owned()
}

/// Compact JSON with sorted keys and escaped slashes, as `JSONSerialization`
/// writes it with `.sortedKeys` (the key order is the Kotlin port's
/// reading of Foundation's). Stops once there is more than a summary shows.
fn write_sorted(value: &Value, out: &mut String) {
    // Four bytes a character: past this, more than the limit is written.
    if out.len() > TOOL_INPUT_LIMIT * 4 {
        return;
    }
    match value {
        Value::Object(fields) => write_object(fields, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_sorted(item, out);
            }
            out.push(']');
        }
        Value::String(text) => write_string(text, out),
        Value::Number(number) => write_number(number, out),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Null => out.push_str("null"),
    }
}

fn write_object(fields: &Object, out: &mut String) {
    // Letters without regard to case, lower case first.
    let mut keys: Vec<(String, &String)> =
        fields.keys().map(|key| (key.to_lowercase(), key)).collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)));
    out.push('{');
    for (index, (_, key)) in keys.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_string(key, out);
        out.push(':');
        write_sorted(&fields[key.as_str()], out);
    }
    out.push('}');
}

fn write_number(number: &Number, out: &mut String) {
    // A whole number reads without its fraction, as Foundation writes it.
    if let Some(value) = number.as_f64()
        && number.is_f64()
        && value.fract() == 0.0
        && value.abs() < 9.0e18
    {
        let _ = write!(out, "{}", value as i64);
    } else {
        let _ = write!(out, "{number}");
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// MARK: - Time

/// Log times are ISO 8601 in UTC (`2026-11-13T15:50:10.250Z`), with or
/// without fractions of a second; an offset (`+08:00`) is read too.
pub(super) fn parse_time(text: &str) -> Option<SystemTime> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = text.get(from..to)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let mut rest = &text[19..];
    let mut nanos = 0u32;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        for (index, digit) in fraction.bytes().take(digits.min(9)).enumerate() {
            nanos += u32::from(digit - b'0') * 10u32.pow(8 - index as u32);
        }
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let zone = &rest[1..];
            let (hours, minutes) = match zone.len() {
                5 if zone.as_bytes()[2] == b':' => (zone.get(0..2)?, zone.get(3..5)?),
                4 => (zone.get(0..2)?, zone.get(2..4)?),
                _ => return None,
            };
            let digits = |part: &str| {
                part.bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| part.parse::<i64>().ok())
                    .flatten()
            };
            let (hours, minutes) = (digits(hours)?, digits(minutes)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            sign * (hours * 3600 + minutes * 60)
        }
    };

    let seconds =
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset;
    let whole = Duration::from_secs(seconds.unsigned_abs());
    let at = if seconds >= 0 {
        UNIX_EPOCH.checked_add(whole)?
    } else {
        UNIX_EPOCH.checked_sub(whole)?
    };
    at.checked_add(Duration::from_nanos(u64::from(nanos)))
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a date in the proleptic Gregorian calendar
/// (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
