// Port of agent/AgentKind.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: F

use crate::prelude::*;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// A coding agent whose home folder XFiles opens as an app instead of a tree
/// of files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentKind {
    Claude,
    Codex,
    /// xAI's Grok Build CLI (`grok`).
    Grok,
    /// Google's Antigravity CLI (`agy`).
    Agy,
}

impl AgentKind {
    pub const ALL: [AgentKind; 4] = [
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Grok,
        AgentKind::Agy,
    ];

    pub fn raw_value(self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Grok => "grok",
            AgentKind::Agy => "agy",
        }
    }

    /// Kotlin's `fromRawValue`.
    pub fn from_raw(raw: &str) -> Option<AgentKind> {
        AgentKind::ALL
            .into_iter()
            .find(|kind| kind.raw_value() == raw)
    }

    /// The agent's own folder, relative to the login's home directory. The
    /// Antigravity CLI keeps its own inside `~/.gemini`, which it shares with
    /// Google's other tools.
    pub fn folder_name(self) -> &'static str {
        match self {
            AgentKind::Claude => ".claude",
            AgentKind::Codex => ".codex",
            AgentKind::Grok => ".grok",
            AgentKind::Agy => ".gemini/antigravity-cli",
        }
    }

    /// The folder's own name, the last part of `folder_name`.
    pub fn folder_leaf_name(self) -> &'static str {
        kt::substring_after_last(self.folder_name(), "/")
    }

    /// Product name; not translated.
    pub fn display_name(self) -> &'static str {
        match self {
            AgentKind::Claude => "Claude Code",
            AgentKind::Codex => "Codex",
            AgentKind::Grok => "Grok Build",
            AgentKind::Agy => "Antigravity CLI",
        }
    }

    /// Who speaks in a conversation; not translated.
    pub fn speaker_name(self) -> &'static str {
        match self {
            AgentKind::Claude => "Claude",
            AgentKind::Codex => "Codex",
            AgentKind::Grok => "Grok",
            AgentKind::Agy => "Antigravity",
        }
    }

    /// `herdr agent start --kind`, and the label Herdr reports for a pane.
    pub fn herdr_kind(self) -> &'static str {
        self.raw_value()
    }

    /// The source name the agent's Herdr integration hook reports a session
    /// under; Herdr takes a session only from it.
    pub fn herdr_source(self) -> &'static str {
        match self {
            AgentKind::Claude => "herdr:claude",
            AgentKind::Codex => "herdr:codex",
            AgentKind::Grok => "herdr:grok",
            AgentKind::Agy => "herdr:antigravity_cli",
        }
    }

    /// The command that starts the agent.
    pub fn binary_name(self) -> &'static str {
        self.raw_value()
    }

    /// Folders that hold session logs, as a glob under the home folder.
    /// Claude Code keeps one folder per project; Codex one per day; Grok one
    /// per session inside one per working folder; the Antigravity CLI one
    /// per conversation.
    pub fn session_dir_glob(self) -> &'static str {
        match self {
            AgentKind::Claude => "projects/*/",
            AgentKind::Codex => "sessions/*/*/*/",
            AgentKind::Grok => "sessions/*/*/",
            AgentKind::Agy => "brain/*/.system_generated/logs/",
        }
    }

    /// The log file in each of those folders, as a glob: every `.jsonl` for
    /// Claude Code and Codex, the one conversation file for Grok and the
    /// Antigravity CLI (their folders also hold event logs).
    pub fn session_file_glob(self) -> &'static str {
        match self {
            AgentKind::Claude | AgentKind::Codex => "*.jsonl",
            AgentKind::Grok => "chat_history.jsonl",
            AgentKind::Agy => "transcript_full.jsonl",
        }
    }

    /// The agent's own instructions file in its home folder.
    pub fn instructions_file_name(self) -> &'static str {
        match self {
            AgentKind::Claude => "CLAUDE.md",
            AgentKind::Codex | AgentKind::Grok => "AGENTS.md",
            AgentKind::Agy => "GEMINI.md",
        }
    }

    /// Where the instructions file is, for the agent at `home`. The
    /// Antigravity CLI reads `~/.gemini/GEMINI.md`, next to its folder, as
    /// the Antigravity app does.
    pub fn instructions_path(self, home: &str) -> String {
        let trimmed = home.trim_end_matches('/');
        let folder = if self == AgentKind::Agy {
            kt::substring_before_last(trimmed, "/")
        } else {
            trimmed
        };
        format!("{folder}/{}", self.instructions_file_name())
    }

    pub fn settings_file_name(self) -> &'static str {
        match self {
            AgentKind::Claude | AgentKind::Agy => "settings.json",
            AgentKind::Codex | AgentKind::Grok => "config.toml",
        }
    }

    /// Whether a new session takes its id from XFiles at start
    /// (`--session-id`), so its log is known before it is written. Codex and
    /// the Antigravity CLI pick their own.
    pub fn takes_session_id(self) -> bool {
        self == AgentKind::Claude || self == AgentKind::Grok
    }

    /// The kind whose folder is named `for_folder_name`, the folder's own
    /// name (not a path). A cheap first check; the store says whether the
    /// folder at that path is the agent's.
    pub fn kind(for_folder_name: &str) -> Option<AgentKind> {
        AgentKind::ALL
            .into_iter()
            .find(|kind| kind.folder_leaf_name() == for_folder_name)
    }
}

