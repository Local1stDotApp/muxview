//! What the page is sent: the agent core's types as JSON objects and lists,
//! with the Kotlin server's short field names.

use indexmap::IndexMap;
use muxview_core::json::{JsonVal, JsonValObj};
use muxview_core::{
    AgentDialogLayout, AgentDialogLayoutCodeLine, AgentDialogLayoutPart, AgentHome, AgentKind,
    AgentModelName, AgentPath, AgentProject, AgentRestingScreen, AgentSession, AgentSessionScan,
    AgentStartOptions, CodexModelCatalog, HerdrAgent, HerdrAgentStatus, MarkdownBlock,
    MarkdownBlockMarker, MarkdownDocument, MarkdownInline, SessionTranscript,
    SessionTranscriptEntry, SessionTranscriptEntryKind, TranscriptFold, kt,
};

use crate::config::HostConfig;

/// A value that goes into a JSON object as the Kotlin server's maps take
/// it: `None` is `null`.
pub trait IntoJson {
    fn json(self) -> JsonVal;
}

impl IntoJson for JsonVal {
    fn json(self) -> JsonVal {
        self
    }
}

impl IntoJson for JsonValObj {
    fn json(self) -> JsonVal {
        JsonVal::Obj(self)
    }
}

impl IntoJson for Vec<JsonVal> {
    fn json(self) -> JsonVal {
        JsonVal::Arr(self)
    }
}

impl IntoJson for &str {
    fn json(self) -> JsonVal {
        JsonVal::Str(self.to_string())
    }
}

impl IntoJson for String {
    fn json(self) -> JsonVal {
        JsonVal::Str(self)
    }
}

impl IntoJson for &String {
    fn json(self) -> JsonVal {
        JsonVal::Str(self.clone())
    }
}

impl IntoJson for bool {
    fn json(self) -> JsonVal {
        JsonVal::Bool(self)
    }
}

impl IntoJson for i32 {
    fn json(self) -> JsonVal {
        JsonVal::Num(f64::from(self))
    }
}

impl IntoJson for i64 {
    fn json(self) -> JsonVal {
        // Every number the server sends fits a double exactly, as it does
        // in the Kotlin server's JSON.
        JsonVal::Num(self as f64)
    }
}

impl IntoJson for f64 {
    fn json(self) -> JsonVal {
        JsonVal::Num(self)
    }
}

impl IntoJson for Vec<String> {
    fn json(self) -> JsonVal {
        JsonVal::Arr(self.into_iter().map(JsonVal::Str).collect())
    }
}

impl IntoJson for &[&str] {
    fn json(self) -> JsonVal {
        JsonVal::Arr(
            self.iter()
                .map(|text| JsonVal::Str(text.to_string()))
                .collect(),
        )
    }
}

impl IntoJson for usize {
    fn json(self) -> JsonVal {
        JsonVal::Num(self as f64)
    }
}

impl<T: IntoJson> IntoJson for Option<T> {
    fn json(self) -> JsonVal {
        self.map_or(JsonVal::Null, IntoJson::json)
    }
}

/// A JSON object from `"key" => value` pairs, in order; a key given twice
/// keeps its first place and its last value, as Kotlin's `mapOf` does.
#[macro_export]
macro_rules! obj {
    ($($key:expr => $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut map = ::muxview_core::json::JsonValObj::new();
        $( map.insert(::std::string::String::from($key), $crate::views::IntoJson::json($value)); )*
        ::muxview_core::json::JsonVal::Obj(map)
    }};
}

/// A host as the page lists it.
pub fn host(config: &HostConfig) -> JsonVal {
    obj! {
        "id" => &config.id,
        "name" => &config.name,
        "herdr" => config.herdr,
    }
}

/// Where an agent keeps its folder.
pub fn home(home: &AgentHome) -> JsonVal {
    obj! {
        "kind" => home.kind.raw_value(),
        "name" => home.kind.display_name(),
        "path" => &home.path,
        "installed" => home.binary_installed,
    }
}

