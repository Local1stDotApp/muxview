// Port of agent/AgentCompletion.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G6

use crate::prelude::*;

/// Completion in the message box, as the CLIs complete what is typed into
/// their own: `/` at the start of a message offers the agent's commands, and
/// `@` before a word offers files and folders in the session's folder.
/// Mirrors `AgentCompletion` on iOS; spec/completion/cases.json holds the
/// samples both run.
///
/// The CLI's own box is never typed into to ask it: the person's half-typed
/// words would show at the desk, and every key would cost a round trip. The
/// candidates come from where the CLI takes them: its built-in list
/// (spec/completion/commands.json) and the files on the server.
///
/// Positions are UTF-16 offsets, as Android's text fields, iOS's `NSRange`
/// and the web page count them.
pub struct AgentCompletion;

impl AgentCompletion {
    /// The most rows a list shows; a longer word narrows it.
    pub const LIMIT: i32 = 50;

    /// The word at `cursor` that would complete, or `None`. A command is the
    /// first word of a message that starts with `/`, while the cursor is in
    /// it; a file is a word that starts with `@`, from just after the `@`.
    pub fn token(text: &str, cursor: i32) -> Option<AgentCompletionToken> {
        // The positions are UTF-16 offsets, so the text is walked by unit.
        let units: Vec<u16> = text.encode_utf16().collect();
        let length = units.len() as i32;
        if cursor < 0 || cursor > length {
            return None;
        }
        if units.first() == Some(&(b'/' as u16)) {
            let first_end = units
                .iter()
                .position(|&unit| is_space_unit(unit))
                .map_or(length, |at| at as i32);
            if (1..=first_end).contains(&cursor) {
                let query = String::from_utf16_lossy(&units[1..cursor as usize]);
                // `/usr/lib` is a path, not a command.
                if !query.contains('/') {
                    return Some(AgentCompletionToken {
                        kind: AgentCompletionKind::Command,
                        start: 0,
                        end: first_end,
                        query,
                    });
                }
            }
        }
        let cursor = cursor as usize;
        let mut start = cursor;
        while start > 0 && !is_space_unit(units[start - 1]) {
            start -= 1;
        }
        if start < cursor && units[start] == b'@' as u16 {
            let mut end = cursor;
            while end < units.len() && !is_space_unit(units[end]) {
                end += 1;
            }
            return Some(AgentCompletionToken {
                kind: AgentCompletionKind::File,
                start: start as i32,
                end: end as i32,
                query: String::from_utf16_lossy(&units[start + 1..cursor]),
            });
        }
        None
    }

    /// The commands `kind`'s CLI offers by itself, in its menu's order.
    pub fn built_in(kind: AgentKind) -> Vec<AgentCommand> {
        match kind {
            AgentKind::Claude => AgentCommandList::claude(),
            AgentKind::Codex => AgentCommandList::codex(),
            AgentKind::Grok => AgentCommandList::grok(),
            AgentKind::Agy => AgentCommandList::agy(),
        }
        .to_vec()
    }

    /// The CLI's own commands, then those from files: the project's, the
    /// person's, the plugins'. A name comes once, the first one found, as the
    /// CLI runs one command per name.
    pub fn merged(kind: AgentKind, custom: &[AgentCommand]) -> Vec<AgentCommand> {
        let mut seen = HashSet::new();
        // Kotlin's `order.indexOf(source)`: a built-in one, at -1, goes first.
        let rank = |source: AgentCommandSource| match source {
            AgentCommandSource::BuiltIn => -1,
            AgentCommandSource::Project => 0,
            AgentCommandSource::User => 1,
            AgentCommandSource::Plugin => 2,
        };
        let mut files = custom.to_vec();
        files.sort_by_key(|command| rank(command.source));
        Self::built_in(kind)
            .into_iter()
            .chain(files)
            .filter(|command| seen.insert(command.name.to_lowercase()))
            .collect()
    }