/// Where an agent lives on one server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentHome {
    pub kind: AgentKind,
    /// Absolute path of the folder, e.g. `/home/dev/.claude`.
    pub path: String,
    /// Whether the agent's command is on PATH, so a new session can start.
    pub binary_installed: bool,
}

/// What the agent check found on a server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentServer {
    /// The agents' folders.
    pub homes: Vec<AgentHome>,
    /// Rex is installed, so its terminals' agents can be reached without
    /// Herdr.
    pub rex: bool,
}

/// One `exec` that finds the agents' folders on a server.
pub struct AgentProbe;

impl AgentProbe {
    pub const DONE_MARKER: &str = "xf-done";
    pub const REX_MARKER: &str = "xf-rex";

    pub fn command() -> String {
        // `kind:folder` pairs; a folder never holds a colon or a space.
        let pairs = AgentKind::ALL
            .iter()
            .map(|kind| format!("{}:{}", kind.raw_value(), kind.folder_name()))
            .collect::<Vec<_>>()
            .join(" ");
        // A new session starts in a Herdr pane, which runs the person's
        // interactive shell. Tools installed through nvm or a line in .zshrc
        // are only on that shell's PATH, so it is asked too (for at most a
        // few seconds: an rc file may start something that never returns).
        let has = concat!(
            r#"has() { command -v "$1" >/dev/null 2>&1 && return 0; "#,
            r#"${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; "#,
            r#"(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; "#,
            r#"wait $p; r=$?; kill $k 2>/dev/null; return $r; }"#,
        );
        let find = format!(
            r#"for p in {pairs}; do a=${{p%%:*}}; d=${{p#*:}}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done"#
        );
        AgentShell::login(&[
            has.to_string(),
            find,
            Rex::RESOLVE.to_string(),
            format!(r#"[ -n "$rx" ] && echo {}"#, Self::REX_MARKER),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// The folders and Rex, or null as [`AgentProbe::parse`] says.
    pub fn parse_server(output: &str) -> Option<AgentServer> {
        let homes = Self::parse(output)?;
        let rex = AgentText::lines(output, true)
            .into_iter()
            .any(|line| AgentText::trim_spaces(line) == Self::REX_MARKER);
        Some(AgentServer { homes, rex })
    }

    /// Null when the output never reached the end marker (a failed exec must
    /// not read as "no agents here").
    pub fn parse(output: &str) -> Option<Vec<AgentHome>> {
        let mut paths: HashMap<AgentKind, String> = HashMap::new();
        let mut binaries: HashSet<AgentKind> = HashSet::new();
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if line == Self::DONE_MARKER {
                complete = true;
            } else if let Some(rest) = line.strip_prefix("xf-agent ") {
                let Some(space) = rest.find(' ') else {
                    continue;
                };
                let Some(kind) = AgentKind::from_raw(&rest[..space]) else {
                    continue;
                };
                let path = AgentText::trim_spaces(&rest[space + 1..]);
                if path.starts_with('/') {
                    paths.insert(kind, path.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("xf-bin ") {
                if let Some(kind) = AgentKind::from_raw(rest) {
                    binaries.insert(kind);
                }
            }
        }
        if !complete {
            return None;
        }
        Some(
            AgentKind::ALL
                .into_iter()
                .filter_map(|kind| {
                    paths.get(&kind).map(|path| AgentHome {
                        kind,
                        path: path.clone(),
                        binary_installed: binaries.contains(&kind),
                    })
                })
                .collect(),
        )
    }
}

/// Wraps a script for SSH `exec` the way the terminal attach does: the login
/// shell with the same PATH, so "found" here means the terminal finds it too.
pub struct AgentShell;

impl AgentShell {
    /// The same as `AgentShell.pathExport` in
    /// `apple/Sources/MuxviewCore/Agents/AgentKind.swift`; keep the two the
    /// same.
    pub const PATH_EXPORT: &str = concat!(
        r#"export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:"#,
        r#"$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin""#,
    );

    /// One single-quoted `sh` word.
    pub fn quote(text: &str) -> String {
        format!("'{}'", text.replace('\'', r#"'\''"#))
    }

    const LOGIN_PREFIX: &str = "exec ${SHELL:-/bin/sh} -lc ";

    /// The lines, after `PATH_EXPORT`, run by the login shell.
    pub fn login(lines: &[impl AsRef<str>]) -> String {
        let mut script = vec![Self::PATH_EXPORT];
        script.extend(lines.iter().map(AsRef::as_ref));
        format!("{}{}", Self::LOGIN_PREFIX, Self::quote(&script.join("; ")))
    }

    /// The script a command from [`AgentShell::login`] hands the login
    /// shell, `PATH_EXPORT` first; `None` for any other command. A host
    /// that runs commands on its own computer can run it in `/bin/sh` with
    /// the login shell's environment, read once, rather than start a login
    /// shell for every command: the Feishu bridge looks every 2 seconds.
    pub fn login_script(command: &str) -> Option<String> {
        let script = Self::unquote(command.strip_prefix(Self::LOGIN_PREFIX)?)?;
        script.starts_with(Self::PATH_EXPORT).then_some(script)
    }

    /// The text of one word [`AgentShell::quote`] made, or `None`.
    fn unquote(word: &str) -> Option<String> {
        let inner = word.strip_prefix('\'')?.strip_suffix('\'')?;
        let mut text = String::with_capacity(inner.len());
        for (index, piece) in inner.split(r#"'\''"#).enumerate() {
            if piece.contains('\'') {
                return None;
            }
            if index > 0 {
                text.push('\'');
            }
            text.push_str(piece);
        }
        Some(text)
    }

    /// For scripts that only read files with `find`, `awk` and `head`: plain
    /// POSIX `sh`, whatever the login shell. zsh, a common login shell,
    /// stops a whole script when a `for` loop's glob matches nothing.
    pub fn posix(lines: &[impl AsRef<str>]) -> String {
        let script = lines.iter().map(AsRef::as_ref).collect::<Vec<_>>();
        format!("exec /bin/sh -c {}", Self::quote(&script.join("; ")))
    }
}

/// How the agent screens show a path.
pub struct AgentDisplay;

impl AgentDisplay {
    /// The path between Unicode left-to-right isolate marks. A path reads
    /// left to right in every language; without them, an Arabic or Hebrew
    /// line moves the leading "~/." to its far end ("claude./~").
    pub fn path(path: &str) -> String {
        format!("\u{2066}{path}\u{2069}")
    }
}

/// Text handling the Swift original gets from Foundation, spelled out so
/// every platform reads a server's output the same way.
///
/// Swift's String API works on user-perceived characters (extended grapheme
/// clusters) and compares them by canonical equivalence: "\r\n" is one
/// character, a space followed by a combining accent is not a space, and
/// "é" equals "e" + U+0301. These helpers give the same answers. Where the
/// Kotlin returns a UTF-16 offset or -1, they return a byte offset into the
/// same `&str`, or `None`.
pub struct AgentText;

impl AgentText {
    /// Swift's `split(whereSeparator: \.isNewline)`: every Unicode line
    /// break, CRLF as one; empty lines dropped when `omit_empty` (Kotlin's
    /// default is true).
    pub fn lines(text: &str, omit_empty: bool) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut start = 0;
        let mut chars = text.char_indices().peekable();
        while let Some((at, ch)) = chars.next() {
            let end = match ch {
                '\r' if chars.peek().is_some_and(|&(_, next)| next == '\n') => {
                    chars.next();
                    at + 2
                }
                '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                    at + ch.len_utf8()
                }
                _ => continue,
            };
            parts.push(&text[start..at]);
            start = end;
        }
        parts.push(&text[start..]);
        if omit_empty {
            parts.retain(|part| !part.is_empty());
        }
        parts
    }

    /// `CharacterSet.whitespaces`: spaces and tabs, not line breaks.
    /// Foundation still counts the zero-width space, which Unicode no longer
    /// calls a space.
    pub fn is_space(ch: char) -> bool {
        matches!(
            ch,
            '\t' | '\u{200B}' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
        )
    }

    /// `CharacterSet.whitespacesAndNewlines`.
    pub fn is_space_or_newline(ch: char) -> bool {
        Self::is_space(ch) || Self::is_newline(ch)
    }

    /// Swift's `Character.isWhitespace`, which leaves the zero-width space
    /// alone.
    pub fn is_whitespace(ch: char) -> bool {
        ch != '\u{200B}' && Self::is_space_or_newline(ch)
    }

    fn is_newline(ch: char) -> bool {
        matches!(ch, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
    }

    /// The text without [`AgentText::is_space`] characters at either end.
    pub fn trim_spaces(text: &str) -> &str {
        text.trim_matches(Self::is_space)
    }

    /// User-perceived characters, which is what Swift counts. Cutting by
    /// code point instead would split an emoji or a flag in two.
    pub fn characters(text: &str) -> Vec<&str> {
        text.graphemes(true).collect()
    }

    /// A character starts or ends at this byte offset.
    pub fn is_boundary(text: &str, index: usize) -> bool {
        if index == 0 || index >= text.len() {
            return true;
        }
        if !text.is_char_boundary(index) {
            return false;
        }
        let bytes = text.as_bytes();
        let (before, after) = (bytes[index - 1], bytes[index]);
        if before < 0x80 && after < 0x80 {
            return before != b'\r' || after != b'\n';
        }
        let mut cursor = GraphemeCursor::new(index, text.len(), true);
        match cursor.is_boundary(text, 0) {
            Ok(boundary) => boundary,
            Err(_) => text.grapheme_indices(true).any(|(at, _)| at == index),
        }
    }

    /// Swift's `==` on strings: canonical equivalence.
    pub fn same(a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        if a.is_ascii() && b.is_ascii() {
            return false;
        }
        a.nfc().eq(b.nfc())
    }

    /// The character `piece` is `ch`. A character that starts with an ASCII
    /// one is only ever compared by its units, as in the Kotlin.
    fn is_character(piece: &str, ch: char) -> bool {
        let mut chars = piece.chars();
        match (chars.next(), chars.next()) {
            (Some(only), None) if only == ch => true,
            (Some(first), _) => {
                first as u32 >= 0x80 && Self::same(piece, ch.encode_utf8(&mut [0; 4]))
            }
            (None, _) => false,
        }
    }

    /// Swift's `hasPrefix`: the byte offset in `text` just after the prefix,
    /// or `None`.
    pub fn prefix_end(text: &str, prefix: &str) -> Option<usize> {
        if prefix.is_empty() {
            return Some(0);
        }
        if text.starts_with(prefix) {
            return Self::is_boundary(text, prefix.len()).then_some(prefix.len());
        }
        let (first, wanted) = (text.chars().next()?, prefix.chars().next()?);
        // A character that starts with an ASCII character only equals one
        // that starts with the same one.
        if first.is_ascii() && wanted.is_ascii() && first != wanted {
            return None;
        }
        if text.is_ascii() && prefix.is_ascii() {
            return None;
        }
        let mut characters = text.grapheme_indices(true);
        let mut end = 0;
        for wanted in prefix.graphemes(true) {
            let (at, character) = characters.next()?;
            if !Self::same(character, wanted) {
                return None;
            }
            end = at + character.len();
        }
        Some(end)
    }

    pub fn has_prefix(text: &str, prefix: &str) -> bool {
        Self::prefix_end(text, prefix).is_some()
    }

    /// Swift's `hasSuffix`.
    pub fn has_suffix(text: &str, suffix: &str) -> bool {
        if suffix.is_empty() {
            return true;
        }
        if text.ends_with(suffix) {
            return Self::is_boundary(text, text.len() - suffix.len());
        }
        let (Some(last), Some(wanted)) = (text.chars().next_back(), suffix.chars().next_back())
        else {
            return false;
        };
        if last.is_ascii() && wanted.is_ascii() && last != wanted {
            return false;
        }
        if text.is_ascii() && suffix.is_ascii() {
            return false;
        }
        let characters = Self::characters(text);
        let wanted = Self::characters(suffix);
        if wanted.len() > characters.len() {
            return false;
        }
        let tail = &characters[characters.len() - wanted.len()..];
        tail.iter()
            .zip(&wanted)
            .all(|(character, wanted)| Self::same(character, wanted))
    }

    /// Swift's `range(of:)` and `contains(_:)`: whole characters only. The
    /// byte offset of the first match; an empty needle, which the Kotlin
    /// refuses, finds nothing.
    pub fn index_of(text: &str, needle: &str) -> Option<usize> {
        if needle.is_empty() {
            return None;
        }
        if text.is_ascii() && needle.is_ascii() {
            let mut from = 0;
            loop {
                let at = from + text[from..].find(needle)?;
                if Self::is_boundary(text, at) && Self::is_boundary(text, at + needle.len()) {
                    return Some(at);
                }
                from = at + 1;
            }
        }
        let characters = text.grapheme_indices(true).collect::<Vec<_>>();
        let wanted = Self::characters(needle);
        let last = characters.len().checked_sub(wanted.len())?;
        (0..=last)
            .find(|&start| {
                wanted
                    .iter()
                    .enumerate()
                    .all(|(k, wanted)| Self::same(characters[start + k].1, wanted))
            })
            .map(|start| characters[start].0)
    }

    pub fn contains(text: &str, needle: &str) -> bool {
        Self::index_of(text, needle).is_some()
    }

    /// Swift's `firstIndex(of:)` for a character: a byte offset.
    pub fn first_index(text: &str, ch: char) -> Option<usize> {
        text.grapheme_indices(true)
            .find(|(_, character)| Self::is_character(character, ch))
            .map(|(at, _)| at)
    }

    /// Swift's `lastIndex(of:)` for a character: a byte offset.
    pub fn last_index(text: &str, ch: char) -> Option<usize> {
        text.grapheme_indices(true)
            .rev()
            .find(|(_, character)| Self::is_character(character, ch))
            .map(|(at, _)| at)
    }

    /// Swift's `split(separator:omittingEmptySubsequences:)` on a character
    /// (Kotlin's default `omit_empty` is true).
    pub fn split(text: &str, separator: char, omit_empty: bool) -> Vec<&str> {
        let mut out = Vec::new();
        let mut start = 0;
        for (at, character) in text.grapheme_indices(true) {
            if !Self::is_character(character, separator) {
                continue;
            }
            let piece = &text[start..at];
            if !omit_empty || !piece.is_empty() {
                out.push(piece);
            }
            start = at + character.len();
        }
        let last = &text[start..];
        if !omit_empty || !last.is_empty() {
            out.push(last);
        }
        out
    }

    /// Swift's `drop(while:)` on the characters `ch`.
    pub fn drop_leading(text: &str, ch: char) -> &str {
        let start = text
            .grapheme_indices(true)
            .find(|(_, character)| !Self::is_character(character, ch))
            .map_or(text.len(), |(at, _)| at);
        &text[start..]
    }

    /// How many characters at the start are a space or a tab, each on its
    /// own. Those are ASCII, so the count is also a byte offset.
    pub fn indent_count(text: &str) -> usize {
        let bytes = text.as_bytes();
        let mut count = 0;
        while count < bytes.len()
            && (bytes[count] == b'\t' || bytes[count] == b' ')
            && Self::is_boundary(text, count + 1)
        {
            count += 1;
        }
        count
    }

    /// Swift's `UInt32(text, radix: 16)` then `Unicode.Scalar(_:)`: an
    /// optional sign and ASCII hex digits, a code point that is not a
    /// surrogate. The Kotlin returns the code point; this the character.
    pub fn scalar(hex: &str) -> Option<char> {
        let negative = hex.starts_with('-');
        let digits = if negative || hex.starts_with('+') {
            &hex[1..]
        } else {
            hex
        };
        if digits.is_empty() {
            return None;
        }
        let mut value: u64 = 0;
        for byte in digits.bytes() {
            value = value * 16 + (byte as char).to_digit(16)? as u64;
            if value > 0xFFFF_FFFF {
                return None;
            }
        }
        if negative && value != 0 {
            return None;
        }
        char::from_u32(u32::try_from(value).ok()?)
    }

    /// Swift's `Int(text)`: an optional sign and ASCII digits, nothing else.
    pub fn integer(text: &str) -> Option<i64> {
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        kt::to_long_or_null(text)
    }

    /// The first character; empty for empty text.
    pub fn first(text: &str) -> &str {
        text.graphemes(true).next().unwrap_or("")
    }

    /// The last character; empty for empty text.
    pub fn last(text: &str) -> &str {
        text.graphemes(true).next_back().unwrap_or("")
    }

    /// The first `count` characters, or all of them.
    pub fn prefix(text: &str, count: usize) -> &str {
        text.grapheme_indices(true)
            .nth(count)
            .map_or(text, |(at, _)| &text[..at])
    }

    /// All but the last character.
    pub fn drop_last(text: &str) -> &str {
        text.grapheme_indices(true)
            .next_back()
            .map_or("", |(at, _)| &text[..at])
    }

    /// One ASCII letter or digit, as Swift's `isASCII && (isLetter ||
    /// isNumber)`.
    pub fn is_ascii_alphanumeric(character: &str) -> bool {
        character.len() == 1 && character.as_bytes()[0].is_ascii_alphanumeric()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGIN: &str = r#"exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; "#;
    const RESOLVE: &str = r##"rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"##;

    fn home(kind: AgentKind, path: &str, binary_installed: bool) -> AgentHome {
        AgentHome {
            kind,
            path: path.into(),
            binary_installed,
        }
    }

    // From AgentSessionIndexTest.probeParsesFoldersAndBinaries.
    #[test]
    fn the_probe_finds_the_folders_and_binaries() {
        let output = "xf-agent claude /home/dev/.claude\nxf-bin claude\nxf-agent codex /home/dev/.codex\nxf-agent grok /home/dev/.grok\nxf-bin grok\nxf-agent agy /home/dev/.gemini/antigravity-cli\nxf-done";
        assert_eq!(
            AgentProbe::parse(output),
            Some(vec![
                home(AgentKind::Claude, "/home/dev/.claude", true),
                home(AgentKind::Codex, "/home/dev/.codex", false),
                home(AgentKind::Grok, "/home/dev/.grok", true),
                home(AgentKind::Agy, "/home/dev/.gemini/antigravity-cli", false),
            ])
        );
        assert_eq!(AgentProbe::parse("xf-done"), Some(vec![]));
        assert_eq!(AgentProbe::parse("xf-agent claude /home/dev/.claude"), None);
        let expected = LOGIN.to_string()
            + r#"has() { command -v "$1" >/dev/null 2>&1 && return 0; ${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; "#
            + r#"(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; wait $p; r=$?; kill $k 2>/dev/null; return $r; }; "#
            + r#"for p in claude:.claude codex:.codex grok:.grok agy:.gemini/antigravity-cli; do a=${p%%:*}; d=${p#*:}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done; "#
            + RESOLVE
            + "; "
            + r#"[ -n "$rx" ] && echo xf-rex; "#
            + "echo xf-done'";
        assert_eq!(AgentProbe::command(), expected);
    }

    // From RexTest.theProbeFindsRex.
    #[test]
    fn the_probe_finds_rex() {
        let found =
            AgentProbe::parse_server("xf-agent claude /home/x/.claude\nxf-rex\nxf-done").unwrap();
        assert!(found.rex);
        assert_eq!(
            found.homes.iter().map(|home| home.kind).collect::<Vec<_>>(),
            vec![AgentKind::Claude]
        );
        assert_eq!(
            AgentProbe::parse_server("xf-agent claude /home/x/.claude\nxf-done").map(|s| s.rex),
            Some(false)
        );
        assert_eq!(AgentProbe::parse_server("xf-rex"), None);
        assert!(AgentProbe::command().contains("echo xf-rex"));
    }

    // From GrokAgyTest: probeFindsBothFolders, instructionsAndSettingsFiles,
    // and the Herdr sources.
    #[test]
    fn kinds_name_their_folders_and_files() {
        assert!(AgentProbe::command().contains("agy:.gemini/antigravity-cli"));
        assert_eq!(AgentKind::kind(".grok"), Some(AgentKind::Grok));
        assert_eq!(AgentKind::kind("antigravity-cli"), Some(AgentKind::Agy));
        assert_eq!(AgentKind::kind(".gemini"), None);
        assert_eq!(
            AgentKind::Grok.instructions_path("/home/dev/.grok"),
            "/home/dev/.grok/AGENTS.md"
        );
        assert_eq!(
            AgentKind::Agy.instructions_path("/home/dev/.gemini/antigravity-cli"),
            "/home/dev/.gemini/GEMINI.md"
        );
        assert_eq!(AgentKind::Grok.settings_file_name(), "config.toml");
        assert_eq!(AgentKind::Agy.settings_file_name(), "settings.json");
        assert_eq!(AgentKind::Agy.herdr_source(), "herdr:antigravity_cli");
        assert_eq!(AgentKind::Grok.herdr_source(), "herdr:grok");
        assert_eq!(AgentKind::from_raw("codex"), Some(AgentKind::Codex));
        assert_eq!(AgentKind::from_raw("Codex"), None);
    }

    // From AgentShellQuoteTest and AgentDocumentTest.
    #[test]
    fn scripts_are_quoted_for_sh() {
        assert_eq!(
            AgentShell::quote("a'\u{301}; echo PWNED; '"),
            "'a'\\''\u{301}; echo PWNED; '\\'''"
        );
        assert_eq!(
            AgentShell::posix(&["a", "it's"]),
            "exec /bin/sh -c 'a; it'\\''s'"
        );
        assert_eq!(AgentDisplay::path("~/.claude"), "\u{2066}~/.claude\u{2069}");
    }

    #[test]
    fn a_login_command_gives_back_its_script() {
        let lines = ["echo 'a'", "printf '%s\\n' \"it's\" ''", "'"];
        let script = AgentShell::login_script(&AgentShell::login(&lines)).unwrap();
        assert_eq!(
            script,
            format!("{}; {}", AgentShell::PATH_EXPORT, lines.join("; "))
        );
        let message = "don't '\\'' stop\nnow";
        let prompt = crate::HerdrCLI::new("flow").prompt("xf-a", message);
        assert!(
            AgentShell::login_script(&prompt)
                .unwrap()
                .ends_with(&format!("{} 2>&1", AgentShell::quote(message)))
        );
        // Anything else runs as it is.
        assert_eq!(AgentShell::login_script(&AgentShell::posix(&["a"])), None);
        assert_eq!(AgentShell::login_script("echo hi"), None);
        let login = AgentShell::login(&["a"]);
        assert_eq!(AgentShell::login_script(&format!("{login}; rm x")), None);
        assert_eq!(AgentShell::login_script(&format!("{login} x")), None);
        assert_eq!(
            AgentShell::login_script(&login.replace("; a'", "'; a; '")),
            None
        );
        assert_eq!(
            AgentShell::login_script("exec ${SHELL:-/bin/sh} -lc 'echo hi'"),
            None
        );
    }

    #[test]
    fn text_splits_on_every_line_break() {
        assert_eq!(
            AgentText::lines("a\r\nb\u{2028}\u{85}c\n", true),
            vec!["a", "b", "c"]
        );
        assert_eq!(AgentText::lines("a\r\n\nb", false), vec!["a", "", "b"]);
        assert_eq!(AgentText::trim_spaces("\u{200B}\t a \u{A0}"), "a");
        assert!(AgentText::is_whitespace('\n'));
        assert!(!AgentText::is_whitespace('\u{200B}'));
    }

    #[test]
    fn text_compares_whole_characters() {
        let decomposed = "e\u{301}";
        assert!(AgentText::same("\u{E9}", decomposed));
        assert!(!AgentText::same("e", decomposed));
        assert_eq!(
            AgentText::characters("a\r\n\u{1F1EF}\u{1F1F5}e\u{301}").len(),
            4
        );
        assert_eq!(AgentText::prefix_end("\u{E9}t\u{E9}", decomposed), Some(2));
        assert_eq!(AgentText::prefix_end(decomposed, "e"), None);
        assert_eq!(AgentText::prefix_end("xf-doc /a", "xf-doc "), Some(7));
        assert!(AgentText::has_suffix("caf\u{E9}", "fe\u{301}"));
        assert!(!AgentText::has_suffix(decomposed, "e"));
        assert_eq!(AgentText::index_of("a\u{E9}b", decomposed), Some(1));
        assert_eq!(AgentText::index_of("ab\r\ncd", "\n"), None);
        assert_eq!(AgentText::index_of("ab\r\ncd", "\r\n"), Some(2));
        assert_eq!(AgentText::first_index("a/b/c", '/'), Some(1));
        assert_eq!(AgentText::last_index("a/b/c", '/'), Some(3));
        assert_eq!(AgentText::split("/a//b/", '/', true), vec!["a", "b"]);
        assert_eq!(
            AgentText::split("/a//b/", '/', false),
            vec!["", "a", "", "b", ""]
        );
        assert_eq!(AgentText::drop_leading("--x", '-'), "x");
        assert_eq!(AgentText::indent_count("\t  x"), 3);
        assert_eq!(
            AgentText::first("\u{1F1EF}\u{1F1F5}x"),
            "\u{1F1EF}\u{1F1F5}"
        );
        assert_eq!(AgentText::last("xe\u{301}"), decomposed);
        assert_eq!(AgentText::prefix("ab\u{1F600}c", 3), "ab\u{1F600}");
        assert_eq!(AgentText::drop_last("ab\u{1F600}"), "ab");
        assert!(AgentText::is_boundary("a\r\nb", 1));
        assert!(!AgentText::is_boundary("a\r\nb", 2));
        assert!(!AgentText::is_boundary(decomposed, 1));
    }

    #[test]
    fn text_reads_numbers_as_swift_does() {
        assert_eq!(AgentText::scalar("1F600"), Some('\u{1F600}'));
        assert_eq!(AgentText::scalar("+41"), Some('A'));
        assert_eq!(AgentText::scalar("-0"), Some('\0'));
        assert_eq!(AgentText::scalar("-1"), None);
        assert_eq!(AgentText::scalar("D800"), None);
        assert_eq!(AgentText::scalar(""), None);
        assert_eq!(AgentText::integer("+12"), Some(12));
        assert_eq!(AgentText::integer("1 2"), None);
        assert_eq!(AgentText::integer("\u{663}"), None);
        assert!(AgentText::is_ascii_alphanumeric("a"));
        assert!(!AgentText::is_ascii_alphanumeric("\u{E9}"));
    }
}