/// A running agent, as Herdr lists it.
pub fn agent(agent: &HerdrAgent) -> JsonVal {
    obj! {
        "id" => agent.id(),
        "kind" => agent.kind().map(AgentKind::raw_value),
        "status" => agent.status.raw_value(),
        "sessionId" => agent.session_id.as_ref().map(|id| id.to_lowercase()),
        "cwd" => agent.cwd.clone(),
        "title" => agent.title.clone(),
    }
}

/// Adds `more`'s fields after `base`'s, as Kotlin's map `+` does.
fn plus(base: JsonVal, more: JsonVal) -> JsonVal {
    match (base, more) {
        (JsonVal::Obj(mut base), JsonVal::Obj(more)) => {
            base.extend(more);
            JsonVal::Obj(base)
        }
        (base, _) => base,
    }
}

/// A session's row; `projects` names the folder it ran in, as the apps'
/// rows do, and `resting` is what the screen of its agent, at rest, says.
pub fn session(
    session: &AgentSession,
    live: Option<&HerdrAgent>,
    projects: &IndexMap<String, String>,
    resting: Option<&AgentRestingScreen>,
) -> JsonVal {
    let project = if session.has_project() {
        projects.get(&session.project_key()).cloned()
    } else {
        None
    };
    let row = obj! {
        "id" => &session.id,
        "title" => session.display_title(),
        "cwd" => session.cwd.clone(),
        "project" => project,
        "mtime" => session.mtime,
        "size" => session.size,
        "details" => !session.needs_details(),
    };
    plus(row, live_row(live, resting))
}

/// A running agent whose log is not listed, by the id the page opens it with.
pub fn other_agent(id: &str, agent: &HerdrAgent, resting: Option<&AgentRestingScreen>) -> JsonVal {
    let row = obj! {
        "id" => id,
        "title" => agent.session_title(),
        "folder" => agent.cwd.as_deref().map(AgentPath::last_component),
    };
    plus(row, live_row(Some(agent), resting))
}

/// The agent's state on a list row, as the apps word it: a Codex waiting at
/// a picker Herdr reads as idle shows as waiting, and one that ended its
/// turn shows how much it still runs in the background.
pub fn live_row(agent: Option<&HerdrAgent>, resting: Option<&AgentRestingScreen>) -> JsonVal {
    let Some(agent) = agent else {
        return obj! { "live" => JsonVal::Null };
    };
    let at_rest = agent.status.accepts_prompt();
    let asking = at_rest && resting.is_some_and(|resting| resting.asking);
    let background = resting.map_or(0, |resting| resting.background);
    let status = if asking {
        HerdrAgentStatus::Blocked
    } else {
        agent.status
    };
    obj! {
        "live" => status.raw_value(),
        "background" => (at_rest && !asking && background > 0).then_some(background),
    }
}

/// Claude Code's dialog sorted for a native card, as the apps draw it: its
/// parts in order, its choices and its key hints. A choice is picked by its
/// `position`, which the keys call turns into the keys the terminal takes.
pub fn dialog_layout(layout: &AgentDialogLayout) -> JsonVal {
    let parts: Vec<JsonVal> = layout
        .parts
        .iter()
        .map(|part| match part {
            AgentDialogLayoutPart::Tabs { text } => obj! { "type" => "tabs", "text" => text },
            AgentDialogLayoutPart::Title { text, note } => {
                obj! { "type" => "title", "text" => text, "note" => note.as_ref() }
            }
            AgentDialogLayoutPart::Text { text } => obj! { "type" => "text", "text" => text },
            AgentDialogLayoutPart::Code { lines } => obj! {
                "type" => "code",
                "lines" => lines
                    .iter()
                    .map(|line| {
                        let change = match line {
                            AgentDialogLayoutCodeLine::Plain { .. } => "plain",
                            AgentDialogLayoutCodeLine::Added { .. } => "added",
                            AgentDialogLayoutCodeLine::Removed { .. } => "removed",
                        };
                        obj! { "change" => change, "text" => line.text() }
                    })
                    .collect::<Vec<_>>(),
            },
            AgentDialogLayoutPart::Question { text } => {
                obj! { "type" => "question", "text" => text }
            }
        })
        .collect();
    let choices: Vec<JsonVal> = layout
        .choices
        .iter()
        .map(|choice| {
            obj! {
                "key" => choice.key.as_ref(),
                "label" => &choice.label,
                "note" => choice.note.as_ref(),
                "hint" => choice.hint.as_ref(),
                "detail" => choice.detail.as_ref(),
                "marked" => choice.marked,
                "checked" => choice.checked,
                "setApart" => choice.set_apart,
                "position" => choice.position,
            }
        })
        .collect();
    obj! { "parts" => parts, "choices" => choices, "footer" => layout.footer.as_ref() }
}

