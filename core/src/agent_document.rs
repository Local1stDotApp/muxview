// Port of agent/AgentDocument.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;

/// A Markdown file with YAML front matter: how skills, subagents, commands
/// and memory notes are written. Only single-value keys are read and
/// written; everything else in the front matter stays exactly as written.
///
/// The Swift original is a value type; Kotlin's `copy()` is `clone()` here.
/// `Default` is Kotlin's constructor with every parameter left out;
/// [`AgentFrontmatterDocument::new`] takes the parts and
/// [`AgentFrontmatterDocument::from_text`] reads a file's text. `crlf` is
/// private, so other modules cannot build one from its fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentFrontmatterDocument {
    /// The lines between the two `---` fences, as written; `None` when the
    /// file has none.
    pub header: Option<Vec<String>>,
    /// The blank lines between the front matter and the text, as written. A
    /// form shows `body` without them, and they are written back unchanged.
    pub gap: String,
    pub body: String,
    /// The file's lines end in CRLF; new lines follow suit.
    crlf: bool,
}

impl AgentFrontmatterDocument {
    /// Kotlin's constructor from the parts. Its defaults are `None`, `""` and
    /// `""`, which [`Default`] also gives.
    pub fn new(header: Option<&[String]>, gap: &str, body: &str) -> Self {
        AgentFrontmatterDocument {
            header: header.map(<[String]>::to_vec),
            gap: gap.to_string(),
            body: body.to_string(),
            crlf: false,
        }
    }

    /// Kotlin's constructor from a file's text, renamed because Rust has no
    /// overloads.
    pub fn from_text(text: &str) -> Self {
        // Foundation's `components(separatedBy: "\n")`: the "\n" of a CRLF splits too.
        let lines: Vec<&str> = text.split('\n').collect();
        let crlf = lines[0].ends_with('\r');
        let close = if is_fence(lines[0]) {
            (1..lines.len()).find(|&at| is_fence(lines[at]))
        } else {
            None
        };
        let (header, rest) = match close {
            None => (None, text.to_string()),
            Some(close) => (
                Some(
                    lines[1..close]
                        .iter()
                        .map(|line| line.to_string())
                        .collect(),
                ),
                lines[close + 1..].join("\n"),
            ),
        };
        let (gap, body) = Self::split_gap(&rest);
        AgentFrontmatterDocument {
            header,
            gap,
            body,
            crlf,
        }
    }

    /// The file as it is written back.
    pub fn text(&self) -> String {
        let Some(header) = &self.header else {
            return format!("{}{}", self.gap, self.body);
        };
        let fence = if self.crlf { "---\r" } else { "---" };
        let mut lines: Vec<&str> = vec![fence];
        lines.extend(header.iter().map(String::as_str));
        lines.push(fence);
        format!("{}\n{}{}", lines.join("\n"), self.gap, self.body)
    }

    // Keys

