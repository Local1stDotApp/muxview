//! What the page is sent: the agent core's types as JSON objects and lists,
//! with the page's short field names.

use indexmap::IndexMap;
use muxview_core::json::{Json, JsonObject};
use muxview_core::{
    AgentDialogLayout, AgentDialogLayoutCodeLine, AgentDialogLayoutPart, AgentHome, AgentKind,
    AgentLiveSwitch, AgentModelName, AgentPath, AgentProject, AgentRestingScreen, AgentRuns,
    AgentScreens, AgentSession, AgentSessionScan, AgentStartOptions, CodexModelCatalog, HerdrAgent,
    HerdrAgentStatus, MarkdownBlock, MarkdownBlockMarker, MarkdownDocument, MarkdownInline,
    SessionTranscriptAgent, SessionTranscriptEntry, SessionTranscriptEntryKind, TranscriptFold,
};

use crate::config::HostConfig;

/// A JSON object from `"key" => value` pairs, in order; a key given twice
/// keeps its first place and its last value, as in a map.
#[macro_export]
macro_rules! obj {
    ($($key:expr => $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut map = ::muxview_core::json::JsonObject::new();
        $( map.insert(::std::string::String::from($key), ::muxview_core::json::Json::from($value)); )*
        ::muxview_core::json::Json::Object(map)
    }};
}

/// A host as the page lists it.
pub fn host(config: &HostConfig) -> Json {
    obj! {
        "id" => &config.id,
        "name" => &config.name,
        "herdr" => config.herdr,
    }
}

/// Where an agent keeps its folder.
pub fn home(home: &AgentHome) -> Json {
    obj! {
        "kind" => home.kind.raw_value(),
        "name" => home.kind.display_name(),
        "path" => &home.path,
        "installed" => home.binary_installed,
    }
}

/// A running agent, as Herdr lists it.
pub fn agent(agent: &HerdrAgent) -> Json {
    obj! {
        "id" => agent.id(),
        "kind" => agent.kind().map(AgentKind::raw_value),
        "status" => agent.status.raw_value(),
        "sessionId" => agent.session_id.as_ref().map(|id| id.to_lowercase()),
        "cwd" => agent.cwd.clone(),
        "title" => agent.title.clone(),
    }
}

