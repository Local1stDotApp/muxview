// Port of agent/AgentSetupSummary.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;
use std::cmp::Ordering;

/// What the Setup tab shows next to its rows, read with one `exec`: how many
/// skills, subagents, commands, notes and rules there are, the settings file,
/// and the installed plugins.
///
/// Kotlin compares the byte arrays by content in a hand-written `equals`;
/// the derived equality here does the same.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentSetupSummary {
    pub counts: IndexMap<AgentDocumentKind, i32>,
    /// Skills synced from the account (Claude Code), counted apart: they are
    /// read only.
    pub synced_skills: i32,
    /// `settings.json` (Claude Code) or `config.toml` (Codex), as written.
    pub settings: Option<Vec<u8>>,
    /// `plugins/installed_plugins.json` (Claude Code).
    pub installed_plugins: Option<Vec<u8>>,
    /// Codex reads `AGENTS.override.md` instead of `AGENTS.md` when it has
    /// text.
    pub codex_override: bool,
    /// Codex's plugins, as installed under `plugins/cache`.
    pub codex_plugins: Vec<CodexPlugin>,
}

impl AgentSetupSummary {
    pub const DONE_MARKER: &str = "xf-done";

    /// Settings files are small; this only bounds a broken one.
    pub const FILE_BYTES: i32 = 256 * 1024;
    pub const PLUGIN_BYTES: i32 = 32 * 1024;

    pub fn count(&self, kind: AgentDocumentKind) -> i32 {
        self.counts.get(&kind).copied().unwrap_or(0)
    }