    /// A key's value when it is a single string: plain, quoted, folded or
    /// literal. `None` when the key is missing or holds a list or a map.
    pub fn value(&self, key: &str) -> Option<String> {
        let header = self.header.as_ref()?;
        let range = Self::entry_range(key, header)?;
        let first = strip_cr(&header[range.start]);
        // The entry starts with `key:`, so the prefix is always there.
        let end = AgentText::prefix_end(first, &format!("{key}:"))?;
        let rest = AgentText::trim_spaces(&first[end..]);
        let more: Vec<&str> = header[range.start + 1..range.end]
            .iter()
            .map(|line| strip_cr(line))
            .collect();

        let indicator = AgentText::first(rest);
        if AgentText::same(indicator, "|") || AgentText::same(indicator, ">") {
            return Some(block(&more, AgentText::same(indicator, ">")));
        }
        if AgentText::has_prefix(rest, "\"") || AgentText::has_prefix(rest, "'") {
            // A quoted scalar may run over several lines; YAML folds them with spaces.
            let joined = std::iter::once(rest)
                .chain(more.iter().map(|line| AgentText::trim_spaces(line)))
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            return Some(if AgentText::has_prefix(rest, "\"") {
                double_quoted(&joined)
            } else {
                single_quoted(&joined)
            });
        }
        let continued: Vec<&str> = more
            .iter()
            .map(|line| AgentText::trim_spaces(line))
            .filter(|line| !line.is_empty())
            .collect();
        if rest.is_empty() {
            // `key:` then indented lines: a list or a map, unless it reads as text.
            let next = continued.first()?;
            if AgentText::has_prefix(next, "- ")
                || AgentText::same(next, "-")
                || starts_with_key(next)
            {
                return None;
            }
        }
        let words: Vec<&str> = std::iter::once(without_comment(rest))
            .chain(continued.iter().map(|line| without_comment(line)))
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            None
        } else {
            Some(words.join(" "))
        }
    }

    /// Sets a single-line value, or removes the key when `value` is `None`.
    /// `name` leads the front matter and `description` follows it.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        let mut lines: Vec<String> = self.header.clone().unwrap_or_default();
        let eol = if self.crlf { "\r" } else { "" };
        let line = value.map(|value| format!("{key}: {}{eol}", Self::encode(value)));
        if let Some(range) = Self::entry_range(key, &lines) {
            let start = range.start;
            lines.drain(range);
            if let Some(line) = line {
                lines.insert(start, line);
            }
        } else if let Some(line) = line {
            match key {
                "name" => lines.insert(0, line),
                "description" => {
                    let at = Self::entry_range("name", &lines).map_or(0, |range| range.end);
                    lines.insert(at, line);
                }
                _ => lines.push(line),
            }
        } else {
            return;
        }
        self.header = Some(lines);
    }

    /// The blank lines the text starts with, each with its newline, and the rest.
    pub fn split_gap(text: &str) -> (String, String) {
        let mut cut = 0;
        for (index, byte) in text.bytes().enumerate() {
            match byte {
                b'\n' => cut = index + 1,
                b' ' | b'\t' | b'\r' => {}
                _ => break,
            }
        }
        (text[..cut].to_string(), text[cut..].to_string())
    }

    /// The key's line and the indented lines that continue it. Kotlin's
    /// `IntRange` is the half-open `Range` here: `start..end` is Kotlin's
    /// `start until end`.
    pub fn entry_range(key: &str, lines: &[String]) -> Option<std::ops::Range<usize>> {
        let prefix = format!("{key}:");
        let start = lines
            .iter()
            .position(|line| AgentText::has_prefix(strip_cr(line), &prefix))?;
        let mut end = start + 1;
        let mut last_content = start + 1;
        while end < lines.len() {
            let line = strip_cr(&lines[end]);
            if AgentText::trim_spaces(line).is_empty() {
                end += 1;
                continue;
            }
            let first = AgentText::first(line);
            if first != " " && first != "\t" {
                break;
            }
            end += 1;
            last_content = end;
        }
        // Blank lines after the entry belong to the file, not to the key.
        Some(start..last_content)
    }

    /// Plain when YAML reads it back unchanged, double-quoted otherwise.
    pub fn encode(value: &str) -> String {
        if is_plain_safe(value) {
            return value.to_string();
        }
        let mut out = String::from("\"");
        for scalar in value.chars() {
            match scalar {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                _ if scalar < '\u{20}' || scalar == '\u{7F}' => {
                    out.push_str(&format!("\\x{:02X}", scalar as u32))
                }
                _ => out.push(scalar),
            }
        }
        out.push('"');
        out
    }

    /// Swift's `Double(text) != nil || Int(text) != nil`: a decimal or `0x`
    /// hexadecimal number, `inf`, `infinity`, or `nan` and `snan` with an
    /// optional `(digits)` or `(0xhex)` payload; any case for the words, an
    /// optional sign, and nothing around it. Every character it accepts is
    /// ASCII, so walking bytes gives the Kotlin's answers.
    pub fn reads_as_number(text: &str) -> bool {
        let rest = text
            .strip_prefix('+')
            .or_else(|| text.strip_prefix('-'))
            .unwrap_or(text)
            .as_bytes();
        if rest.eq_ignore_ascii_case(b"inf") || rest.eq_ignore_ascii_case(b"infinity") {
            return true;
        }
        let starts =
            |word: &[u8]| rest.len() >= word.len() && rest[..word.len()].eq_ignore_ascii_case(word);
        let word = if starts(b"snan") {
            4
        } else if starts(b"nan") {
            3
        } else {
            0
        };
        if word > 0 {
            let payload = &rest[word..];
            if payload.is_empty() {
                return true;
            }
            if payload.len() < 2 || !payload.starts_with(b"(") || !payload.ends_with(b")") {
                return false;
            }
            let inner = &payload[1..payload.len() - 1];
            return match inner.strip_prefix(b"0x") {
                Some(hex) => hex.iter().all(u8::is_ascii_hexdigit),
                None => inner.iter().all(u8::is_ascii_digit),
            };
        }
        let hex = rest.starts_with(b"0x");
        let digit = |byte: u8| {
            if hex {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        };
        let mut at = if hex { 2 } else { 0 };
        let mut digits = 0;
        while at < rest.len() && digit(rest[at]) {
            at += 1;
            digits += 1;
        }
        if at < rest.len() && rest[at] == b'.' {
            at += 1;
            while at < rest.len() && digit(rest[at]) {
                at += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return false;
        }
        let exponent: &[u8] = if hex { b"pP" } else { b"eE" };
        if at < rest.len() && exponent.contains(&rest[at]) {
            at += 1;
            if at < rest.len() && (rest[at] == b'+' || rest[at] == b'-') {
                at += 1;
            }
            let start = at;
            while at < rest.len() && rest[at].is_ascii_digit() {
                at += 1;
            }
            if at == start {
                return false;
            }
        }
        at == rest.len()
    }
}

const INDICATORS: &str = "-?:,[]{}#&*!|>'\"%@`";
const RESERVED: &[&str] = &[
    "true", "false", "yes", "no", "on", "off", "null", "~", "y", "n",
];

fn is_plain_safe(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let first = AgentText::first(value);
    if is_whitespace(first) || is_whitespace(AgentText::last(value)) {
        return false;
    }
    if INDICATORS
        .chars()
        .any(|indicator| AgentText::same(first, indicator.encode_utf8(&mut [0; 4])))
    {
        return false;
    }
    if AgentText::contains(value, ": ")
        || AgentText::contains(value, " #")
        || AgentText::has_suffix(value, ":")
    {
        return false;
    }
    if value.chars().any(|ch| ch < '\u{20}' || ch == '\u{7F}') {
        return false;
    }
    // Only ASCII letters lowercase to the reserved words' letters, so Rust's
    // lowercasing gives the same answer as Kotlin's here.
    if RESERVED.contains(&value.to_lowercase().as_str()) {
        return false;
    }
    !AgentFrontmatterDocument::reads_as_number(value)
}

/// Swift's `Character.isWhitespace`, which goes by the first scalar.
fn is_whitespace(character: &str) -> bool {
    character
        .chars()
        .next()
        .is_some_and(AgentText::is_whitespace)
}

fn is_fence(line: &str) -> bool {
    line.trim_matches(|ch| ch == ' ' || ch == '\t' || ch == '\r') == "---"
}

fn strip_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn without_comment(text: &str) -> &str {
    match AgentText::index_of(text, " #") {
        None => text,
        Some(at) => AgentText::trim_spaces(&text[..at]),
    }
}

/// Swift's `^[^\s:]+:(\s|$)`. Swift's regular expressions match whole
/// characters, so a colon with an accent on it is not a colon.
fn starts_with_key(text: &str) -> bool {
    let characters = AgentText::characters(text);
    let mut index = 0;
    while index < characters.len()
        && !is_whitespace(characters[index])
        && !AgentText::same(characters[index], ":")
    {
        index += 1;
    }
    if index == 0 || index == characters.len() || !AgentText::same(characters[index], ":") {
        return false;
    }
    index + 1 == characters.len() || is_whitespace(characters[index + 1])
}

/// `|` keeps line breaks, `>` folds lines into one paragraph.
fn block(lines: &[&str], folded: bool) -> String {
    let indent = lines
        .iter()
        .find(|line| !AgentText::trim_spaces(line).is_empty())
        .map_or(0, |line| AgentText::indent_count(line));
    let mut trimmed: Vec<&str> = lines
        .iter()
        .map(|line| &line[indent.min(AgentText::indent_count(line))..])
        .collect();
    while trimmed
        .last()
        .is_some_and(|line| AgentText::trim_spaces(line).is_empty())
    {
        trimmed.pop();
    }
    if !folded {
        return trimmed.join("\n");
    }
    let mut out = String::new();
    let mut previous_blank = true;
    for line in trimmed {
        if AgentText::trim_spaces(line).is_empty() {
            out.push('\n');
            previous_blank = true;
        } else {
            if !previous_blank {
                out.push(' ');
            }
            out.push_str(line);
            previous_blank = false;
        }
    }
    out
}

fn double_quoted(text: &str) -> String {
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
            '"' => return out,
            '\\' => {
                let Some(escaped) = next() else {
                    return out;
                };
                match escaped {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\u{0}'),
                    '"' | '\\' | '/' | ' ' => out.push(escaped),
                    'x' | 'u' | 'U' => {
                        let count = match escaped {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        };
                        let mut hex = String::new();
                        for _ in 0..count {
                            if let Some(digit) = next() {
                                hex.push(digit);
                            }
                        }
                        if let Some(decoded) = AgentText::scalar(&hex) {
                            out.push(decoded);
                        }
                    }
                    _ => out.push(escaped),
                }
            }
            _ => out.push(scalar),
        }
    }
    // No closing quote: what was written, read as text.
    out
}