    /// The commands that match `query` (the word after the `/`), best first,
    /// ranked the way Claude Code 2.1.337 ranks its menu: the name itself, an
    /// alias itself, then names that start with it (shorter first, so `mo`
    /// puts `/model` before `/mobile`), aliases that do, near matches in a
    /// name, its parts or its aliases (`stats` also finds `/status`), and last
    /// the commands with a word in their description that starts with it.
    /// Codex 0.172 keeps its menu's order and only takes names that start with
    /// what is typed. Grok Build and the Antigravity CLI are ranked like
    /// Claude Code, without the descriptions.
    pub fn command_items(
        commands: &[AgentCommand],
        query: &str,
        kind: AgentKind,
        limit: i32,
    ) -> Vec<AgentCompletionItem> {
        let limit = limit.max(0) as usize;
        let q = kt::trim(query).to_lowercase();
        if q.is_empty() {
            return commands
                .iter()
                .take(limit)
                .map(|command| Self::item(command, None))
                .collect();
        }
        if kind == AgentKind::Codex {
            return commands
                .iter()
                .filter(|command| command.name.to_lowercase().starts_with(&q))
                .take(limit)
                .map(|command| Self::item(command, None))
                .collect();
        }
        let word: String = q.chars().filter(|&c| is_word_char(c)).collect();
        let mut ranked: Vec<([f64; 7], AgentCompletionItem)> = Vec::new();
        for (index, command) in commands.iter().enumerate() {
            let name = command.name.to_lowercase();
            let aliases: Vec<String> = command
                .aliases
                .iter()
                .map(|alias| alias.to_lowercase())
                .collect();
            let parts: Vec<&str> = name
                .split([':', '_', '-'])
                .filter(|part| !part.is_empty())
                .collect();
            let mut keys: Vec<&str> = vec![&name];
            if parts.len() > 1 {
                keys.extend(&parts);
            }
            keys.extend(aliases.iter().map(String::as_str));
            let near = keys
                .iter()
                .filter_map(|key| Self::near_score(&q, key))
                .reduce(f64::min);
            let mut hits = 0;
            if near.is_none() {
                if kind != AgentKind::Claude || word.is_empty() {
                    continue;
                }
                hits = Self::description_hits(&command.description, &word);
                if hits == 0 {
                    continue;
                }
            }
            let prefix_alias = aliases.iter().position(|alias| alias.starts_with(&q));
            let key = [
                if name == q { 0.0 } else { 1.0 },
                if aliases.contains(&q) { 0.0 } else { 1.0 },
                if name.starts_with(&q) {
                    kt::utf16_len(&name) as f64
                } else {
                    f64::MAX
                },
                prefix_alias.map_or(f64::MAX, |at| kt::utf16_len(&aliases[at]) as f64),
                near.unwrap_or(10.0),
                -(hits as f64),
                index as f64,
            ];
            // The alias as the CLI spells it, shown when the name itself does
            // not start with what was typed.
            let shown_alias = prefix_alias
                .filter(|_| !name.starts_with(&q))
                .map(|at| command.aliases[at].as_str());
            ranked.push((key, Self::item(command, shown_alias)));
        }
        // The first place two keys differ decides.
        ranked.sort_by(|(a, _), (b, _)| {
            a.iter()
                .zip(b)
                .find(|(x, y)| x != y)
                .map_or(std::cmp::Ordering::Equal, |(x, y)| x.total_cmp(y))
        });
        ranked
            .into_iter()
            .take(limit)
            .map(|(_, item)| item)
            .collect()
    }

    /// How well `query` appears in `text`, as the fuzzy search Claude Code
    /// uses scores it: the typos per letter plus a hundredth for each
    /// character before the match; `None` past 0.3. Up to three letters must
    /// appear as typed. Letters are UTF-16 units, as in Kotlin.
    pub fn near_score(query: &str, text: &str) -> Option<f64> {
        let query: Vec<u16> = query.encode_utf16().collect();
        let text: Vec<u16> = text.encode_utf16().collect();
        let m = query.len();
        let n = text.len();
        if m == 0 {
            return Some(0.0);
        }
        let most = (0.3 * m as f64) as i32;
        // Edit distance from the query to a part of the text that may start
        // anywhere, keeping where the best match starts.
        let mut cost = vec![0i32; n + 1];
        let mut from: Vec<i32> = (0..=n as i32).collect();
        for i in 1..=m {
            let mut next = vec![0i32; n + 1];
            let mut next_from = vec![0i32; n + 1];
            next[0] = i as i32;
            next_from[0] = 0;
            for j in 1..=n {
                let same = query[i - 1] == text[j - 1];
                let mut best = cost[j - 1] + if same { 0 } else { 1 };
                let mut start = from[j - 1];
                if cost[j] + 1 < best || (cost[j] + 1 == best && from[j] < start) {
                    best = cost[j] + 1;
                    start = from[j];
                }
                if next[j - 1] + 1 < best || (next[j - 1] + 1 == best && next_from[j - 1] < start) {
                    best = next[j - 1] + 1;
                    start = next_from[j - 1];
                }
                next[j] = best;
                next_from[j] = start;
            }
            cost = next;
            from = next_from;
        }
        let mut score: Option<f64> = None;
        for j in 0..=n {
            if cost[j] > most {
                continue;
            }
            let value = cost[j] as f64 / m as f64 + from[j] as f64 / 100.0;
            if value <= 0.3 && score.is_none_or(|best| value < best) {
                score = Some(value);
            }
        }
        score
    }