/// What a new session can start with: the permission modes, models and
/// efforts `kind` takes, the efforts by model where they differ (Codex's
/// and Grok Build's come from the list each keeps, `codex`). The page words
/// them; a Codex or Grok model carries the name and summary its list gives.
pub fn start_choices(kind: AgentKind, codex: Option<&CodexModelCatalog>) -> JsonVal {
    let models = AgentStartOptions::models(kind, codex);
    let listed = kind == AgentKind::Codex || kind == AgentKind::Grok;
    let rows: Vec<JsonVal> = models
        .iter()
        .map(|slug| {
            if listed {
                let detail = codex
                    .and_then(|codex| codex.model(slug))
                    .and_then(|model| model.summary.clone());
                obj! {
                    "id" => slug,
                    "title" => CodexModelCatalog::display_name(slug, codex),
                    "detail" => detail,
                }
            } else {
                obj! { "id" => slug }
            }
        })
        .collect();
    let mut efforts = JsonValObj::new();
    for model in std::iter::once(None).chain(models.iter().map(|slug| Some(slug.as_str()))) {
        let levels = AgentStartOptions::efforts_for(kind, model, codex);
        efforts.insert(model.unwrap_or("").to_string(), levels.json());
    }
    obj! {
        "modes" => AgentStartOptions::modes(kind),
        "models" => rows,
        "efforts" => efforts,
    }
}

/// How many folders the New session form offers.
pub const FORM_FOLDERS: usize = 30;

/// The folders a new session can start in, newest first: the newest 30 the
/// agent has worked in, and `keep` wherever it comes, for a project New
/// session was opened from.
pub fn projects(projects: &[AgentProject], keep: Option<&str>) -> Vec<JsonVal> {
    let known: Vec<&AgentProject> = projects
        .iter()
        .filter(|project| project.cwd.is_some())
        .collect();
    let late = known
        .iter()
        .skip(FORM_FOLDERS)
        .filter(|project| keep.is_some() && project.cwd.as_deref() == keep)
        .take(1);
    known
        .iter()
        .take(FORM_FOLDERS)
        .chain(late)
        .map(|project| obj! { "name" => &project.name, "cwd" => project.cwd.clone() })
        .collect()
}

/// The login's home folder, where the agent's folder sits. The Antigravity
/// CLI's is two folders down (`~/.gemini/antigravity-cli`), so the folder
/// above it is not home.
pub fn home_folder(home: &AgentHome) -> String {
    let suffix = format!("/{}", home.kind.folder_name());
    match home.path.strip_suffix(&suffix) {
        Some("") => "/".to_string(),
        Some(above) => above.to_string(),
        None => AgentPath::deleting_last_component(&home.path),
    }
}

/// Each project's name by its key. A session whose log is not read yet
/// takes the name its folder's newest read log gave.
pub fn project_names(sessions: &[AgentSession]) -> IndexMap<String, String> {
    AgentSessionScan::projects(sessions)
        .into_iter()
        .map(|project| (project.key, project.name))
        .collect()
}