fn single_quoted(text: &str) -> String {
    let characters = AgentText::characters(text);
    let characters = characters.get(1..).unwrap_or_default();
    let mut out = String::new();
    let mut index = 0;
    while index < characters.len() {
        if AgentText::same(characters[index], "'") {
            if index + 1 < characters.len() && AgentText::same(characters[index + 1], "'") {
                out.push('\'');
                index += 2;
                continue;
            }
            return out;
        }
        out.push_str(characters[index]);
        index += 1;
    }
    out
}

/// Front-matter files under an agent's folder that the Setup tab edits as
/// forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentDocumentKind {
    /// `skills/<name>/SKILL.md`
    Skill,
    /// `agents/<name>.md` (Claude Code)
    Subagent,
    /// `commands/**/<name>.md` (Claude Code, the older form of a skill)
    Command,
    /// `projects/<project>/memory/<note>.md` (Claude Code's auto memory);
    /// `memories/**/*.md` (the memories Codex writes from past threads)
    Memory,
    /// `rules/**/<name>.md` (Claude Code)
    Rule,
}

impl AgentDocumentKind {
    pub const ALL: [AgentDocumentKind; 5] = [
        AgentDocumentKind::Skill,
        AgentDocumentKind::Subagent,
        AgentDocumentKind::Command,
        AgentDocumentKind::Memory,
        AgentDocumentKind::Rule,
    ];