    /// The words of `description` that start with `word`, counted once each,
    /// with words such as `claude.md` also read without their dots. `word`
    /// holds only `a`–`z` and `0`–`9`, so byte offsets count as Kotlin's
    /// character offsets do.
    pub fn description_hits(description: &str, word: &str) -> i32 {
        let lower = description.to_lowercase();
        let mut text = lower.clone();
        for found in COMPOUND.find_iter(&lower) {
            text.push(' ');
            text.extend(found.as_str().chars().filter(|&c| is_word_char(c)));
        }
        let bytes = text.as_bytes();
        let mut found: HashSet<&str> = HashSet::new();
        let mut at = text.find(word);
        while let Some(start) = at {
            let mut end = start + word.len();
            while end < bytes.len() && is_word_byte(bytes[end]) {
                end += 1;
            }
            if start == 0 || !is_word_byte(bytes[start - 1]) {
                found.insert(&text[start..end]);
            }
            at = text[end..].find(word).map(|offset| end + offset);
        }
        found.len() as i32
    }

    /// Files and folders under the session's folder that match `query` (the
    /// word after the `@`), best first: a name that starts with it, a path
    /// that starts with it, a name or path that holds it, then the letters in
    /// order (`btn` finds `Button.tsx`), as the CLIs search. Shallower paths
    /// first, folders before files, then shorter ones. `paths` are relative,
    /// a folder with a `/` after it; the folders around each file are offered
    /// too. An empty query lists the top of the folder, folders first.
    pub fn file_items(
        paths: &[String],
        query: &str,
        kind: AgentKind,
        limit: i32,
    ) -> Vec<AgentCompletionItem> {
        let limit = limit.max(0) as usize;
        let mut candidates: IndexSet<String> = IndexSet::new();
        for raw in paths {
            let path = kt::remove_prefix(raw, "./");
            if path.is_empty() || path == "/" {
                continue;
            }
            candidates.insert(path.to_string());
            // Every folder above a file: `src/`, `src/components/`.
            let mut slash = path.find('/');
            while let Some(at) = slash.filter(|&at| at + 1 < path.len()) {
                candidates.insert(path[..=at].to_string());
                slash = path[at + 1..].find('/').map(|offset| at + 1 + offset);
            }
        }
        let q = query.to_lowercase();
        if q.is_empty() {
            let mut top: Vec<&String> = candidates
                .iter()
                .filter(|path| !path.trim_end_matches('/').contains('/'))
                .collect();
            top.sort_by(|a, b| {
                (a.starts_with('.'), !a.ends_with('/'))
                    .cmp(&(b.starts_with('.'), !b.ends_with('/')))
                    .then_with(|| kt::compare_utf16(&a.to_lowercase(), &b.to_lowercase()))
            });
            return top
                .into_iter()
                .take(limit)
                .map(|path| Self::file_item(path, kind))
                .collect();
        }
        let mut scored: Vec<(i32, &String)> = Vec::new();
        for path in &candidates {
            let lower = path.to_lowercase();
            // `@src/` lists what is in the folder, not the folder again.
            if q.ends_with('/') && lower == q {
                continue;
            }
            let bare = lower.trim_end_matches('/');
            let base = kt::substring_after_last(bare, "/");
            let tier = if bare == q.trim_end_matches('/') {
                0
            } else if (!q.contains('/') && base.starts_with(&q)) || lower.starts_with(&q) {
                1
            } else if base.contains(&q) {
                2
            } else if lower.contains(&q) {
                3
            } else if in_order(&q, &lower) {
                4
            } else {
                continue;
            };
            scored.push((tier, path));
        }
        let depth = |path: &str| path.trim_end_matches('/').matches('/').count();
        scored.sort_by(|(tier_a, a), (tier_b, b)| {
            tier_a
                .cmp(tier_b)
                .then_with(|| depth(a).cmp(&depth(b)))
                .then_with(|| (!a.ends_with('/')).cmp(&!b.ends_with('/')))
                .then_with(|| kt::utf16_len(a).cmp(&kt::utf16_len(b)))
                .then_with(|| kt::compare_utf16(&a.to_lowercase(), &b.to_lowercase()))
        });
        scored
            .into_iter()
            .take(limit)
            .map(|(_, path)| Self::file_item(path, kind))
            .collect()
    }