    pub fn command(home: &AgentHome) -> String {
        let root = AgentShell::quote(&home.path);
        let mut lines: Vec<String> = vec![
            format!("r={root}"),
            // Globs that match nothing stay literal; `[ -f ]` drops them.
            r#"c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }"#
                .to_string(),
            r#"echo "xf-count skill $(c "$r"/skills/*/SKILL.md)""#.to_string(),
        ];
        match home.kind {
            AgentKind::Claude => lines.extend([
                r#"echo "xf-count synced $(c "$r"/skills/synced/*/*/SKILL.md)""#.to_string(),
                r#"echo "xf-count subagent $(find "$r"/agents -type f -name '*.md' 2>/dev/null | wc -l)""#.to_string(),
                r#"echo "xf-count command $(find "$r"/commands -type f -name '*.md' 2>/dev/null | wc -l)""#.to_string(),
                r#"echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)""#.to_string(),
                // MEMORY.md is the index of the notes beside it, not a note.
                r#"m=0; for f in "$r"/projects/*/memory/*.md; do [ -f "$f" ] || continue; case "$f" in */MEMORY.md) ;; *) m=$((m+1)) ;; esac; done; echo "xf-count memory $m""#.to_string(),
                Self::file("settings", r#""$r"/settings.json"#),
                Self::file("plugins", r#""$r"/plugins/installed_plugins.json"#),
            ]),
            AgentKind::Grok => lines.extend([
                r#"echo "xf-count subagent $(c "$r"/agents/*.md)""#.to_string(),
                r#"echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)""#.to_string(),
                Self::file("settings", r#""$r"/config.toml"#),
            ]),
            AgentKind::Agy => lines.push(Self::file("settings", r#""$r"/settings.json"#)),
            AgentKind::Codex => {
                // A non-empty AGENTS.override.md is read instead of AGENTS.md.
                lines.push(r#"[ -s "$r"/AGENTS.override.md ] && echo xf-override"#.to_string());
                // Codex's memories: Markdown it writes from past threads.
                lines.push(
                    r#"echo "xf-count memory $(find "$r"/memories -type f -name '*.md' 2>/dev/null | wc -l)""#.to_string(),
                );
                lines.push(Self::file("settings", r#""$r"/config.toml"#));
                // plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json
                lines.push(format!(
                    r#"for f in "$r"/plugins/cache/*/*/*/.codex-plugin/plugin.json; do [ -f "$f" ] || continue; echo "xf-plugin $f"; head -c {} "$f"; echo; echo xf-plugin-end; done"#,
                    Self::PLUGIN_BYTES
                ));
            }
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// The file between markers; `xf-none` when it does not exist.
    fn file(name: &str, path: &str) -> String {
        format!(
            r#"if [ -f {path} ]; then echo "xf-file {name}"; head -c {} {path}; echo; echo xf-file-end; else echo "xf-none {name}"; fi"#,
            Self::FILE_BYTES
        )
    }

    /// `None` when the output never reached the end marker.
    pub fn parse(output: &str) -> Option<AgentSetupSummary> {
        let mut counts: IndexMap<AgentDocumentKind, i32> = IndexMap::new();
        let mut synced_skills = 0;
        let mut settings: Option<Vec<u8>> = None;
        let mut installed_plugins: Option<Vec<u8>> = None;
        let mut codex_override = false;
        let mut complete = false;
        let mut file: Option<String> = None;
        let mut plugin: Option<String> = None;
        let mut plugins: Vec<CodexPlugin> = Vec::new();
        let mut collected: Vec<&str> = Vec::new();
        // Every "\n" ends a line, CRLF included (as on iOS since it split by scalar).
        for raw in output.split('\n') {
            if let Some(path) = &plugin {
                if raw == "xf-plugin-end" || raw == "xf-plugin-end\r" {
                    if let Some(found) = CodexPlugin::from_manifest(&collected.join("\n"), path) {
                        plugins.push(found);
                    }
                    plugin = None;
                    collected.clear();
                } else {
                    collected.push(raw);
                }
                continue;
            }
            if let Some(name) = &file {
                if raw == "xf-file-end" || raw == "xf-file-end\r" {
                    // The newline `echo` adds after the file is the one this split
                    // consumed; what was collected is the file as written.
                    let data = collected.join("\n").into_bytes();
                    if name == "settings" {
                        settings = Some(data.clone());
                    }
                    if name == "plugins" {
                        installed_plugins = Some(data);
                    }
                    file = None;
                    collected.clear();
                } else {
                    collected.push(raw);
                }
                continue;
            }
            let line = raw.trim_matches(AgentText::is_space_or_newline);
            if line == Self::DONE_MARKER {
                complete = true;
            } else if line == "xf-override" {
                codex_override = true;
            } else if let Some(end) = AgentText::prefix_end(line, "xf-plugin ") {
                plugin = Some(line[end..].to_string());
            } else if let Some(end) = AgentText::prefix_end(line, "xf-file ") {
                file = Some(line[end..].to_string());
            } else if AgentText::has_prefix(line, "xf-count ") {
                let parts = AgentText::split(line, ' ', true);
                if parts.len() != 3 {
                    continue;
                }
                // Swift's Int is 64 bits; a count past i32::MAX is dropped here.
                let Some(count) =
                    AgentText::integer(parts[2]).and_then(|count| i32::try_from(count).ok())
                else {
                    continue;
                };
                if parts[1] == "synced" {
                    synced_skills = count;
                } else if let Some(kind) = AgentDocumentKind::from_raw(parts[1]) {
                    counts.insert(kind, count);
                }
            }
        }
        if !complete {
            return None;
        }
        Some(AgentSetupSummary {
            counts,
            synced_skills,
            settings,
            installed_plugins,
            codex_override,
            codex_plugins: CodexPlugin::newest(&plugins),
        })
    }
}

/// A plugin Codex installed, from its `.codex-plugin/plugin.json`. Codex
/// manages them itself (`/plugins`); the Setup tab lists them. Mirrors
/// `CodexPlugin` on iOS.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexPlugin {
    /// `name` in the manifest.
    pub name: String,
    /// `interface.displayName`, else the name.
    pub display_name: String,
    /// `interface.shortDescription`, else `description`.
    pub summary: Option<String>,
    pub version: Option<String>,
    /// The marketplace folder it came from (`openai-curated-remote`).
    pub marketplace: String,
    /// The plugin's folder, the version's one.
    pub folder: String,
}

impl CodexPlugin {
    /// `path` is `…/plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json`.
    pub fn from_manifest(manifest: &str, path: &str) -> Option<CodexPlugin> {
        let root = Json::parse(manifest).ok()?;
        root.as_obj()?;
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        if parts.len() < 5 {
            return None;
        }
        let text = |value: Option<&JsonVal>| -> Option<String> {
            value
                .and_then(JsonVal::as_str)
                .map(kt::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        let folder = kt::substring_before_last(kt::substring_before_last(path, "/"), "/");
        let name = text(root.get("name")).unwrap_or_else(|| parts[parts.len() - 4].to_string());
        let face = root.get("interface");
        Some(CodexPlugin {
            display_name: text(face.and_then(|face| face.get("displayName")))
                .unwrap_or_else(|| name.clone()),
            summary: text(face.and_then(|face| face.get("shortDescription")))
                .or_else(|| text(root.get("description"))),
            version: Some(
                text(root.get("version")).unwrap_or_else(|| parts[parts.len() - 3].to_string()),
            ),
            marketplace: parts[parts.len() - 5].to_string(),
            folder: folder.to_string(),
            name,
        })
    }

    /// One per plugin: the cache may keep an older version beside the new one.
    pub fn newest(plugins: &[CodexPlugin]) -> Vec<CodexPlugin> {
        let mut best: IndexMap<String, CodexPlugin> = IndexMap::new();
        for plugin in plugins {
            let key = format!("{}/{}", plugin.marketplace, plugin.name);
            if let Some(kept) = best.get(&key) {
                let order = Self::compare_versions(
                    kept.version.as_deref().unwrap_or(""),
                    plugin.version.as_deref().unwrap_or(""),
                );
                if order != Ordering::Less {
                    continue;
                }
            }
            best.insert(key, plugin.clone());
        }
        let mut newest: Vec<CodexPlugin> = best.into_values().collect();
        newest.sort_by(|a, b| case_insensitive_order(&a.display_name, &b.display_name));
        newest
    }

    /// As Swift's `.numeric` compare: runs of digits by their value. Kotlin
    /// returns an `Int` of the same sign.
    pub fn compare_versions(a: &str, b: &str) -> Ordering {
        let pa = version_runs(a);
        let pb = version_runs(b);
        // Kotlin tests the first UTF-16 unit with `Char.isDigit()`, which
        // takes a digit of any script; half of a surrogate pair is none.
        let starts_with_digit = |run: &str| {
            run.chars()
                .next()
                .is_some_and(|first| (first as u32) <= 0xFFFF && kt::is_digit(first))
        };
        for (x, y) in pa.iter().zip(pb.iter()) {
            let order = if starts_with_digit(x) && starts_with_digit(y) {
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                kt::utf16_len(x)
                    .cmp(&kt::utf16_len(y))
                    .then_with(|| kt::compare_utf16(x, y))
            } else {
                kt::compare_utf16(x, y)
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        pa.len().cmp(&pb.len())
    }
}

/// What `Regex("\\d+|\\D+").findAll` finds: runs of ASCII digits (Java's
/// `\d`) and runs of everything else.
fn version_runs(text: &str) -> Vec<&str> {
    let mut runs = Vec::new();
    let mut start = 0;
    let mut digits = None;
    for (at, ch) in text.char_indices() {
        let digit = ch.is_ascii_digit();
        if digits.is_some_and(|run| run != digit) {
            runs.push(&text[start..at]);
            start = at;
        }
        digits = Some(digit);
    }
    if start < text.len() {
        runs.push(&text[start..]);
    }
    runs
}

/// Java's `String.CASE_INSENSITIVE_ORDER` as the JDK (16 and later) has it:
/// UTF-16 units compared through `Character.toUpperCase` and then
/// `Character.toLowerCase`, a surrogate pair as one code point, and then
/// the lengths in units. Android's runtime compares the units of a pair one
/// by one instead, which orders a few characters above U+FFFF differently.
fn case_insensitive_order(a: &str, b: &str) -> Ordering {
    let a: Vec<u16> = a.encode_utf16().collect();
    let b: Vec<u16> = b.encode_utf16().collect();
    let (mut k1, mut k2) = (0, 0);
    while k1 < a.len() && k2 < b.len() {
        let (cp1, cp2) = (u32::from(a[k1]), u32::from(b[k2]));
        if cp1 != cp2 && compare_code_point_ci(cp1, cp2) != 0 {
            let (cp1, pair1) = code_point_including(&a, k1);
            if pair1 {
                k1 += 1;
            }
            let (cp2, pair2) = code_point_including(&b, k2);
            if pair2 {
                k2 += 1;
            }
            let diff = compare_code_point_ci(cp1, cp2);
            if diff != 0 {
                return diff.cmp(&0);
            }
        }
        k1 += 1;
        k2 += 1;
    }
    a.len().cmp(&b.len())
}

fn compare_code_point_ci(cp1: u32, cp2: u32) -> i64 {
    let map =
        |cp: u32, case: fn(char) -> char| char::from_u32(cp).map_or(cp, |ch| u32::from(case(ch)));
    let (upper1, upper2) = (map(cp1, kt::uppercase_char), map(cp2, kt::uppercase_char));
    if upper1 == upper2 {
        return 0;
    }
    // Conversion to uppercase does not work properly for the Georgian
    // alphabet, so the JDK makes one last check in lowercase.
    let (lower1, lower2) = (
        map(upper1, kt::lowercase_char),
        map(upper2, kt::lowercase_char),
    );
    i64::from(lower1) - i64::from(lower2)
}

/// The JDK's `codePointIncluding`: the code point at `index`, a surrogate
/// pair joined; true when the pair starts at `index`, so the caller steps
/// over its second unit.
fn code_point_including(units: &[u16], index: usize) -> (u32, bool) {
    let unit = units[index];
    if (0xDC00..=0xDFFF).contains(&unit) {
        if index > 0 && (0xD800..=0xDBFF).contains(&units[index - 1]) {
            return (to_code_point(units[index - 1], unit), false);
        }
    } else if (0xD800..=0xDBFF).contains(&unit)
        && index + 1 < units.len()
        && (0xDC00..=0xDFFF).contains(&units[index + 1])
    {
        return (to_code_point(unit, units[index + 1]), true);
    }
    (u32::from(unit), false)
}

fn to_code_point(high: u16, low: u16) -> u32 {
    0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
}

/// The top-level keys of Codex's `config.toml` that the Setup tab edits:
/// `model`, `approval_policy` and `sandbox_mode`. Only the key's own line is
/// touched; tables, comments and every other key stay as written.
pub struct CodexConfigToml;

impl CodexConfigToml {
    pub const MODEL: &str = "model";
    pub const APPROVAL_POLICY: &str = "approval_policy";
    pub const SANDBOX_MODE: &str = "sandbox_mode";

    /// `approval_policy` values Codex loads. `untrusted` stops Codex from
    /// loading its config, and `on-failure` is read as `on-request`.
    pub const APPROVAL_POLICIES: &[&str] = &["on-request", "never"];

    /// `sandbox_mode` values, as Codex writes them.
    pub const SANDBOX_MODES: &[&str] = &["read-only", "workspace-write", "danger-full-access"];

    /// The form may set this key: it is missing or a plain string, no
    /// `[key]` table spells it out, and (for the sandbox) no
    /// `default_permissions` overrides it.
    pub fn editable(key: &str, text: &str) -> bool {
        let lines: Vec<&str> = text.split('\n').collect();
        let table = format!("[{key}]");
        let dotted = format!("[{key}.");
        if lines
            .iter()
            .map(|line| AgentText::trim_spaces(line))
            .filter(|line| AgentText::has_prefix(line, "["))
            .any(|line| AgentText::has_prefix(line, &table) || AgentText::has_prefix(line, &dotted))
        {
            return false;
        }
        if key == Self::SANDBOX_MODE && Self::key_line("default_permissions", &lines).is_some() {
            return false;
        }
        if Self::key_line(key, &lines).is_none() {
            return true;
        }
        Self::value(key, text).is_some()
    }

    /// A top-level string value; `None` when the key is missing or not a
    /// plain string.
    pub fn value(key: &str, text: &str) -> Option<String> {
        let lines: Vec<&str> = text.split('\n').collect();
        let line = lines[Self::key_line(key, &lines)?];
        let equals = AgentText::first_index(line, '=')?;
        // The character found is the one-byte `=` itself.
        Self::parse_string(&line[equals + 1..])
    }

    /// Sets a top-level key to a string, or removes it when `value` is
    /// `None`. A new key goes after the last top-level line, before the first
    /// table.
    pub fn setting(key: &str, value: Option<&str>, text: &str) -> String {
        // Foundation's `components(separatedBy: "\n")`: the "\n" of a CRLF splits too.
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let crlf = lines[0].ends_with('\r');
        let line = value.map(|value| {
            format!(
                "{key} = {}{}",
                Self::encode(value),
                if crlf { "\r" } else { "" }
            )
        });
        if let Some(index) = Self::key_line(key, &lines) {
            match line {
                Some(line) => lines[index] = line,
                None => {
                    lines.remove(index);
                }
            }
            return lines.join("\n");
        }
        let Some(line) = line else {
            return text.to_string();
        };
        if text.trim_matches(AgentText::is_space_or_newline).is_empty() {
            return line + "\n";
        }
        // After the last top-level key, before the first table; a comment that
        // introduces the first table stays with it.
        let table_start = lines
            .iter()
            .position(|line| Self::is_table_header(line))
            .unwrap_or(lines.len());
        let mut insert_at = 0;
        for (at, raw) in lines.iter().enumerate().take(table_start) {
            // With newlines: a CRLF file's blank lines are a lone "\r".
            let trimmed = raw.trim_matches(AgentText::is_space_or_newline);
            if !trimmed.is_empty() && !AgentText::has_prefix(trimmed, "#") {
                insert_at = at + 1;
            }
        }
        lines.insert(insert_at, line);
        lines.join("\n")
    }

    /// The line of a top-level `key = …`, before any `[table]`: an index
    /// into `lines`, so a `usize` where Kotlin has an `Int`.
    pub fn key_line(key: &str, lines: &[impl AsRef<str>]) -> Option<usize> {
        for (index, raw) in lines.iter().enumerate() {
            let raw = raw.as_ref();
            if Self::is_table_header(raw) {
                return None;
            }
            let line = AgentText::trim_spaces(raw);
            let Some(end) = AgentText::prefix_end(line, key) else {
                continue;
            };
            let rest = &line[end..];
            let after = &rest[AgentText::indent_count(rest)..];
            if AgentText::same(AgentText::first(after), "=") {
                return Some(index);
            }
            // A quoted key, `"model" = …`, is rare; leave it to the file.
        }
        None
    }

    fn is_table_header(line: &str) -> bool {
        AgentText::has_prefix(AgentText::trim_spaces(line), "[")
    }

    /// `"basic"` or `'literal'`, with a trailing `# comment` allowed.
    pub fn parse_string(raw: &str) -> Option<String> {
        let text = AgentText::trim_spaces(raw);
        if AgentText::has_prefix(text, "'''") || AgentText::has_prefix(text, "\"\"\"") {
            return None;
        }
        if let Some(start) = AgentText::prefix_end(text, "'") {
            let rest = &text[start..];
            let end = AgentText::first_index(rest, '\'')?;
            return Some(rest[..end].to_string());
        }
        if !AgentText::has_prefix(text, "\"") {
            return None;
        }
        let scalars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut index = 1;
        let mut next = || {
            let scalar = scalars.get(index).copied();
            if scalar.is_some() {
                index += 1;
            }
            scalar
        };
        while let Some(scalar) = next() {
            match scalar {
                '"' => return Some(out),
                '\\' => match next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{C}'),
                    escaped @ ('u' | 'U') => {
                        let mut hex = String::new();
                        for _ in 0..if escaped == 'u' { 4 } else { 8 } {
                            if let Some(digit) = next() {
                                hex.push(digit);
                            }
                        }
                        out.push(AgentText::scalar(&hex)?);
                    }
                    _ => return None,
                },
                _ => out.push(scalar),
            }
        }
        None
    }

    pub fn encode(value: &str) -> String {
        let mut out = String::from("\"");
        for scalar in value.chars() {
            match scalar {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                _ if scalar < '\u{20}' || scalar == '\u{7F}' => {
                    out.push_str(&format!("\\u{:04X}", scalar as u32))
                }
                _ => out.push(scalar),
            }
        }
        out.push('"');
        out
    }
}