/// A project's row: its name, folder, how many sessions ran there and when
/// the newest last changed.
pub fn project(project: &AgentProject) -> JsonVal {
    obj! {
        "key" => &project.key,
        "name" => &project.name,
        "cwd" => project.cwd.clone(),
        "count" => project.sessions.len(),
        "mtime" => project.latest(),
    }
}

/// What a Codex slash command sent from the page printed, which its log
/// never holds: `command` went after the first `after` entries.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutput {
    pub after: i32,
    pub command: String,
    pub text: String,
}

/// The log with what Codex's slash commands printed where they were sent:
/// the command as the person's message, its output as a note, as Claude
/// Code's own commands show and as the apps show them.
pub fn with_command_outputs(
    entries: &[SessionTranscriptEntry],
    outputs: &[CommandOutput],
) -> Vec<SessionTranscriptEntry> {
    let mut out = entries.to_vec();
    for output in outputs.iter().rev() {
        let at = usize::try_from(output.after.max(0))
            .unwrap_or(0)
            .min(out.len());
        let pair = [
            SessionTranscriptEntry::new(SessionTranscriptEntryKind::User, output.command.clone()),
            SessionTranscriptEntry::new(SessionTranscriptEntryKind::Note, output.text.clone()),
        ];
        out.splice(at..at, pair);
    }
    out
}

/// The conversation as rows: each run of tool calls is one, folded the way
/// Claude Code folds it.
pub fn items(entries: &[SessionTranscriptEntry]) -> Vec<JsonVal> {
    let mut items = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        if is_tool(&entries[index]) {
            let start = index;
            while index < entries.len() && is_tool(&entries[index]) {
                index += 1;
            }
            let run = &entries[start..index];
            items.push(obj! {
                "t" => "tools",
                "summary" => TranscriptFold::summary(run),
                "failed" => TranscriptFold::failed_count(run),
                "steps" => run.iter().map(entry).collect::<Vec<_>>(),
            });
            continue;
        }
        items.push(entry(&entries[index]));
        index += 1;
    }
    items
}

/// One entry of the conversation.
pub fn entry(entry: &SessionTranscriptEntry) -> JsonVal {
    let mut fields = JsonValObj::new();
    let mut put = |key: &str, value: JsonVal| {
        fields.insert(key.to_string(), value);
    };
    match &entry.kind {
        SessionTranscriptEntryKind::User => put("t", "user".json()),
        SessionTranscriptEntryKind::Assistant => {
            put("t", "assistant".json());
            put("blocks", blocks(&entry.text).json());
        }
        SessionTranscriptEntryKind::Thinking => put("t", "thinking".json()),
        SessionTranscriptEntryKind::Note => put("t", "note".json()),
        SessionTranscriptEntryKind::Tool { name } => {
            put("t", "call".json());
            put("name", name.json());
        }
        SessionTranscriptEntryKind::ToolResult { failed } => {
            put("t", "result".json());
            if *failed {
                put("failed", true.json());
            }
        }
        SessionTranscriptEntryKind::Compacted { automatic } => {
            put("t", "compacted".json());
            put("automatic", automatic.json());
        }
        SessionTranscriptEntryKind::Turn { at_millis } => {
            put("t", "turn".json());
            if let Some(at) = at_millis {
                put("at", at.json());
            }
        }
    }
    put("text", entry.text.as_str().json());
    if let Some(mark) = &entry.mark {
        put("mark", mark.json());
    }
    if let Some(reply) = &entry.reply {
        if let Some(at) = reply.at_millis {
            put("at", at.json());
        }
        if let Some(model) = &reply.model {
            put("model", AgentModelName::display(model).json());
        }
    }
    JsonVal::Obj(fields)
}

/// Claude Code's modes as its footer names them; Claude Code takes
/// "default" for Manual.
fn mode_words(mode: &str) -> Option<&'static str> {
    Some(match mode {
        "default" => "Manual",
        "acceptEdits" => "Accept edits",
        "plan" => "Plan",
        "auto" => "Auto",
        "bypassPermissions" => "Bypass permissions",
        _ => return None,
    })
}

