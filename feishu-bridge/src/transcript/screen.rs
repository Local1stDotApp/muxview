//! What Claude Code prints for what its log keeps as data: the line that
//! ends a turn, the files, skills and hooks it read in, an edit's diff, a
//! Read's lines. `SessionTranscriptScanner`'s "What Claude Code prints"
//! (2.1.32x, read off its screen and its renderer); keep the three in step.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::text::{Object, input_summary, is_true, objects, string, strings, trim, whole};

/// The verbs of the line that ends a turn ("✻ Cogitated for 1m 2s").
const TURN_VERBS: [&str; 8] = [
    "Baked",
    "Brewed",
    "Churned",
    "Cogitated",
    "Cooked",
    "Crunched",
    "Sautéed",
    "Worked",
];

/// Tools whose result Claude Code draws from the call: the change an edit
/// made, the lines written.
pub(super) const SHOWN_RESULT_TOOLS: [&str; 3] = ["Edit", "MultiEdit", "Write"];

/// A call whose result shows what it was given, kept until the result comes.
#[derive(Clone, Debug)]
pub(super) struct ShownCall {
    pub name: String,
    /// The call's string arguments.
    pub input: HashMap<String, String>,
}

impl ShownCall {
    pub fn new(name: &str, input: Option<&Value>) -> Self {
        let input = input
            .and_then(Value::as_object)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        ShownCall {
            name: name.to_owned(),
            input,
        }
    }

    fn arg(&self, key: &str) -> Option<&str> {
        self.input.get(key).map(String::as_str)
    }
}

/// The verb of the line that ends a turn, picked by the line's id the way
/// Claude Code picks it (a Java string hash).
pub(super) fn turn_verb(uuid: &str) -> &'static str {
    let mut hash: i32 = 0;
    for unit in uuid.encode_utf16() {
        hash = hash.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    TURN_VERBS[(hash as u32 % TURN_VERBS.len() as u32) as usize]
}

/// A span of time as Claude Code writes it: "5s", "1m 2s", "1h 2m 5s", "2d 3h 4m".
pub fn duration(ms: f64) -> String {
    if ms < 60_000.0 {
        if ms <= 0.0 {
            return "0s".into();
        }
        return format!("{}s", (ms / 1000.0) as i64);
    }
    let mut days = (ms / 86_400_000.0) as i64;
    let mut hours = ((ms % 86_400_000.0) / 3_600_000.0) as i64;
    let mut minutes = ((ms % 3_600_000.0) / 60_000.0) as i64;
    let mut seconds = ((ms % 60_000.0) / 1000.0).round() as i64;
    if seconds == 60 {
        seconds = 0;
        minutes += 1;
    }
    if minutes == 60 {
        minutes = 0;
        hours += 1;
    }
    if hours == 24 {
        hours = 0;
        days += 1;
    }
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else {
        format!("{minutes}m {seconds}s")
    }
}

/// One decimal, without a trailing ".0".
fn short(value: f64) -> String {
    let text = format!("{value:.1}");
    match text.strip_suffix(".0") {
        Some(whole) => whole.to_owned(),
        None => text,
    }
}

/// A file size as Claude Code writes it: "70 bytes", "1.2KB", "3MB".
pub(super) fn size(bytes: i64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1.0 {
        return format!("{bytes} bytes");
    }
    if kb < 1024.0 {
        return short(kb) + "KB";
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return short(mb) + "MB";
    }
    short(mb / 1024.0) + "GB"
}

fn count(n: impl Into<i64>, word: &str) -> String {
    let n = n.into();
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// A whole number at `key`, as Swift's `as? Int` reads one.
fn int(object: &Object, key: &str) -> Option<i64> {
    let value = object.get(key)?;
    value.as_i64().or_else(|| {
        value
            .as_f64()
            .filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15)
            .map(|f| f as i64)
    })
}

/// A number at `key` cut to a whole one, as `NSNumber.intValue` reads it.
fn int_value(object: &Object, key: &str) -> Option<i64> {
    let value = object.get(key)?;
    value.as_i64().or_else(|| value.as_f64().map(|f| f as i64))
}

/// A string at `key` that says something.
fn given<'a>(object: &'a Object, key: &str) -> Option<&'a str> {
    string(object, key).filter(|s| !s.is_empty())
}