    /// The text with `item` in place of `token`, and where the cursor goes:
    /// after the item and the space that ends it. A space already after the
    /// word is not doubled.
    pub fn apply(
        text: &str,
        token: &AgentCompletionToken,
        item: &AgentCompletionItem,
    ) -> AgentCompletionEdit {
        let units: Vec<u16> = text.encode_utf16().collect();
        let end = token.end.clamp(0, units.len() as i32);
        let head = &units[..token.start.clamp(0, end) as usize];
        let tail = &units[end as usize..];
        let mut insert = item.insert.clone();
        let mut step = 0;
        if insert.ends_with(' ') && tail.first().is_some_and(|&unit| is_space_unit(unit)) {
            insert.pop();
            step = 1;
        }
        let cursor = head.len() as i32 + kt::utf16_len(&insert) as i32 + step;
        AgentCompletionEdit {
            text: String::from_utf16_lossy(head) + &insert + &String::from_utf16_lossy(tail),
            cursor,
        }
    }

    fn item(command: &AgentCommand, alias: Option<&str>) -> AgentCompletionItem {
        let shown = alias.map_or(String::new(), |alias| format!(" ({alias})"));
        AgentCompletionItem {
            label: format!("/{}{shown}", command.name),
            detail: command.description.clone(),
            insert: format!("/{} ", command.name),
            kind: AgentCompletionItemKind::Command,
            tag: match command.source {
                AgentCommandSource::BuiltIn => None,
                AgentCommandSource::Project => Some("project".to_string()),
                AgentCommandSource::User => Some("user".to_string()),
                AgentCommandSource::Plugin => command.plugin.clone(),
            },
            hint: command.hint.clone(),
        }
    }

    /// What a pick inserts. Claude Code, Grok and the Antigravity CLI keep the
    /// `@`; Codex puts the bare path in its place. A Claude Code folder keeps
    /// its `/` and the list goes on inside it; Codex ends the word there.
    fn file_item(path: &str, kind: AgentKind) -> AgentCompletionItem {
        let folder = path.ends_with('/');
        let insert = if kind == AgentKind::Codex {
            format!("{} ", path.trim_end_matches('/'))
        } else if folder {
            format!("@{path}")
        } else {
            format!("@{path} ")
        };
        let kind = if folder {
            AgentCompletionItemKind::Folder
        } else {
            AgentCompletionItemKind::File
        };
        AgentCompletionItem::new(path, "", &insert, kind)
    }
}

static COMPOUND: LazyLock<Regex> = LazyLock::new(|| {
    // Java's `\s` is ASCII whitespace; Rust's would be Unicode.
    Regex::new(r"(?:^|[^a-z0-9])[a-z0-9]+(?:[^a-z0-9 \t\n\x0B\x0C\r]+[a-z0-9]+)+")
        .expect("a valid pattern")
});

fn is_word_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// Kotlin's `Char.isWhitespace()` on one UTF-16 unit: half of a surrogate
/// pair is not whitespace.
fn is_space_unit(unit: u16) -> bool {
    char::from_u32(unit as u32).is_some_and(kt::is_whitespace)
}

/// The characters of `query` appear in `text` in order, by UTF-16 unit as
/// Kotlin's `indexOf(Char)` looks for them.
fn in_order(query: &str, text: &str) -> bool {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut at = 0;
    for unit in query.encode_utf16() {
        match text
            .get(at..)
            .and_then(|rest| rest.iter().position(|&u| u == unit))
        {
            Some(offset) => at += offset + 1,
            None => return false,
        }
    }
    true
}

/// Where a slash command comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentCommandSource {
    BuiltIn,
    Project,
    User,
    Plugin,
}

impl AgentCommandSource {
    pub const ALL: [AgentCommandSource; 4] = [
        AgentCommandSource::BuiltIn,
        AgentCommandSource::Project,
        AgentCommandSource::User,
        AgentCommandSource::Plugin,
    ];
}