    pub fn raw_value(self) -> &'static str {
        match self {
            AgentDocumentKind::Skill => "skill",
            AgentDocumentKind::Subagent => "subagent",
            AgentDocumentKind::Command => "command",
            AgentDocumentKind::Memory => "memory",
            AgentDocumentKind::Rule => "rule",
        }
    }

    pub fn from_raw(raw: &str) -> Option<AgentDocumentKind> {
        AgentDocumentKind::ALL
            .into_iter()
            .find(|kind| kind.raw_value() == raw)
    }

    /// Folder under the agent's home.
    pub fn folder(self, agent: AgentKind) -> &'static str {
        if self == AgentDocumentKind::Memory && agent == AgentKind::Codex {
            "memories"
        } else {
            self.claude_folder()
        }
    }

    /// Folder under Claude Code's home. Kotlin's property `folder`, renamed
    /// because Rust has no overloads and `folder(agent)` keeps the name.
    pub fn claude_folder(self) -> &'static str {
        match self {
            AgentDocumentKind::Skill => "skills",
            AgentDocumentKind::Subagent => "agents",
            AgentDocumentKind::Command => "commands",
            AgentDocumentKind::Memory => "projects",
            AgentDocumentKind::Rule => "rules",
        }
    }

    /// New ones can be made from the app. Commands became skills, and memory
    /// notes and rules are Claude Code's to write.
    pub fn can_create(self) -> bool {
        self == AgentDocumentKind::Skill || self == AgentDocumentKind::Subagent
    }

    /// The front matter carries the name and the file is named after it.
    pub fn names_file(self) -> bool {
        self == AgentDocumentKind::Skill || self == AgentDocumentKind::Subagent
    }

    pub fn available(self, agent: AgentKind) -> bool {
        match agent {
            AgentKind::Claude => true,
            AgentKind::Codex => {
                self == AgentDocumentKind::Skill || self == AgentDocumentKind::Memory
            }
            // Grok Build reads `agents/<name>.md` and `rules/*.md` as Claude Code does.
            AgentKind::Grok => {
                self == AgentDocumentKind::Skill
                    || self == AgentDocumentKind::Subagent
                    || self == AgentDocumentKind::Rule
            }
            AgentKind::Agy => self == AgentDocumentKind::Skill,
        }
    }
}