/// What Claude Code prints for an attachment it shows (2.1.32x), from its
/// renderer; `None` for one it keeps for the model only (reminders, tool
/// lists, the date), which its screen doesn't show either.
pub(super) fn attachment_note(attachment: &Object) -> Option<String> {
    let path = given(attachment, "displayPath")
        .or_else(|| given(attachment, "filename"))
        .unwrap_or("");
    let hook = given(attachment, "hookName")
        .or_else(|| given(attachment, "hookEvent"))
        .unwrap_or("Hook");
    let stop_event = matches!(
        given(attachment, "hookEvent"),
        Some("Stop" | "SubagentStop")
    );
    let note = match string(attachment, "type")? {
        "file" | "already_read_file" => {
            // A file named with @ in the message.
            let lines = attachment
                .get("content")
                .and_then(Value::as_object)
                .and_then(|content| content.get("file"))
                .and_then(Value::as_object)
                .and_then(|file| int(file, "numLines"))
                .map(|n| format!(" ({})", count(n, "line")))
                .unwrap_or_default();
            format!("Read {path}{lines}")
        }
        "directory" => format!("Listed directory {path}/"),
        "compact_file_reference" => format!("Referenced file {path}"),
        "pdf_reference" => {
            let pages = int(attachment, "pageCount")
                .map_or_else(|| "page count unknown".to_owned(), |n| count(n, "page"));
            format!("Referenced PDF {path} ({pages})")
        }
        "nested_memory" => format!("Loaded {path}"),
        "invoked_skills" => {
            let names: Vec<&str> = objects(attachment.get("skills"))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|skill| string(skill, "name"))
                .collect();
            if names.is_empty() {
                return None;
            }
            format!("Skills restored ({})", names.join(", "))
        }
        "skill_listing" => {
            if is_true(attachment, "isInitial") {
                return None;
            }
            format!(
                "{} available",
                count(int(attachment, "skillCount")?, "skill")
            )
        }
        "agent_listing_delta" => {
            if is_true(attachment, "isInitial") {
                return None;
            }
            let built_in: HashSet<&str> = strings(attachment.get("builtInPluginTypes"))
                .unwrap_or_default()
                .into_iter()
                .collect();
            let added = strings(attachment.get("addedTypes"))
                .unwrap_or_default()
                .into_iter()
                .filter(|kind| !built_in.contains(kind))
                .count();
            match added {
                0 => return None,
                1 => "1 agent type available".to_owned(),
                n => format!("{n} agent types available"),
            }
        }
        "plan_file_reference" => given(attachment, "planFilePath").map_or_else(
            || "Plan referenced".to_owned(),
            |plan| format!("Plan file referenced ({plan})"),
        ),
        "mcp_resource" => format!(
            "Read MCP resource {} from {}",
            given(attachment, "name").unwrap_or(""),
            given(attachment, "server").unwrap_or("")
        ),
        "task_status" => {
            // Background work Claude Code checked on.
            let status = given(attachment, "status").unwrap_or("");
            let said = match status {
                "completed" => "completed in background",
                "killed" => "stopped",
                "running" => "still running in background",
                other => other,
            };
            let task = given(attachment, "description")
                .or_else(|| given(attachment, "taskId"))
                .unwrap_or("");
            format!("Task \"{task}\" {said}")
        }
        "goal_status" => goal_note(attachment)?,
        "hook_blocking_error" if !stop_event => {
            let reason = attachment
                .get("blockingError")
                .and_then(Value::as_object)
                .and_then(|error| string(error, "blockingError"));
            joined_lines(&[Some(&format!("{hook} hook reported a problem")), reason])
        }
        "hook_non_blocking_error" if !stop_event => joined_lines(&[
            Some(&format!("{hook} hook failed")),
            given(attachment, "stderr"),
            given(attachment, "stdout"),
        ]),
        "hook_error_during_execution" if !stop_event => joined_lines(&[
            Some(&format!("{hook} hook failed")),
            given(attachment, "content"),
        ]),
        "hook_stopped_continuation" if !stop_event => joined_lines(&[
            Some(&format!("{hook} hook stopped Claude")),
            given(attachment, "message"),
        ]),
        "hook_cancelled" => {
            if given(attachment, "hookEvent") != Some("UserPromptSubmit")
                || !is_true(attachment, "timedOut")
            {
                return None;
            }
            let command = given(attachment, "command")
                .map(|command| format!(" [{command}]"))
                .unwrap_or_default();
            let after = attachment
                .get("timeoutMs")
                .and_then(Value::as_f64)
                .map(|ms| {
                    if ms < 1000.0 {
                        format!(" after {}ms", ms as i64)
                    } else {
                        format!(" after {}", duration(ms))
                    }
                })
                .unwrap_or_default();
            format!(
                "{hook} hook{command} timed out{after}\nIts output was discarded. \
                 Raise the hook's \"timeout\" to allow more time."
            )
        }
        "hook_system_message" => format!("{hook} says: {}", given(attachment, "content")?),
        "hook_permission_decision" => {
            let decision = if given(attachment, "decision") == Some("allow") {
                "Allowed"
            } else {
                "Denied"
            };
            format!(
                "{decision} by {} hook",
                given(attachment, "hookEvent").unwrap_or("")
            )
        }
        _ => return None,
    };
    Some(note)
}