/// Adds `more`'s fields after `base`'s, as a map union does.
pub(crate) fn plus(base: Json, more: Json) -> Json {
    match (base, more) {
        (Json::Object(mut base), Json::Object(more)) => {
            base.extend(more);
            Json::Object(base)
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
) -> Json {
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
pub fn other_agent(id: &str, agent: &HerdrAgent, resting: Option<&AgentRestingScreen>) -> Json {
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
pub fn live_row(agent: Option<&HerdrAgent>, resting: Option<&AgentRestingScreen>) -> Json {
    let Some(agent) = agent else {
        return obj! { "live" => Json::Null };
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

/// The dialog on Claude Code's screen that Herdr reads as idle or working:
/// what it asks as it starts, or before a switch made during a turn. The page
/// draws it as one Herdr sees, so its choices are picked the same way. None
/// when none is up.
pub fn unseen_dialog(kind: AgentKind, screen: &str) -> Option<AgentDialogLayout> {
    if kind != AgentKind::Claude {
        return None;
    }
    AgentScreens::idle_dialog(kind, screen)?;
    AgentDialogLayout::claude(screen)
}

/// Claude Code's dialog sorted for a native card, as the apps draw it: its
/// parts in order, its choices and its key hints. A choice is picked by its
/// `position`, which the keys call turns into the keys the terminal takes.
pub fn dialog_layout(layout: &AgentDialogLayout) -> Json {
    let parts: Vec<Json> = layout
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
    let choices: Vec<Json> = layout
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
/// and Grok Build's come from the list each keeps, `codex`), and whether it
/// has Ultracode. The page words them; a Codex or Grok model carries the name
/// and summary its list gives.
pub fn start_choices(kind: AgentKind, codex: Option<&CodexModelCatalog>) -> Json {
    let models = AgentStartOptions::models(kind, codex);
    let listed = kind == AgentKind::Codex || kind == AgentKind::Grok;
    let rows: Vec<Json> = models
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
    let mut efforts = JsonObject::new();
    for model in std::iter::once(None).chain(models.iter().map(|slug| Some(slug.as_str()))) {
        let levels = AgentStartOptions::efforts_for(kind, model, codex);
        efforts.insert(model.unwrap_or("").to_string(), levels.into());
    }
    obj! {
        "modes" => AgentStartOptions::modes(kind),
        "models" => rows,
        "efforts" => efforts,
        "ultracode" => kind == AgentKind::Claude,
    }
}

/// How many folders the New session form offers.
pub const FORM_FOLDERS: usize = 30;

/// The folders a new session can start in, newest first: the newest 30 the
/// agent has worked in, and `keep` wherever it comes, for a project New
/// session was opened from.
pub fn projects(projects: &[AgentProject], keep: Option<&str>) -> Vec<Json> {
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
pub fn project(project: &AgentProject) -> Json {
    obj! {
        "key" => &project.key,
        "name" => &project.name,
        "cwd" => project.cwd.clone(),
        "count" => project.sessions.len(),
        "mtime" => project.latest(),
    }
}

/// The conversation as rows: each run of tool calls is one, summed up in
/// `agent`'s words (`TranscriptFold::summary`); the run that starts at
/// `under_way` (`TranscriptFold::run_under_way`) reads as running.
pub fn items(
    entries: &[SessionTranscriptEntry],
    agent: SessionTranscriptAgent,
    under_way: Option<i32>,
) -> Vec<Json> {
    let mut items = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        if is_tool(&entries[index]) {
            let start = index;
            while index < entries.len() && is_tool(&entries[index]) {
                index += 1;
            }
            let run = &entries[start..index];
            let running = under_way == Some(start as i32);
            items.push(obj! {
                "t" => "tools",
                "summary" => TranscriptFold::summary(run, agent, running),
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
pub fn entry(entry: &SessionTranscriptEntry) -> Json {
    let mut fields = JsonObject::new();
    let mut put = |key: &str, value: Json| {
        fields.insert(key.to_string(), value);
    };
    match &entry.kind {
        SessionTranscriptEntryKind::User => put("t", "user".into()),
        SessionTranscriptEntryKind::Assistant => {
            put("t", "assistant".into());
            put("blocks", blocks(&entry.text).into());
        }
        SessionTranscriptEntryKind::Thinking => put("t", "thinking".into()),
        SessionTranscriptEntryKind::Note => put("t", "note".into()),
        SessionTranscriptEntryKind::Tool { name } => {
            put("t", "call".into());
            put("name", name.into());
        }
        SessionTranscriptEntryKind::ToolResult { failed } => {
            put("t", "result".into());
            if *failed {
                put("failed", true.into());
            }
        }
        SessionTranscriptEntryKind::Compacted { automatic } => {
            put("t", "compacted".into());
            put("automatic", (*automatic).into());
        }
        SessionTranscriptEntryKind::Turn { at_millis } => {
            put("t", "turn".into());
            if let Some(at) = *at_millis {
                put("at", at.into());
            }
        }
    }
    put("text", entry.text.as_str().into());
    if let Some(mark) = &entry.mark {
        put("mark", mark.into());
    }
    if let Some(reply) = &entry.reply {
        if let Some(at) = reply.at_millis {
            put("at", at.into());
        }
        if let Some(model) = &reply.model {
            put("model", AgentModelName::display(model).into());
        }
    }
    Json::Object(fields)
}

/// What a session runs, for the line under its title and the menu that
/// switches it. Grok Build and the Antigravity CLI save some switches as
/// their own default: with the file each makes them save in from here, as the
/// page asks before one does.
pub fn session_runs(kind: AgentKind, runs: &AgentRuns) -> Json {
    let mode = runs.mode.as_deref();
    let shown = obj! {
        "mode" => mode,
        "model" => runs.model.as_deref(),
        "alias" => runs.alias.as_deref(),
        "effort" => runs.effort.as_deref(),
        "plan" => runs.plan,
        "ultracode" => runs.ultracode,
    };
    if !kind.switches_live() {
        return shown;
    }
    let mut modes = JsonObject::new();
    for target in kind.live_modes() {
        let saves = kind.live_mode_saves(mode, target);
        modes.insert(target.to_string(), saves.into());
    }
    let saves = obj! {
        "modes" => modes,
        "picker" => kind.live_switch_saves(AgentLiveSwitch::Model),
    };
    plus(shown, obj! { "saves" => saves })
}

/// The blocks of an answer's Markdown.
pub fn blocks(text: &str) -> Vec<Json> {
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
                "header" => header.iter().map(|cell| Json::from(runs(cell))).collect::<Vec<_>>(),
                "rows" => rows
                    .iter()
                    .map(|row| row.iter().map(|cell| Json::from(runs(cell))).collect::<Vec<_>>())
                    .collect::<Vec<_>>(),
            },
        })
        .collect()
}

/// Styled runs; a link is kept only where the page may open it (web and
/// mail).
pub fn runs(text: &str) -> Vec<Json> {
    MarkdownInline::runs(text)
        .into_iter()
        .map(|run| {
            let mut fields = JsonObject::new();
            fields.insert("text".into(), run.text.into());
            for (key, on) in [
                ("s", run.strong),
                ("e", run.emphasis),
                ("c", run.code),
                ("x", run.strike),
            ] {
                if on {
                    fields.insert(key.into(), true.into());
                }
            }
            if let Some(link) = run.link.filter(|link| MarkdownInline::is_openable(link)) {
                fields.insert("href".into(), link.into());
            }
            Json::Object(fields)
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