/// One document as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentDocumentSummary {
    pub kind: AgentDocumentKind,
    /// The Markdown file.
    pub path: String,
    pub name: String,
    pub description: Option<String>,
    /// The first lines of the text, for files without a description.
    pub excerpt: Option<String>,
    /// Kept in step from elsewhere (a skill synced from the account); shown,
    /// not edited.
    pub read_only: bool,
    /// Memory: the project folder the note belongs to. Commands: the
    /// namespace.
    pub group: Option<String>,
}

impl AgentDocumentSummary {
    pub fn id(&self) -> &str {
        &self.path
    }

    /// What the item is on disk: a skill is its folder, the rest their file.
    pub fn item_path(&self) -> String {
        if self.kind == AgentDocumentKind::Skill {
            AgentPath::deleting_last_component(&self.path)
        } else {
            self.path.clone()
        }
    }
}

pub struct AgentDocuments;

impl AgentDocuments {
    pub const DONE_MARKER: &str = "xf-done";

    /// Front matter and a few lines of text per file are enough for a list.
    pub const HEAD_BYTES: i32 = 8 * 1024;

    /// Prints, per file, its path, its front matter and its first three
    /// non-blank lines.
    pub fn list_command(kind: AgentDocumentKind, home: &AgentHome) -> String {
        let root = AgentShell::quote(&AgentPath::appending(&home.path, kind.folder(home.kind)));
        let files = match kind {
            // Skills synced from the account sit one level deeper, under `synced/<account>/`.
            AgentDocumentKind::Skill => r#"for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"#,
            // MEMORY.md, memory_summary.md, raw_memories.md, rollout_summaries/…
            AgentDocumentKind::Memory => {
                if home.kind == AgentKind::Codex {
                    r#"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#
                } else {
                    r#"for f in "$r"/*/memory/*.md; do"#
                }
            }
            AgentDocumentKind::Subagent | AgentDocumentKind::Command | AgentDocumentKind::Rule => {
                r#"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#
            }
        };
        let head = format!(
            r#"awk 'NR==1 {{ if ($0 ~ /^---[ \t\r]*$/) {{ fm=1; next }} }} fm==1 && /^---[ \t\r]*$/ {{ fm=2; print "xf-body"; next }} fm==1 {{ print; next }} fm==0 {{ fm=2; print "xf-body" }} fm==2 && NF>0 {{ print; n++; if (n>=3) exit }}' "$f" 2>/dev/null | head -c {}"#,
            Self::HEAD_BYTES
        );
        AgentShell::posix(&[
            format!("r={root}"),
            format!(
                r#"{files} [ -f "$f" ] || continue; echo "xf-doc $f"; {head}; echo; echo xf-end; done"#
            ),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// `None` when the output never reached the end marker.
    pub fn parse_list(
        output: &str,
        kind: AgentDocumentKind,
        home: &AgentHome,
    ) -> Option<Vec<AgentDocumentSummary>> {
        let mut out: Vec<AgentDocumentSummary> = Vec::new();
        let mut path: Option<String> = None;
        let mut header: Vec<String> = Vec::new();
        let mut body_lines: Vec<String> = Vec::new();
        let mut in_body = false;
        let mut complete = false;
        let root = AgentPath::appending(&home.path, kind.folder(home.kind));

        let finish = |path: &mut Option<String>,
                      header: &[String],
                      body_lines: &[String],
                      out: &mut Vec<AgentDocumentSummary>| {
            let Some(file) = path.take() else {
                return;
            };
            let name = AgentPath::last_component(&file);
            // Claude Code's MEMORY.md indexes the notes beside it; Codex's is one of its memories.
            if kind == AgentDocumentKind::Memory
                && home.kind == AgentKind::Claude
                && name == "MEMORY.md"
            {
                return;
            }
            let document = AgentFrontmatterDocument::new(Some(header), "", "");
            let excerpt: Vec<String> = body_lines
                .iter()
                .map(|line| AgentText::trim_spaces(line))
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect();
            out.push(Self::summarize(
                kind, home.kind, &root, &file, &document, &excerpt,
            ));
        };

        // Every "\n" ends a line, CRLF included (as on iOS since it split by scalar).
        for raw in output.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if line == Self::DONE_MARKER && path.is_none() {
                complete = true;
            } else if let Some(end) = AgentText::prefix_end(line, "xf-doc ") {
                finish(&mut path, &header, &body_lines, &mut out);
                path = Some(line[end..].to_string());
                header = Vec::new();
                body_lines = Vec::new();
                in_body = false;
            } else if line == "xf-end" && path.is_some() {
                finish(&mut path, &header, &body_lines, &mut out);
            } else if path.is_some() {
                if line == "xf-body" && !in_body {
                    in_body = true;
                } else if in_body {
                    body_lines.push(line.to_string());
                } else {
                    header.push(line.to_string());
                }
            }
        }
        if !complete {
            return None;
        }
        Some(Self::sorted(&out))
    }

    /// Kotlin's `agent` defaults to Claude Code.
    pub fn summarize(
        kind: AgentDocumentKind,
        agent: AgentKind,
        root: &str,
        path: &str,
        document: &AgentFrontmatterDocument,
        excerpt: &[String],
    ) -> AgentDocumentSummary {
        let file = AgentPath::last_component(path);
        let stem = AgentPath::deleting_extension(&file);
        let folder_name = AgentPath::last_component(&AgentPath::deleting_last_component(path));
        let relative = match AgentText::prefix_end(path, &format!("{root}/")) {
            Some(in_root) => path[in_root..].to_string(),
            None => file.clone(),
        };
        let given = document.value("name").filter(|name| !name.is_empty());
        let mut group: Option<String> = None;
        let mut read_only = false;
        let mut name = match kind {
            AgentDocumentKind::Skill => {
                // A skill without a name is called after its folder.
                read_only = AgentText::has_prefix(&relative, "synced/");
                given.unwrap_or(folder_name)
            }
            AgentDocumentKind::Subagent => given.unwrap_or_else(|| stem.clone()),
            AgentDocumentKind::Command | AgentDocumentKind::Rule => {
                // A command is invoked by its file name; subfolders are namespaces.
                let without_extension = AgentPath::deleting_extension(&relative);
                let parts = AgentText::split(&without_extension, '/', true);
                if parts.len() > 1 {
                    group = Some(parts[..parts.len() - 1].join(":"));
                }
                parts.join(":")
            }
            AgentDocumentKind::Memory => {
                let parts = AgentText::split(&relative, '/', true);
                if agent == AgentKind::Codex {
                    // memories/<file>.md, or a subfolder of them (rollout_summaries/…).
                    let folders = &parts[..parts.len().saturating_sub(1)];
                    if !folders.is_empty() {
                        group = Some(folders.join("/"));
                    }
                } else {
                    // projects/<project>/memory/<note>.md
                    group = parts.first().map(|project| project.to_string());
                }
                given.unwrap_or_else(|| stem.clone())
            }
        };
        if name.is_empty() {
            name = stem;
        }
        let description = document
            .value("description")
            .filter(|description| !description.is_empty());
        let excerpt = excerpt
            .iter()
            .map(|line| {
                if AgentText::has_prefix(line, "#") {
                    AgentText::trim_spaces(AgentText::drop_leading(line, '#'))
                } else {
                    line.as_str()
                }
            })
            .find(|line| !line.is_empty())
            .map(str::to_string);
        AgentDocumentSummary {
            kind,
            path: path.to_string(),
            name,
            description,
            excerpt,
            read_only,
            group,
        }
    }

    /// The person's own first, then by group and name, in the order of
    /// Foundation's `localizedStandardCompare` (case aside, numbers by value).
    pub fn sorted(items: &[AgentDocumentSummary]) -> Vec<AgentDocumentSummary> {
        let mut sorted = items.to_vec();
        sorted.sort_by(|a, b| {
            let (group_a, group_b) = (
                a.group.as_deref().unwrap_or(""),
                b.group.as_deref().unwrap_or(""),
            );
            if a.read_only != b.read_only {
                if !a.read_only {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                }
            } else if group_a != group_b {
                AgentSettingsJsonKeyOrder::compare(group_a, group_b)
            } else {
                AgentSettingsJsonKeyOrder::compare(&a.name, &b.name)
            }
        });
        sorted
    }

    // Names

    /// Why `name` cannot be a new skill's or subagent's name, as a string
    /// resource name; `None` when it can. Lowercase letters, digits and
    /// hyphens: what both Claude Code and Codex accept, and what makes a safe
    /// folder or file name on any server.
    pub fn name_problem(name: &str, kind: AgentDocumentKind) -> Option<String> {
        if name.is_empty() {
            return Some("agent_name_required".to_string());
        }
        // Every character allowed is ASCII, so bytes count as Kotlin's units.
        let bytes = name.as_bytes();
        let simple = bytes.len() <= 64
            && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
            && bytes
                .iter()
                .all(|&byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !simple {
            return Some("agent_name_rule".to_string());
        }
        if kind == AgentDocumentKind::Skill
            && (name == "synced" || name.starts_with("anthropic-skills"))
        {
            return Some("agent_name_reserved".to_string());
        }
        None
    }

    pub fn new_location(
        kind: AgentDocumentKind,
        home: &AgentHome,
        name: &str,
    ) -> AgentDocumentsLocation {
        let root = AgentPath::appending(&home.path, kind.folder(home.kind));
        match kind {
            AgentDocumentKind::Skill => AgentDocumentsLocation {
                folder: AgentPath::appending(&root, name),
                file: "SKILL.md".to_string(),
            },
            _ => AgentDocumentsLocation {
                folder: root,
                file: format!("{name}.md"),
            },
        }
    }

    /// The text of a new skill or subagent.
    pub fn new_text(_kind: AgentDocumentKind, name: &str, description: &str, body: &str) -> String {
        let mut document = AgentFrontmatterDocument::new(
            Some(&[]),
            // A blank line after the front matter, as Claude Code's own examples have it.
            if body.is_empty() { "" } else { "\n" },
            // A body ending in "\r\n" already ends in a newline.
            &if body.is_empty() || body.ends_with('\n') {
                body.to_string()
            } else {
                format!("{body}\n")
            },
        );
        document.set("name", Some(name));
        document.set("description", Some(description));
        document.text()
    }
}

/// Where a new document goes: the folder to create and the file in it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentDocumentsLocation {
    pub folder: String,
    pub file: String,
}