/// The mark Claude Code sets before an attachment's line: "●" for a task's
/// status, the goal's own (◯ under way, ✔ achieved, ✘ failed), "⎿" under
/// the line before for the rest.
pub(super) fn attachment_mark(attachment: &Object) -> &'static str {
    match string(attachment, "type") {
        Some("task_status") => "●",
        Some("goal_status") if is_true(attachment, "failed") => "✘",
        Some("goal_status") if is_true(attachment, "met") => "✔",
        Some("goal_status") => "◯",
        _ => "⎿",
    }
}

/// "Goal not yet met… continuing", "Goal achieved (5m · 3 turns)", with
/// the goal and the reason Claude Code's detailed view adds.
fn goal_note(attachment: &Object) -> Option<String> {
    if is_true(attachment, "sentinel") {
        return None;
    }
    let failed = is_true(attachment, "failed");
    let met = is_true(attachment, "met");
    let mut parts = Vec::new();
    if met || failed {
        if let Some(ms) = attachment.get("durationMs").and_then(Value::as_f64) {
            parts.push(most_significant(ms));
        }
        if let Some(turns) = int(attachment, "iterations") {
            parts.push(count(turns, "turn"));
        }
        if let Some(tokens) = int(attachment, "tokens") {
            parts.push(format!("{} tokens", compact(tokens)));
        }
    }
    let head = if failed {
        "Goal couldn't be achieved"
    } else if met {
        "Goal achieved"
    } else {
        "Goal not yet met… continuing"
    };
    let mut lines = vec![if parts.is_empty() {
        head.to_owned()
    } else {
        format!("{head} ({})", parts.join(" · "))
    }];
    if let Some(condition) = given(attachment, "condition") {
        lines.push(format!("Goal: {condition}"));
    }
    if let Some(reason) = given(attachment, "reason") {
        lines.push(format!("Reason: {reason}"));
    }
    Some(lines.join("\n"))
}

/// The parts that say something, trimmed, one per line.
fn joined_lines(parts: &[Option<&str>]) -> String {
    let lines: Vec<&str> = parts
        .iter()
        .flatten()
        .map(|part| trim(part))
        .filter(|part| !part.is_empty())
        .collect();
    lines.join("\n")
}