/// One slash command an agent's CLI offers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentCommand {
    /// Without the `/`; a plugin's carries its name (`cloudflare:cf-cli`).
    pub name: String,
    pub description: String,
    /// What follows the command, as the CLI shows it (`<question>`); `None`
    /// when nothing does.
    pub hint: Option<String>,
    /// Other names the CLI also takes (Claude Code's `/review` for
    /// `/code-review`).
    pub aliases: Vec<String>,
    pub source: AgentCommandSource,
    /// The plugin that adds it.
    pub plugin: Option<String>,
}

impl AgentCommand {
    /// A built-in command with Kotlin's defaults: no hint, no aliases, no
    /// plugin.
    pub fn new(name: &str, description: &str) -> Self {
        AgentCommand {
            name: name.to_string(),
            description: description.to_string(),
            hint: None,
            aliases: Vec::new(),
            source: AgentCommandSource::BuiltIn,
            plugin: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentCompletionKind {
    Command,
    File,
}

impl AgentCompletionKind {
    pub const ALL: [AgentCompletionKind; 2] =
        [AgentCompletionKind::Command, AgentCompletionKind::File];
}

/// The word that would complete: `[start, end)` in the text, and what is
/// typed of it before the cursor. Positions are UTF-16 offsets.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentCompletionToken {
    pub kind: AgentCompletionKind,
    pub start: i32,
    pub end: i32,
    pub query: String,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentCompletionItem {
    /// `/model`, `src/app.ts`, `src/`
    pub label: String,
    /// A command's description; empty for a file.
    pub detail: String,
    /// What replaces the word.
    pub insert: String,
    pub kind: AgentCompletionItemKind,
    /// Who added a command: `user`, `project` or a plugin's name; `None` for
    /// the CLI's own.
    pub tag: Option<String>,
    /// What follows a command, as the CLI shows it (`[name]`, `<path>`).
    pub hint: Option<String>,
}

impl AgentCompletionItem {
    /// A row with Kotlin's defaults: no tag, no hint.
    pub fn new(label: &str, detail: &str, insert: &str, kind: AgentCompletionItemKind) -> Self {
        AgentCompletionItem {
            label: label.to_string(),
            detail: detail.to_string(),
            insert: insert.to_string(),
            kind,
            tag: None,
            hint: None,
        }
    }

    /// Enter on this row sends the message as well, as Claude Code and Codex
    /// run a command picked from their menus with Enter; on a file Enter only
    /// completes.
    pub fn enter_sends(&self) -> bool {
        self.kind == AgentCompletionItemKind::Command
    }

    /// A folder that keeps the list open inside it.
    pub fn opens_folder(&self) -> bool {
        self.kind == AgentCompletionItemKind::Folder && !self.insert.ends_with(' ')
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentCompletionItemKind {
    Command,
    File,
    Folder,
}

impl AgentCompletionItemKind {
    pub const ALL: [AgentCompletionItemKind; 3] = [
        AgentCompletionItemKind::Command,
        AgentCompletionItemKind::File,
        AgentCompletionItemKind::Folder,
    ];

    /// Kotlin's `name`, which the web server sends lowercased (`"folder"`).
    pub fn name(self) -> &'static str {
        match self {
            AgentCompletionItemKind::Command => "COMMAND",
            AgentCompletionItemKind::File => "FILE",
            AgentCompletionItemKind::Folder => "FOLDER",
        }
    }
}

/// The text after a completion, and where the cursor goes (a UTF-16 offset).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentCompletionEdit {
    pub text: String,
    pub cursor: i32,
}

/// Commands that come from files on the server: the person's and the
/// project's commands and skills, and Claude Code's enabled plugins. One
/// `exec` lists them all; nothing is written.
pub struct AgentCommandFiles;

impl AgentCommandFiles {
    pub const DONE_MARKER: &str = "xf-done";

    /// Where `home`'s CLI looks. Claude Code: its folder's `commands/` and
    /// `skills/`, and the project's `.claude/`. Grok Build also reads the
    /// person's `~/.claude` and `~/.agents/skills` (checked with Grok Build
    /// 1.0.92). Codex 0.172 and the Antigravity CLI 1.5 offer none.
    pub fn roots(home: &AgentHome, cwd: Option<&str>) -> Vec<AgentCommandFilesRoot> {
        let folder = home.path.trim_end_matches('/');
        let login = AgentPath::deleting_last_component(folder);
        // A session started in the home folder has no project folder of its own.
        let project = cwd.map(|cwd| cwd.trim_end_matches('/')).filter(|cwd| {
            !cwd.is_empty()
                && format!("{cwd}/.claude") != folder
                && format!("{cwd}/.grok") != folder
        });
        let mut roots: Vec<AgentCommandFilesRoot> = Vec::new();
        let mut add = |path: String, documents: AgentDocumentKind, source: AgentCommandSource| {
            if !roots
                .iter()
                .any(|root| root.path == path && root.documents == documents)
            {
                roots.push(AgentCommandFilesRoot {
                    path,
                    documents,
                    source,
                });
            }
        };
        use AgentCommandSource::{Project, User};
        use AgentDocumentKind::{Command, Skill};
        match home.kind {
            AgentKind::Claude => {
                if let Some(project) = project {
                    add(format!("{project}/.claude/commands"), Command, Project);
                    add(format!("{project}/.claude/skills"), Skill, Project);
                }
                add(format!("{folder}/commands"), Command, User);
                add(format!("{folder}/skills"), Skill, User);
            }
            AgentKind::Grok => {
                if let Some(project) = project {
                    add(format!("{project}/.claude/commands"), Command, Project);
                    add(format!("{project}/.claude/skills"), Skill, Project);
                }
                add(format!("{folder}/commands"), Command, User);
                add(format!("{folder}/skills"), Skill, User);
                add(format!("{login}/.claude/commands"), Command, User);
                add(format!("{login}/.claude/skills"), Skill, User);
                add(format!("{login}/.agents/skills"), Skill, User);
            }
            AgentKind::Codex | AgentKind::Agy => {}
        }
        roots
    }

    /// Prints each file's front matter and first lines, and Claude Code's
    /// plugin records. `None` when there is nothing to list.
    pub fn list_command(home: &AgentHome, cwd: Option<&str>) -> Option<String> {
        let roots = Self::roots(home, cwd);
        if roots.is_empty() {
            return None;
        }
        let mut lines: Vec<String> = Vec::new();
        for (index, root) in roots.iter().enumerate() {
            lines.push(format!("r={}", AgentShell::quote(&root.path)));
            lines.push(format!(
                r#"{} [ -f "$f" ] || continue; echo "xf-doc {index} $f"; {HEAD}; echo; echo xf-end; done"#,
                Self::r#loop(root.documents)
            ));
        }
        if home.kind == AgentKind::Claude {
            let folder = home.path.trim_end_matches('/');
            lines.push(format!("h={}", AgentShell::quote(folder)));
            lines.push(
                r#"if [ -f "$h/settings.json" ]; then echo xf-settings; head -c 65536 "$h/settings.json"; echo; echo xf-settings-end; fi"#
                    .to_string(),
            );
            // Each plugin's folder, from Claude Code's record of what is installed.
            lines.push(format!(
                r#"if [ -f "$h/plugins/installed_plugins.json" ]; then sed -n 's/.*"installPath"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$h/plugins/installed_plugins.json" | while IFS= read -r p; do echo "xf-plugin $p"; for f in "$p"/commands/*.md "$p"/skills/*/SKILL.md; do [ -f "$f" ] || continue; echo "xf-doc p $f"; {HEAD}; echo; echo xf-end; done; done; fi"#
            ));
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        Some(AgentShell::posix(&lines))
    }

    /// `None` when the output never reached the end marker.
    pub fn parse(output: &str, home: &AgentHome, cwd: Option<&str>) -> Option<Vec<AgentCommand>> {
        let mut reading = CommandFilesReading {
            home,
            roots: Self::roots(home, cwd),
            out: Vec::new(),
            plugin: None,
            doc: None,
            header: Vec::new(),
            body: Vec::new(),
            pending: Vec::new(),
        };
        let mut settings: Option<String> = None;
        let mut settings_lines: Vec<&str> = Vec::new();
        let mut in_settings = false;
        let mut in_body = false;
        let mut complete = false;
        for raw in output.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if in_settings {
                if line == "xf-settings-end" {
                    in_settings = false;
                    settings = Some(settings_lines.join("\n"));
                } else {
                    settings_lines.push(line);
                }
                continue;
            }
            let outside = reading.doc.is_none();
            if line == Self::DONE_MARKER && outside {
                complete = true;
            } else if line == "xf-settings" && outside {
                in_settings = true;
            } else if let Some(end) = AgentText::prefix_end(line, "xf-plugin ").filter(|_| outside)
            {
                reading.plugin = Some(line[end..].to_string());
            } else if let Some(end) = AgentText::prefix_end(line, "xf-doc ") {
                reading.finish();
                let rest = &line[end..];
                if let Some(space) = rest.find(' ').filter(|&space| space > 0) {
                    reading.doc = Some((rest[..space].to_string(), rest[space + 1..].to_string()));
                }
                reading.header = Vec::new();
                reading.body = Vec::new();
                in_body = false;
            } else if line == "xf-end" && !outside {
                reading.finish();
            } else if !outside {
                if line == "xf-body" && !in_body {
                    in_body = true;
                } else if in_body {
                    reading.body.push(line.to_string());
                } else {
                    reading.header.push(line.to_string());
                }
            }
        }
        if !complete {
            return None;
        }
        let enabled = Self::enabled_plugins(settings.as_deref());
        let mut out = reading.out;
        for (key, command) in reading.pending {
            if enabled.contains(&key) {
                out.push(command);
            }
        }
        Some(out)
    }

    /// A plugin's name and its key in `enabledPlugins` (`name@marketplace`),
    /// from where Claude Code put it: `plugins/cache/<marketplace>/<name>/<version>`.
    pub fn plugin_name(folder: &str) -> (String, String) {
        let parts = AgentText::split(folder.trim_end_matches('/'), '/', true);
        let from_end = |back: usize| parts.len().checked_sub(back).and_then(|at| parts.get(at));
        let name = from_end(2).or(parts.last()).copied().unwrap_or("");
        let marketplace = from_end(3).copied().unwrap_or("");
        (name.to_string(), format!("{name}@{marketplace}"))
    }

    /// The plugins `settings.json` turns on.
    pub fn enabled_plugins(settings: Option<&str>) -> IndexSet<String> {
        let Some(text) = settings else {
            return IndexSet::new();
        };
        // Kotlin turns away only a file it cannot read; every failure here is one.
        let Ok(root) = AgentSettingsJson::read(text.as_bytes()) else {
            return IndexSet::new();
        };
        let Some(AgentSettingsJsonValue::Obj(map)) = root.get("enabledPlugins") else {
            return IndexSet::new();
        };
        map.iter()
            .filter(|(_, on)| AgentSettingsJson::bool(on) == Some(true))
            .map(|(key, _)| key.clone())
            .collect()
    }

    fn r#loop(documents: AgentDocumentKind) -> &'static str {
        match documents {
            // Skills synced from the account sit one level deeper, under `synced/<account>/`.
            AgentDocumentKind::Skill => r#"for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"#,
            _ => r#"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#,
        }
    }
}

/// The front matter and the first lines of `$f`, as the Setup lists read them.
const HEAD: &str = r#"awk 'NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=1) exit }' "$f" 2>/dev/null | head -c 8192"#;

/// What `AgentCommandFiles::parse` keeps while it reads: the commands found,
/// the document under way, and the plugins' commands, which count once the
/// settings say the plugin is on.
struct CommandFilesReading<'a> {
    home: &'a AgentHome,
    roots: Vec<AgentCommandFilesRoot>,
    out: Vec<AgentCommand>,
    plugin: Option<String>,
    /// The root's index, or `p` for a plugin's file, and the file's path.
    doc: Option<(String, String)>,
    header: Vec<String>,
    body: Vec<String>,
    /// Each plugin command, with its plugin's key in `enabledPlugins`.
    pending: Vec<(String, AgentCommand)>,
}

impl CommandFilesReading<'_> {
    fn finish(&mut self) {
        let Some((root_key, path)) = self.doc.take() else {
            return;
        };
        let document = AgentFrontmatterDocument::new(Some(&self.header), "", "");
        let excerpt: Vec<String> = self
            .body
            .iter()
            .map(|line| AgentText::trim_spaces(line))
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        let hidden = |document: &AgentFrontmatterDocument| {
            document
                .value("user-invocable")
                .is_some_and(|value| value.to_lowercase() == "false")
        };
        let hint = document
            .value("argument-hint")
            .filter(|hint| !hint.is_empty());
        if root_key == "p" {
            let Some(folder) = self.plugin.clone() else {
                return;
            };
            let skill = AgentPath::last_component(&path) == "SKILL.md";
            if skill && hidden(&document) {
                return;
            }
            let (kind, root) = if skill {
                (AgentDocumentKind::Skill, format!("{folder}/skills"))
            } else {
                (AgentDocumentKind::Command, format!("{folder}/commands"))
            };
            let summary =
                AgentDocuments::summarize(kind, self.home.kind, &root, &path, &document, &excerpt);
            let (name, key) = AgentCommandFiles::plugin_name(&folder);
            let command = AgentCommand {
                name: format!("{name}:{}", summary.name),
                description: summary.description.or(summary.excerpt).unwrap_or_default(),
                hint,
                aliases: Vec::new(),
                source: AgentCommandSource::Plugin,
                plugin: Some(name),
            };
            self.pending.push((key, command));
            return;
        }
        let Some(index) = kt::to_int_or_null(&root_key) else {
            return;
        };
        let Some(root) = usize::try_from(index)
            .ok()
            .and_then(|at| self.roots.get(at))
        else {
            return;
        };
        if root.documents == AgentDocumentKind::Skill && hidden(&document) {
            return;
        }
        let summary = AgentDocuments::summarize(
            root.documents,
            self.home.kind,
            &root.path,
            &path,
            &document,
            &excerpt,
        );
        let source = root.source;
        self.out.push(AgentCommand {
            name: summary.name,
            description: summary.description.or(summary.excerpt).unwrap_or_default(),
            hint,
            aliases: Vec::new(),
            source,
            plugin: None,
        });
    }
}