/// What the log says about the run: the model and effort of the latest
/// answer and the mode, with a line in the words XFiles' apps use
/// ("Opus 5.5 · Effort: High · Manual").
pub fn run(transcript: &SessionTranscript) -> JsonVal {
    let run = &transcript.run;
    let model_name = run.model.as_deref().map(AgentModelName::display);
    let effort = run.effort.as_deref().map(|effort| {
        let mut chars = effort.chars();
        let first = chars.next().map(kt::uppercase_char);
        format!(
            "Effort: {}{}",
            first.map(String::from).unwrap_or_default(),
            chars.as_str()
        )
    });
    let mode = run
        .permission_mode
        .as_deref()
        .map(|mode| mode_words(mode).unwrap_or(mode).to_string());
    let words: Vec<String> = [model_name.clone(), effort, mode]
        .into_iter()
        .flatten()
        .collect();
    let label = words.join(" · ");
    obj! {
        "model" => run.model.clone(),
        // As the apps name it: "Opus 5.5", "GPT-6-Luna".
        "modelName" => model_name,
        "effort" => run.effort.clone(),
        "mode" => run.permission_mode.clone(),
        "label" => (!label.is_empty()).then_some(label),
    }
}

/// The blocks of an answer's Markdown.
pub fn blocks(text: &str) -> Vec<JsonVal> {
    MarkdownDocument::parse(text)
        .into_iter()
        .map(|block| match block {
            MarkdownBlock::Heading(heading) => obj! {
                "b" => "h",
                "level" => heading.level,
                "runs" => runs(&heading.text),
            },
            MarkdownBlock::Paragraph { text } => obj! { "b" => "p", "runs" => runs(&text) },
            MarkdownBlock::ListItem(item) => {
                let mut fields = obj! { "b" => "li", "depth" => item.depth };
                let marker = match &item.marker {
                    MarkdownBlockMarker::Bullet => obj! { "marker" => "•" },
                    MarkdownBlockMarker::Ordered { number } => obj! { "marker" => number },
                    MarkdownBlockMarker::Task { checked, .. } => obj! { "checked" => *checked },
                };
                fields = plus(fields, marker);
                plus(fields, obj! { "runs" => runs(&item.text) })
            }
            MarkdownBlock::Code { language, text } => obj! {
                "b" => "code",
                "lang" => language,
                "text" => text,
            },
            MarkdownBlock::Quote { text } => obj! { "b" => "quote", "runs" => runs(&text) },
            MarkdownBlock::Rule => obj! { "b" => "hr" },
            MarkdownBlock::Table { header, rows } => obj! {
                "b" => "table",
                "header" => header.iter().map(|cell| runs(cell).json()).collect::<Vec<_>>(),
                "rows" => rows
                    .iter()
                    .map(|row| row.iter().map(|cell| runs(cell).json()).collect::<Vec<_>>().json())
                    .collect::<Vec<_>>(),
            },
        })
        .collect()
}

/// Styled runs; a link is kept only where the page may open it (web and
/// mail).
pub fn runs(text: &str) -> Vec<JsonVal> {
    MarkdownInline::runs(text)
        .into_iter()
        .map(|run| {
            let mut fields = JsonValObj::new();
            fields.insert("text".into(), run.text.json());
            for (key, on) in [
                ("s", run.strong),
                ("e", run.emphasis),
                ("c", run.code),
                ("x", run.strike),
            ] {
                if on {
                    fields.insert(key.into(), true.json());
                }
            }
            if let Some(link) = run.link.filter(|link| MarkdownInline::is_openable(link)) {
                fields.insert("href".into(), link.json());
            }
            JsonVal::Obj(fields)
        })
        .collect()
}

/// The agent a path names.
pub fn kind(raw: &str) -> Option<AgentKind> {
    AgentKind::from_raw(raw)
}

fn is_tool(entry: &SessionTranscriptEntry) -> bool {
    matches!(
        entry.kind,
        SessionTranscriptEntryKind::Tool { .. } | SessionTranscriptEntryKind::ToolResult { .. }
    )
}