/// "2h", "5m": the largest unit only.
fn most_significant(ms: f64) -> String {
    let seconds = (ms / 1000.0) as i64;
    if seconds >= 86_400 {
        format!("{}d", seconds / 86_400)
    } else if seconds >= 3600 {
        format!("{}h", seconds / 3600)
    } else if seconds >= 60 {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// "5k", "1.2m": a count the way Claude Code shortens it.
fn compact(n: i64) -> String {
    let n_f = n as f64;
    if n >= 1_000_000_000 {
        short(n_f / 1e9) + "b"
    } else if n >= 1_000_000 {
        short(n_f / 1e6) + "m"
    } else if n >= 1000 {
        short(n_f / 1e3) + "k"
    } else {
        n.to_string()
    }
}

/// Stop hooks Claude Code reports at the end of a turn: only those that
/// failed, gave feedback or stopped it; a quiet run shows nothing.
pub(super) fn stop_hook_note(line: &Object) -> Option<String> {
    let said = |key: &str| -> Vec<&str> {
        strings(line.get(key))
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect()
    };
    let errors = said("hookErrors");
    let feedback = said("hookAdditionalContext");
    let prevented = is_true(line, "preventedContinuation");
    if errors.is_empty() && feedback.is_empty() && !prevented {
        return None;
    }
    let infos = objects(line.get("hookInfos")).unwrap_or_default();
    let n = int(line, "hookCount").unwrap_or(infos.len() as i64);
    let mut out = vec![format!(
        "Ran {n} stop {}",
        if n == 1 { "hook" } else { "hooks" }
    )];
    out.extend(
        infos
            .iter()
            .filter_map(|info| given(info, "command"))
            .map(str::to_owned),
    );
    if prevented && let Some(reason) = given(line, "stopReason") {
        out.push(reason.to_owned());
    }
    if !errors.is_empty() {
        out.push("Stop hook reported a problem".to_owned());
    }
    out.extend(errors.iter().map(|e| (*e).to_owned()));
    out.extend(feedback.iter().map(|f| format!("Stop hook feedback: {f}")));
    Some(out.join("\n"))
}

/// A model as Claude Code names it on screen: `claude-fable-5-2` is
/// "Fable 5.2", `claude-sonnet-4-5-20250929` "Sonnet 4.5". An id of
/// another shape shows as it is.
pub(super) fn model_name(id: &str) -> String {
    let Some(rest) = id
        .split('[')
        .next()
        .and_then(|id| id.strip_prefix("claude-"))
    else {
        return id.to_owned();
    };
    let mut family: Vec<String> = Vec::new();
    let mut version: Vec<&str> = Vec::new();
    for part in rest.split('-') {
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if digits && part.len() == 8 {
            // The date of a snapshot, which the screen leaves out.
            continue;
        }
        if digits {
            version.push(part);
        } else if !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            let mut chars = part.chars();
            family.extend(
                chars
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()),
            );
        } else {
            return id.to_owned();
        }
    }
    if family.is_empty() {
        return id.to_owned();
    }
    let mut name = family.join(" ");
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    name
}

/// What Claude Code says when the advisor would not advise, in its warning
/// colour.
pub const ADVISOR_DECLINED: &str = "Advisor declined to advise on this request";

/// What an advisor call came to, and whether it failed: the advice is
/// encrypted, for Claude Code too.
pub(super) fn advisor_result(content: Option<&Value>) -> Option<(String, bool)> {
    let content = content?.as_object()?;
    Some(match string(content, "type") {
        Some("advisor_tool_result_error") => {
            let code = string(content, "error_code")
                .map(|code| format!(" ({code})"))
                .unwrap_or_default();
            (format!("Advisor unavailable{code}"), true)
        }
        Some("advisor_declined_result") => (ADVISOR_DECLINED.to_owned(), false),
        _ => (
            "Advisor has reviewed the conversation and will apply the feedback".to_owned(),
            false,
        ),
    })
}

/// The name of Claude Code's built-in agent that fetches web pages, which
/// stands in for `WebFetch` where a session has no such tool of its own.
const WEB_FETCH_AGENT: &str = "web-fetch";

/// What Claude Code calls a call to its web-fetch agent: its main view
/// draws one as it draws a fetch, "● Fetch(https://…)", on a line of its
/// own (2.1.335).
pub const WEB_FETCH_NAME: &str = "Fetch";

/// The start of the notes Claude Code adds after an agent's report.
const HARNESS_NOTE: &str = "[Harness note, not part of the agent's report: ";

/// Whether a call is to Claude Code's web-fetch agent.
pub(super) fn is_web_fetch(name: &str, input: Option<&Value>) -> bool {
    matches!(name, "Agent" | "Task")
        && input
            .and_then(Value::as_object)
            .and_then(|fields| string(fields, "subagent_type"))
            == Some(WEB_FETCH_AGENT)
}

/// The first web address in `text`, as Claude Code picks one to name a
/// fetch by: from "http://" or "https://" up to a space, a quote, an angle
/// bracket, a backslash, "…" or a control character, less the punctuation
/// that ends a sentence and a closing bracket opened before the address.
pub(super) fn first_url(text: &str) -> Option<String> {
    // JavaScript's `\s`, which the CLI's pattern stops at.
    let stops = |c: char| {
        matches!(
            c,
            '"' | '\'' | '<' | '>' | '\\' | '…' | '\u{0}'..=' ' | '\u{a0}' | '\u{1680}'
                | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}'
                | '\u{3000}' | '\u{feff}'
        )
    };
    let mut from = 0;
    while let Some(at) = text[from..].find("http") {
        let start = from + at;
        let rest = &text[start + 4..];
        if let Some(after) = rest
            .strip_prefix("s://")
            .or_else(|| rest.strip_prefix("://"))
        {
            let len = after.find(stops).unwrap_or(after.len());
            if len > 0 {
                let end = text.len() - after.len() + len;
                return Some(url_without_trail(&text[start..end]));
            }
        }
        from = start + 4;
    }
    None
}

