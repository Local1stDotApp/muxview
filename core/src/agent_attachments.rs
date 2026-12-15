// Port of agent/AgentAttachments.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G4

use crate::prelude::*;

/// Images and files the person adds to a message. The agent runs on the server
/// and cannot see the phone's clipboard, so each file is uploaded to the
/// server's `/tmp` (`xfiles-<token>-<name>`, 0600, as the iOS terminal's paste
/// does) and the message names it. Claude Code takes an `@/path` mention as the
/// file itself, an image included, without asking to read outside the project;
/// Codex is given the path. Mirrors `AgentAttachments` on iOS.
pub struct AgentAttachments;

impl AgentAttachments {
    pub const DIRECTORY: &str = "/tmp";

    /// `/tmp` is shared; what was on the phone must not be world-readable
    /// (0600). A `u32`, not Kotlin's Int: it is `AgentHostFiles::create_new`'s
    /// `mode`.
    pub const FILE_MODE: u32 = 0o600;

    /// Each file is read into memory before it uploads.
    pub const MAX_BYTES: i32 = 32 * 1024 * 1024;

    /// A name with no blanks or separators, so the mention ends where the
    /// path does.
    pub fn remote_name(preferred: &str) -> String {
        let last = kt::substring_after_last(preferred, "/");
        let replaced = last.replace('\0', "_").replace(':', "-");
        // Java's `\s+`: runs of ASCII whitespace.
        let cleaned = replaced
            .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("_");
        if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
            return "paste".to_string();
        }
        cleaned
    }

    /// A random version 4 UUID's 32 hex digits, as
    /// `UUID.randomUUID().toString().replace("-", "")` gives.
    pub fn token() -> String {
        kt::random_uuid_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Where each file goes: unique without listing the folder.
    pub fn plan(directory: &str, names: &[String], token: &str) -> Vec<String> {
        let base = directory.trim_end_matches('/');
        let stems: Vec<String> = names
            .iter()
            .map(|name| AgentAttachments::remote_name(name))
            .collect();
        stems
            .iter()
            .enumerate()
            .map(|(index, stem)| {
                let unique = if stems.iter().filter(|other| *other == stem).count() > 1 {
                    format!("{index}-{stem}")
                } else {
                    stem.clone()
                };
                let name = Self::fit_name(&format!("xfiles-{token}-{unique}"));
                format!("{base}/{name}")
            })
            .collect()
    }

    /// The longest file name most servers' file systems take, in bytes.
    pub const MAX_NAME_BYTES: usize = 255;

    /// `name` within [`Self::MAX_NAME_BYTES`]: the end of its stem goes,
    /// whole characters at a time, and its extension stays. A long name in
    /// Chinese or Japanese, three bytes a character, otherwise fails to
    /// upload.
    fn fit_name(name: &str) -> String {
        let max = Self::MAX_NAME_BYTES;
        if name.len() <= max {
            return name.to_string();
        }
        let (stem, extension) = match name.rfind('.') {
            Some(dot) if dot > 0 => name.split_at(dot),
            _ => (name, ""),
        };
        if extension.len() >= max {
            return Self::cut(name, max).to_string();
        }
        format!("{}{extension}", Self::cut(stem, max - extension.len()))
    }

    /// The start of `text` within `max` bytes, whole characters only.
    fn cut(text: &str, max: usize) -> &str {
        let mut end = max.min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    }

    /// What goes into the message for a file at `path`.
    pub fn reference(path: &str, kind: AgentKind) -> String {
        let blank = path.chars().any(kt::is_whitespace);
        match kind {
            AgentKind::Claude => {
                if blank {
                    format!("@\"{path}\"")
                } else {
                    format!("@{path}")
                }
            }
            // The others take a path in the message as one; the model reads it.
            AgentKind::Codex | AgentKind::Grok | AgentKind::Agy => {
                if blank {
                    format!("\"{path}\"")
                } else {
                    path.to_string()
                }
            }
        }
    }

    /// `reference` placed between `start` and `end` of `text`, set apart from
    /// the words around it, and where the cursor goes after it. Offsets count
    /// UTF-16 units, as Kotlin's do; Kotlin's defaults put it at the end
    /// (`start` = the text's length, `end` = `start`).
    pub fn inserting(reference: &str, text: &str, start: i32, end: i32) -> (String, i32) {
        let length = kt::utf16_len(text) as i32;
        let from = start.clamp(0, length);
        let to = end.clamp(from, length);
        let before = &text[..kt::utf16_to_byte(text, from as usize)];
        let after = &text[kt::utf16_to_byte(text, to as usize)..];
        let lead = if before.chars().next_back().is_none_or(kt::is_whitespace) {
            ""
        } else {
            " "
        };
        let trail = if after.chars().next().is_some_and(kt::is_whitespace) {
            ""
        } else {
            " "
        };
        let inserted = format!("{lead}{reference}{trail}");
        let cursor = kt::utf16_len(before) + kt::utf16_len(&inserted);
        (format!("{before}{inserted}{after}"), cursor as i32)
    }
}