/// A folder the CLI reads commands from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentCommandFilesRoot {
    pub path: String,
    pub documents: AgentDocumentKind,
    pub source: AgentCommandSource,
}

/// The files `@` offers, from the session's folder on the server: Git's list
/// where the folder is in a repository (tracked files and new ones it doesn't
/// ignore), else ripgrep's, else `find`, filtered there by the letters typed
/// so only a short list comes back. An empty word lists the folder itself.
pub struct AgentFileSearch;

impl AgentFileSearch {
    pub const DONE_MARKER: &str = "xf-done";

    /// The most lines the server sends back for one word.
    pub const MOST: i32 = 3000;

    pub fn command(cwd: &str, query: &str) -> String {
        let mut lines = vec![
            AgentShell::PATH_EXPORT.to_string(),
            format!(
                "cd {} 2>/dev/null || {{ echo {}; exit 0; }}",
                AgentShell::quote(cwd),
                Self::DONE_MARKER
            ),
        ];
        if query.is_empty() {
            lines.push(format!("ls -1Ap 2>/dev/null | head -n {}", Self::MOST));
        } else {
            lines.push(format!(
                "{}{}{}grep -i -e {} | head -n {}",
                "{ if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then git ls-files -co --exclude-standard 2>/dev/null; ",
                "elif command -v rg >/dev/null 2>&1; then rg --files --hidden --max-depth 8 -g '!.git' 2>/dev/null; ",
                r"else find . -maxdepth 8 -type f ! -path '*/.git/*' 2>/dev/null | sed 's|^\./||'; fi; } | ",
                AgentShell::quote(&Self::pattern(query)),
                Self::MOST
            ));
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// The paths, relative to the folder; `None` when the output never reached
    /// the end marker.
    pub fn parse(output: &str) -> Option<Vec<String>> {
        let lines: Vec<&str> = output
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        let end = lines.iter().rposition(|&line| line == Self::DONE_MARKER)?;
        Some(
            lines[..end]
                .iter()
                .filter(|line| !line.is_empty())
                .map(|line| line.to_string())
                .collect(),
        )
    }

    /// The paths for `query` out of what the server listed for `listed_for`,
    /// or `None` when that listing can't tell and the server is asked again.
    /// A word typed on from one listed whole holds its letters in order in
    /// what the shorter word's held, as `grep -i` takes them. The empty word
    /// lists only the folder's top level, and a listing cut at `MOST` lines
    /// may lack some.
    pub fn narrowed(listed_for: &str, paths: &[String], query: &str) -> Option<Vec<String>> {
        if listed_for == query {
            return Some(paths.to_vec());
        }
        if listed_for.is_empty()
            || !query.starts_with(listed_for)
            || paths.len() >= Self::MOST as usize
        {
            return None;
        }
        let letters = query.to_lowercase();
        Some(
            paths
                .iter()
                .filter(|path| in_order(&letters, &path.to_lowercase()))
                .cloned()
                .collect(),
        )
    }

    /// A basic regular expression for the letters of `query` in order, with
    /// anything between them (`a.b` becomes `a.*\..*b`).
    pub fn pattern(query: &str) -> String {
        query
            .chars()
            .map(|c| {
                if ".[]*^$\\".contains(c) {
                    format!("\\{c}")
                } else {
                    c.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(".*")
    }
}