/// An address without the "." or ")" after it that belongs to the words
/// around it.
fn url_without_trail(url: &str) -> String {
    let mut url = url.to_owned();
    while let Some(last) = url.chars().last() {
        if ".,;:!?".contains(last) {
            url.pop();
            continue;
        }
        let open = match last {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ => break,
        };
        let opened = url.chars().filter(|&c| c == open).count();
        let closed = url.chars().filter(|&c| c == last).count();
        if closed <= opened {
            break;
        }
        url.pop();
    }
    url
}

/// The address Claude Code's main view names a call to its web-fetch agent
/// by: the first in its prompt, else in its description. Without one it
/// shows the description, as for any agent.
fn web_fetch_url(fields: &Object) -> Option<String> {
    given(fields, "prompt")
        .and_then(first_url)
        .or_else(|| given(fields, "description").and_then(first_url))
}

/// What Claude Code's main view shows under a call to its web-fetch agent
/// once it has come back: "Received 5.5KB", the size of the agent's report
/// without the notes Claude Code adds after it, or "Fetching in background"
/// for one sent there. `None` for one that failed, whose error shows.
pub(super) fn web_fetch_result(result: Option<&Value>) -> Option<String> {
    let result = result?.as_object()?;
    match string(result, "status")? {
        "async_launched" => return Some("Fetching in background".to_owned()),
        "completed" => {}
        _ => return None,
    }
    let mut parts: Vec<&str> = objects(result.get("content"))?
        .into_iter()
        .filter_map(|part| string(part, "text"))
        .collect();
    // The note on files saved, and the one on a report cut short before it.
    let saved = format!("{HARNESS_NOTE}WebFetch saved ");
    if parts.last().is_some_and(|last| last.starts_with(&saved)) {
        parts.pop();
        if parts
            .last()
            .is_some_and(|last| last.starts_with(HARNESS_NOTE))
        {
            parts.pop();
        }
    }
    let bytes: usize = parts.iter().map(|part| part.len()).sum();
    Some(format!("Received {}", size(bytes as i64)))
}

/// A tool call's input as its row keeps it: the argument that says what it
/// did, with what Claude Code shows beside it in its detailed view (a
/// Read's lines, a Fetch's prompt). A call to the web-fetch agent puts the
/// address its line shows first, then what an agent's row keeps.
pub(super) fn tool_input(name: &str, input: Option<&Value>) -> String {
    let agent = agent_input(name, input);
    if !is_web_fetch(name, input) {
        return agent;
    }
    match input.and_then(Value::as_object).and_then(web_fetch_url) {
        Some(url) if agent.is_empty() => url,
        Some(url) => format!("{url}\n{agent}"),
        None => agent,
    }
}

fn agent_input(name: &str, input: Option<&Value>) -> String {
    let mut text = input_summary(input);
    let Some(fields) = input.and_then(Value::as_object) else {
        return text;
    };
    match name {
        "Read" => {
            let offset = int_value(fields, "offset");
            let limit = int_value(fields, "limit");
            if let Some(pages) = given(fields, "pages") {
                text.push_str(&format!(" · pages {pages}"));
            } else if offset.is_some() || limit.is_some() {
                let first = offset.unwrap_or(1);
                match limit {
                    Some(limit) => {
                        text.push_str(&format!(" · lines {first}-{}", first + limit - 1))
                    }
                    None => text.push_str(&format!(" · from line {first}")),
                }
            }
        }
        "WebFetch" => {
            if let Some(prompt) = given(fields, "prompt")
                && !text.is_empty()
            {
                text.push('\n');
                text.push_str(&whole(prompt));
            }
        }
        "Agent" | "Task" => {
            // Its detailed view shows the whole prompt under the description.
            if let Some(prompt) = given(fields, "prompt").map(whole)
                && !text.is_empty()
                && text != prompt
            {
                text.push_str("\n\nPrompt:\n");
                text.push_str(&prompt);
            }
        }
        _ => {}
    }
    text
}

/// What Claude Code shows under a call in place of what the model was told:
/// an edit's diff ("Added 1 line, removed 1 line"), the lines a Write wrote,
/// the size of an image or PDF read. `None` keeps the output.
pub(super) fn shown_result(
    call: Option<&ShownCall>,
    result: Option<&Value>,
    output: &str,
) -> Option<String> {
    let result = result.and_then(Value::as_object);
    if output.is_empty()
        && let Some(result) = result
        && let Some(file) = result.get("file").and_then(Value::as_object)
    {
        let original = int_value(file, "originalSize").unwrap_or(0);
        match string(result, "type") {
            Some("image") => return Some(format!("Read image ({})", size(original))),
            Some("pdf") => return Some(format!("Read PDF ({})", size(original))),
            _ => {}
        }
    }
    if let Some(result) = result
        && string(result, "status") == Some("completed")
        && let Some(uses) = int_value(result, "totalToolUseCount")
    {
        // A subagent's end: "Done (5 tool uses · 45.8k tokens · 27s)", then what it said.
        let mut parts = vec![count(uses, "tool use")];
        if let Some(tokens) = int_value(result, "totalTokens") {
            parts.push(format!("{} tokens", compact(tokens)));
        }
        if let Some(ms) = result.get("totalDurationMs").and_then(Value::as_f64) {
            parts.push(duration(ms));
        }
        let said = if output.is_empty() {
            String::new()
        } else {
            format!("\n\n{output}")
        };
        return Some(format!("Done ({}){said}", parts.join(" · ")));
    }
    // Without the call (a line read alone), the result says what it was: a
    // patch, or a file created.
    let derived;
    let call = match call {
        Some(call) => call,
        None => {
            derived = call_from_result(result?)?;
            &derived
        }
    };
    let hunks = result
        .and_then(|r| objects(r.get("structuredPatch")))
        .unwrap_or_default();
    if call.name == "Write" && hunks.is_empty() {
        let content = result
            .and_then(|r| string(r, "content"))
            .or_else(|| call.arg("content"))
            .unwrap_or("");
        let path = call
            .arg("file_path")
            .or_else(|| result.and_then(|r| string(r, "filePath")))
            .unwrap_or("");
        let mut lines: Vec<&str> = content.split('\n').collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        let width = lines.len().to_string().len();
        let mut out = vec![format!(
            "Wrote {} to {path}",
            count(lines.len() as i64, "line")
        )];
        out.extend(
            lines
                .iter()
                .enumerate()
                .map(|(n, line)| format!("{:>width$} {line}", n + 1)),
        );
        return Some(out.join("\n"));
    }
    if !hunks.is_empty() {
        return Some(diff(&hunks));
    }
    // Older logs keep no patch: the strings the edit swapped.
    let old = call.arg("old_string").or_else(|| call.arg("old_str"))?;
    let new = call.arg("new_string").or_else(|| call.arg("new_str"))?;
    let split = |text: &str| -> Vec<String> {
        if text.is_empty() {
            Vec::new()
        } else {
            text.split('\n').map(str::to_owned).collect()
        }
    };
    let removed = split(old);
    let added = split(new);
    let mut out = vec![change_summary(added.len(), removed.len())];
    out.extend(removed.iter().map(|line| format!("-{line}")));
    out.extend(added.iter().map(|line| format!("+{line}")));
    Some(out.join("\n"))
}

/// The edit or write a `toolUseResult` came from, when it says.
fn call_from_result(result: &Object) -> Option<ShownCall> {
    let path = string(result, "filePath").unwrap_or("").to_owned();
    let mut input = HashMap::from([("file_path".to_owned(), path)]);
    if string(result, "type") == Some("create")
        && let Some(content) = string(result, "content")
    {
        input.insert("content".into(), content.to_owned());
        return Some(ShownCall {
            name: "Write".into(),
            input,
        });
    }
    let patched = result
        .get("structuredPatch")
        .and_then(Value::as_array)
        .is_some_and(|hunks| !hunks.is_empty());
    if !patched && string(result, "oldString").is_none() {
        return None;
    }
    for (from, to) in [("oldString", "old_string"), ("newString", "new_string")] {
        if let Some(text) = string(result, from) {
            input.insert(to.into(), text.to_owned());
        }
    }
    Some(ShownCall {
        name: "Edit".into(),
        input,
    })
}

/// "Added 1 line, removed 1 line".
fn change_summary(added: usize, removed: usize) -> String {
    let mut parts = Vec::new();
    if added > 0 {
        parts.push(format!("Added {}", count(added as i64, "line")));
    }
    if removed > 0 {
        let verb = if parts.is_empty() {
            "Removed"
        } else {
            "removed"
        };
        parts.push(format!("{verb} {}", count(removed as i64, "line")));
    }
    if parts.is_empty() {
        "No changes".to_owned()
    } else {
        parts.join(", ")
    }
}

/// A structured patch as Claude Code draws it: each line numbered, "-" for
/// a line taken out, "+" for one put in, "…" between hunks.
fn diff(hunks: &[&Object]) -> String {
    let mut rows: Vec<(i64, char, &str)> = Vec::new();
    let mut added = 0;
    let mut removed = 0;
    let mut gaps = HashSet::new();
    for (index, hunk) in hunks.iter().enumerate() {
        if index > 0 {
            gaps.insert(rows.len());
        }
        let mut old = int_value(hunk, "oldStart").unwrap_or(1);
        let mut new = int_value(hunk, "newStart").unwrap_or(1);
        for line in strings(hunk.get("lines")).unwrap_or_default() {
            let mut chars = line.chars();
            let sign = chars.next().unwrap_or(' ');
            let text = chars.as_str();
            match sign {
                '-' => {
                    rows.push((old, '-', text));
                    old += 1;
                    removed += 1;
                }
                '+' => {
                    rows.push((new, '+', text));
                    new += 1;
                    added += 1;
                }
                '\\' => {}
                _ => {
                    rows.push((new, ' ', text));
                    old += 1;
                    new += 1;
                }
            }
        }
    }
    let width = rows
        .iter()
        .map(|row| row.0)
        .max()
        .unwrap_or(0)
        .to_string()
        .len();
    let mut out = vec![change_summary(added, removed)];
    for (index, (number, sign, text)) in rows.iter().enumerate() {
        if gaps.contains(&index) {
            out.push(format!("{:width$} …", ""));
        }
        out.push(format!("{number:>width$} {sign}{text}"));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_takes_the_verb_and_clock_claude_code_gives_it() {
        assert_eq!(turn_verb("3f0c2a5e-7d41-4b8e-9a10-5c6d7e8f9a0b"), "Brewed");
        assert_eq!(duration(0.0), "0s");
        assert_eq!(duration(59_999.0), "59s");
        assert_eq!(duration(62_000.0), "1m 2s");
        assert_eq!(duration(119_600.0), "2m 0s");
        assert_eq!(duration(3_725_000.0), "1h 2m 5s");
        assert_eq!(duration(3_599_700.0), "1h 0m 0s");
        assert_eq!(duration(183_840_000.0), "2d 3h 4m");
    }

    #[test]
    fn sizes_and_counts_read_as_claude_code_writes_them() {
        assert_eq!(size(70), "70 bytes");
        assert_eq!(size(1024), "1KB");
        assert_eq!(size(367_492), "358.9KB");
        assert_eq!(size(3 * 1024 * 1024), "3MB");
        assert_eq!(compact(999), "999");
        assert_eq!(compact(5000), "5k");
        assert_eq!(compact(1_200_000), "1.2m");
        assert_eq!(most_significant(7_300_000.0), "2h");
    }

    #[test]
    fn a_patch_with_two_hunks_marks_the_gap() {
        let patch: Value = serde_json::json!([
            {"oldStart": 1, "newStart": 1, "lines": ["-a", "+b"]},
            {"oldStart": 100, "newStart": 100, "lines": [" c", "+d", "\\ No newline at end of file"]}
        ]);
        let hunks = objects(Some(&patch)).unwrap();
        assert_eq!(
            diff(&hunks),
            "Added 2 lines, removed 1 line\n  1 -a\n  1 +b\n    …\n100  c\n101 +d"
        );
    }

    #[test]
    fn a_hook_on_stop_is_left_to_the_stop_summary() {
        let attachment: Value = serde_json::json!({
            "type": "hook_non_blocking_error", "hookName": "Stop", "hookEvent": "Stop", "stderr": "x"
        });
        assert_eq!(attachment_note(attachment.as_object().unwrap()), None);
        let decision: Value = serde_json::json!({
            "type": "hook_permission_decision", "decision": "deny", "hookEvent": "PreToolUse"
        });
        assert_eq!(
            attachment_note(decision.as_object().unwrap()).as_deref(),
            Some("Denied by PreToolUse hook")
        );
    }
}
