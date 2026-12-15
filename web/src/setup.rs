//! Setup, as the apps' Setup tab: the agent's instructions, its documents
//! (skills, subagents, commands, memory, rules), its settings and plugins,
//! read with one command each and changed through SFTP. Each change reads the
//! file again first and replaces only what the form changed; a file the host
//! changed since the page read it is not written over.

use http::StatusCode;
use indexmap::{IndexMap, IndexSet};
use muxview_core::json::{JsonVal, JsonValObj};
use muxview_core::{
    AgentClaudeSettings, AgentDocumentKind, AgentDocumentSummary, AgentDocuments, AgentError,
    AgentFrontmatterDocument, AgentHome, AgentKind, AgentPath, AgentPermissions, AgentPlugins,
    AgentProject, AgentSessionScan, AgentSetupSummary, CodexConfigToml, CodexModelCatalog, Result,
};

use crate::api::{Call, WebError, WebResult, WebState, body, denied, handled, io, target};
use crate::hosts::Host;
use crate::http::Reply;
use crate::ssh::Sftp;
use crate::views::IntoJson;
use crate::{obj, views};

/// The agent's files as Setup reads and changes them, over SFTP: what the
/// apps' `AgentFiles` is to their forms. Paths are absolute on the host.
pub struct SetupFiles<'a>(pub &'a Sftp);

impl SetupFiles<'_> {
    /// As the apps read the agent's files: settings and documents are far
    /// smaller.
    pub const READ_LIMIT: u64 = 4 * 1024 * 1024;

    /// When the file at `path` last changed, in milliseconds since 1970;
    /// none when it is not there.
    pub fn modified_at(&self, path: &str) -> Result<Option<i64>> {
        Ok(self
            .0
            .stat_existence(path)?
            .map(|attributes| i64::from(attributes.mtime) * 1000))
    }

    pub fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.0.stat_existence(path)?.is_some())
    }

    /// The file's bytes; none when it is not there. Fails when it is a
    /// folder or larger than [`Self::READ_LIMIT`].
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let Some(attributes) = self.0.stat_existence(path)? else {
            return Ok(None);
        };
        let name = AgentPath::last_component(path);
        if attributes.is_dir {
            return Err(AgentError::io(format!("{name} is a folder")));
        }
        let too_large = || {
            AgentError::io(format!(
                "{name} is larger than {} MB",
                Self::READ_LIMIT / (1024 * 1024)
            ))
        };
        if attributes.size > Self::READ_LIMIT {
            return Err(too_large());
        }
        // A file that grew past the limit since the look is not read on.
        self.0
            .read_capped(path, Self::READ_LIMIT)?
            .map(Some)
            .ok_or_else(too_large)
    }

    /// Writes `bytes` over the file at `path`, or makes it; a file that is
    /// there keeps its permissions.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<()> {
        self.0.write(path, bytes)
    }

    /// Makes `path` and the folders above it that are not there yet.
    pub fn make_folders(&self, path: &str) -> Result<()> {
        self.0.mkdirs(path)
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.0.rename(from, to)
    }

    /// Deletes the file, or the folder with all it holds; a link goes, not
    /// what it points to.
    pub fn delete(&self, path: &str) -> Result<()> {
        if self.0.lstat(path)?.is_dir {
            for name in self.0.ls(path)? {
                if name == "." || name == ".." {
                    continue;
                }
                self.delete(&AgentPath::appending(path, &name))?;
            }
            self.0.rmdir(path)
        } else {
            self.0.rm(path)
        }
    }
}

impl Host {
    /// The host's files over SFTP, for Setup. Blocking.
    pub fn files<T>(&self, mut block: impl FnMut(&SetupFiles) -> WebResult<T>) -> WebResult<T> {
        self.ssh.with_sftp(|sftp| block(&SetupFiles(sftp)))
    }

    /// Reads the agent's `settings.json` again, changes it, and writes it
    /// back. Blocking.
    pub fn edit_settings(
        &self,
        home: &AgentHome,
        change: impl Fn(&[u8]) -> Result<Vec<u8>>,
    ) -> WebResult<()> {
        let path = AgentPath::appending(&home.path, "settings.json");
        self.files(|files| {
            let changed = change(&files.read(&path)?.unwrap_or_default())?;
            Ok(files.write(&path, &changed)?)
        })
    }

    /// Reads the agent's `config.toml` again, changes it, and writes it
    /// back. Blocking.
    pub fn edit_config(&self, home: &AgentHome, change: impl Fn(&str) -> String) -> WebResult<()> {
        let path = AgentPath::appending(&home.path, "config.toml");
        self.files(|files| {
            let text = files
                .read(&path)?
                .map(|data| text(&data))
                .unwrap_or_default();
            Ok(files.write(&path, change(&text).as_bytes())?)
        })
    }
}

/// A file's bytes as text, decoded lossily: a sequence that is not
/// UTF-8 becomes U+FFFD.
fn text(data: &[u8]) -> String {
    String::from_utf8_lossy(data).into_owned()
}

/// Which of the host's files Setup may read and change: the agent's own.
pub struct SetupPaths;

impl SetupPaths {
    /// Whether `path` is inside `home`'s folder, or the instructions file
    /// the agent reads beside it.
    pub fn allowed(path: &str, home: &AgentHome) -> bool {
        if !plain(path) {
            return false;
        }
        path.starts_with(&format!("{}/", home.path.trim_end_matches('/')))
            || path == home.kind.instructions_path(&home.path)
    }

    /// Whether `item` is one of `kind`'s documents under `home`: below its
    /// folder, never the folder itself.
    pub fn document(item: &str, kind: AgentDocumentKind, home: &AgentHome) -> bool {
        if !plain(item) {
            return false;
        }
        let folder = AgentPath::appending(&home.path, kind.folder(home.kind));
        item.starts_with(&format!("{folder}/"))
    }
}

/// An absolute path with no empty, `.` or `..` parts, so it means what it says.
fn plain(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    if path.contains('\0') {
        return false;
    }
    !rest
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
}

/// What the Setup tab and its pages show, as the page reads it.
pub struct SetupViews;

impl SetupViews {
    /// `~/.claude/skills/x/SKILL.md`: a path in the agent's folder the way
    /// the person knows it.
    pub fn shown(path: &str, home: &AgentHome) -> String {
        let root = home.path.trim_end_matches('/');
        if path == root || path.starts_with(&format!("{root}/")) {
            format!("~/{}{}", home.kind.folder_name(), &path[root.len()..])
        } else {
            path.to_string()
        }
    }

    /// The instructions file the agent reads, and how its row names it.
    pub fn instructions(home: &AgentHome, summary: Option<&AgentSetupSummary>) -> (String, String) {
        let kind = home.kind;
        // Codex reads AGENTS.override.md instead of AGENTS.md when it has text.
        let name = if kind == AgentKind::Codex && summary.is_some_and(|it| it.codex_override) {
            "AGENTS.override.md"
        } else {
            kind.instructions_file_name()
        };
        match kind {
            AgentKind::Codex => (AgentPath::appending(&home.path, name), name.to_string()),
            // The Antigravity CLI reads Gemini's GEMINI.md, beside its own
            // folder.
            AgentKind::Agy => (
                kind.instructions_path(&home.path),
                "~/.gemini/GEMINI.md".to_string(),
            ),
            _ => (kind.instructions_path(&home.path), name.to_string()),
        }
    }

    pub fn setup(
        home: &AgentHome,
        host_name: &str,
        can_start: bool,
        summary: &AgentSetupSummary,
        codex: Option<&CodexModelCatalog>,
    ) -> JsonVal {
        let kind = home.kind;
        let (instructions_path, instructions_shown) = Self::instructions(home, Some(summary));
        // A settings.json that can't be read shows as one that sets nothing,
        // as in the apps.
        let claude = (kind == AgentKind::Claude).then(|| {
            summary
                .settings
                .as_deref()
                .and_then(|settings| AgentClaudeSettings::from_settings(settings).ok())
                .unwrap_or_default()
        });
        let config = (kind == AgentKind::Codex)
            .then(|| summary.settings.as_deref().map(text).unwrap_or_default());
        let installed = summary
            .installed_plugins
            .as_deref()
            .map(AgentPlugins::installed)
            .unwrap_or_default();
        let codex_value = |key: &str, known: &[&str]| {
            config.as_ref().map(|config| {
                obj! {
                    "value" => CodexConfigToml::value(key, config),
                    "editable" => CodexConfigToml::editable(key, config),
                    "known" => known,
                }
            })
        };
        let counts: JsonValObj = AgentDocumentKind::ALL
            .iter()
            .map(|it| (it.raw_value().to_string(), summary.count(*it).json()))
            .collect();
        let plugins: Vec<JsonVal> = installed
            .iter()
            .map(|key| {
                let (name, marketplace) = AgentPlugins::split(key);
                let enabled = claude
                    .as_ref()
                    .and_then(|claude| claude.enabled_plugins.get(key))
                    == Some(&true);
                obj! {
                    "key" => key,
                    "name" => name,
                    "marketplace" => marketplace,
                    "enabled" => enabled,
                }
            })
            .collect();
        let codex_plugins: Vec<JsonVal> = summary
            .codex_plugins
            .iter()
            .map(|it| {
                obj! {
                    "name" => &it.name,
                    "title" => &it.display_name,
                    "summary" => it.summary.as_deref(),
                    "version" => it.version.as_deref(),
                    "marketplace" => &it.marketplace,
                }
            })
            .collect();
        // The models Codex's `/model` lists, in its words.
        let models: Vec<JsonVal> = codex
            .map(CodexModelCatalog::listed)
            .unwrap_or_default()
            .iter()
            .map(|it| {
                obj! {
                    "id" => &it.slug,
                    "title" => &it.display_name,
                    "detail" => it.summary.as_deref(),
                }
            })
            .collect();
        obj! {
            "home" => views::home(home),
            "host" => host_name,
            "speaker" => kind.speaker_name(),
            "canStart" => can_start,
            "folderShown" => format!("~/{}", kind.folder_name()),
            "counts" => counts,
            "syncedSkills" => summary.synced_skills,
            "instructions" => obj! { "path" => instructions_path, "shown" => instructions_shown },
            "settingsFile" => obj! {
                "name" => kind.settings_file_name(),
                "path" => AgentPath::appending(&home.path, kind.settings_file_name()),
            },
            "claude" => claude.as_ref().map(|claude| obj! {
                "model" => claude.selected_model(),
                "mode" => claude.permission_mode.as_deref(),
                "models" => optional_texts(claude.offered_models()),
            }),
            "plugins" => plugins,
            "codexPlugins" => codex_plugins,
            "codex" => config.as_ref().map(|config| obj! {
                "model" => CodexConfigToml::value(CodexConfigToml::MODEL, config),
                CodexConfigToml::APPROVAL_POLICY => codex_value(
                    CodexConfigToml::APPROVAL_POLICY,
                    CodexConfigToml::APPROVAL_POLICIES,
                ),
                CodexConfigToml::SANDBOX_MODE => codex_value(
                    CodexConfigToml::SANDBOX_MODE,
                    CodexConfigToml::SANDBOX_MODES,
                ),
            }),
            "models" => models,
        }
    }

    pub fn document(item: &AgentDocumentSummary, home: &AgentHome) -> JsonVal {
        obj! {
            "path" => &item.path,
            "shown" => Self::shown(&item.path, home),
            "item" => item.item_path(),
            "name" => &item.name,
            "description" => item.description.as_deref(),
            "excerpt" => item.excerpt.as_deref(),
            "readOnly" => item.read_only,
            "group" => item.group.as_deref(),
        }
    }

    /// Memory notes are grouped by project: each group's folder with the
    /// project's name.
    pub fn project_names(
        items: &[AgentDocumentSummary],
        projects: &[AgentProject],
    ) -> IndexMap<String, String> {
        let known: IndexMap<String, String> = projects
            .iter()
            .map(|it| (AgentPath::last_component(&it.key), it.name.clone()))
            .collect();
        let mut names = IndexMap::new();
        for group in items
            .iter()
            .filter_map(|it| it.group.as_deref().filter(|group| !group.is_empty()))
        {
            if names.contains_key(group) {
                continue;
            }
            let name = known
                .get(group)
                .cloned()
                .unwrap_or_else(|| AgentSessionScan::project_name(None, group));
            names.insert(group.to_string(), name);
        }
        names
    }
}

/// A list whose missing entries are JSON's nulls, as the offered models'
/// "the default" is.
fn optional_texts(texts: Vec<Option<String>>) -> Vec<JsonVal> {
    texts.into_iter().map(IntoJson::json).collect()
}

/// A call the page should not have made, or one the host's files turned
/// down, with a code the page words.
pub fn refused(status: StatusCode, code: &str, message: &str) -> WebError {
    WebError::Refused {
        status,
        code: code.to_string(),
        message: message.to_string(),
    }
}

fn name_taken() -> WebError {
    refused(StatusCode::CONFLICT, "name_taken", "That name is taken")
}

fn not_a_document() -> WebError {
    refused(
        StatusCode::FORBIDDEN,
        "outside_folder",
        "That is not one of the agent's documents",
    )
}

fn no_such_setting(home: &AgentHome) -> WebError {
    let message = format!("{} has no such setting here", home.kind.display_name());
    refused(StatusCode::NOT_FOUND, "no_such_setting", &message)
}

/// The list the path names, if this agent keeps one.
fn document_kind(call: &Call, home: &AgentHome) -> WebResult<AgentDocumentKind> {
    AgentDocumentKind::from_raw(&call.param("doc"))
        .filter(|kind| kind.available(home.kind))
        .ok_or_else(|| {
            let message = format!("{} has no such list", home.kind.display_name());
            refused(StatusCode::NOT_FOUND, "no_such_list", &message)
        })
}

fn allowed_path(path: Option<&str>, home: &AgentHome) -> WebResult<String> {
    match path {
        Some(path) if SetupPaths::allowed(path, home) => Ok(path.to_string()),
        _ => Err(refused(
            StatusCode::FORBIDDEN,
            "outside_folder",
            "That file is outside the agent's folder",
        )),
    }
}

/// A string field of the body; none for another kind of value.
fn text_field(body: Option<&JsonVal>, key: &str) -> Option<String> {
    body?.get(key)?.as_str().map(str::to_string)
}

fn ok() -> Reply {
    Reply::json(StatusCode::OK, &obj! { "ok" => true })
}

macro_rules! target_or_answer {
    ($state:expr, $call:expr, $mutating:expr) => {{
        if let Some(answer) = denied($state, &$call, $mutating) {
            return answer;
        }
        match target($state, &$call).await {
            Ok(target) => target,
            Err(answer) => return answer,
        }
    }};
}

pub async fn setup(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let answer = io(move || {
        let output = host.remote.run(&AgentSetupSummary::command(&home), 30)?;
        let summary = AgentSetupSummary::parse(&output)
            .ok_or_else(|| AgentError::io("The server did not finish reading the setup"))?;
        let codex = if home.kind == AgentKind::Codex {
            host.remote.codex_models(&home).ok().flatten()
        } else {
            None
        };
        // New Session shows over every tab, as in the apps.
        let live = if host.config.herdr {
            host.remote.live_state().ok()
        } else {
            None
        };
        let can_start = host.can_start(&home, live.as_ref());
        Ok(SetupViews::setup(
            &home,
            &host.config.name,
            can_start,
            &summary,
            codex.as_ref(),
        ))
    })
    .await;
    handled(
        call,
        answer.map(|answer| Reply::json(StatusCode::OK, &answer)),
    )
}

pub async fn documents(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let answer = match document_kind(call, &home) {
        Err(error) => Err(error),
        Ok(kind) => {
            io(move || {
                let output = host
                    .remote
                    .run(&AgentDocuments::list_command(kind, &home), 30)?;
                let items = AgentDocuments::parse_list(&output, kind, &home).ok_or_else(|| {
                    refused(
                        StatusCode::BAD_GATEWAY,
                        "list_incomplete",
                        "The server did not finish the list",
                    )
                })?;
                // Named as on the Projects tab: from each project's newest
                // log, read now where it was not read yet.
                let projects = if kind == AgentDocumentKind::Memory {
                    SetupViews::project_names(
                        &items,
                        &host.projects(&home, usize::MAX).unwrap_or_default(),
                    )
                } else {
                    IndexMap::new()
                };
                // Where a new one goes, with "{name}" for the name typed.
                let new_shown = kind.can_create().then(|| {
                    let location = AgentDocuments::new_location(kind, &home, "{name}");
                    SetupViews::shown(
                        &AgentPath::appending(&location.folder, &location.file),
                        &home,
                    )
                });
                let projects: JsonValObj = projects
                    .into_iter()
                    .map(|(group, name)| (group, JsonVal::Str(name)))
                    .collect();
                let items: Vec<JsonVal> = items
                    .iter()
                    .map(|item| SetupViews::document(item, &home))
                    .collect();
                Ok(obj! {
                    "items" => items,
                    "projects" => projects,
                    "host" => &host.config.name,
                    "newShown" => new_shown,
                })
            })
            .await
        }
    };
    handled(
        call,
        answer.map(|answer| Reply::json(StatusCode::OK, &answer)),
    )
}

/// One document as a form: its description and Markdown text.
pub async fn document(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let path = call.query.get("path").map(str::to_string);
    let answer = async {
        let kind = document_kind(call, &home)?;
        let path = path
            .filter(|path| SetupPaths::document(path, kind, &home))
            .ok_or_else(not_a_document)?;
        io(move || {
            let data = host.files(|files| Ok(files.read(&path)?))?.ok_or_else(|| {
                let message = format!("{} is no longer there", AgentPath::last_component(&path));
                refused(StatusCode::NOT_FOUND, "gone", &message)
            })?;
            let document = AgentFrontmatterDocument::from_text(&text(&data));
            let description = document.value("description").unwrap_or_default();
            Ok(obj! {
                "description" => description.trim(),
                "body" => &document.body,
            })
        })
        .await
    }
    .await;
    handled(
        call,
        answer.map(|answer| Reply::json(StatusCode::OK, &answer)),
    )
}

pub async fn create_document(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let body = body(&mut call).await;
    let answer = async {
        let kind = document_kind(&call, &home)?;
        if !kind.can_create() {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                "cannot_create",
                "Only skills and subagents can be made here",
            ));
        }
        let name = text_field(body.as_ref(), "name")
            .unwrap_or_default()
            .trim()
            .to_string();
        let description = text_field(body.as_ref(), "description")
            .unwrap_or_default()
            .trim()
            .to_string();
        let text = text_field(body.as_ref(), "body").unwrap_or_default();
        if let Some(problem) = AgentDocuments::name_problem(&name, kind) {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                &problem,
                "That name can't be used",
            ));
        }
        // Claude Code needs a subagent's description, and Codex skips a skill
        // without one.
        if description.is_empty()
            && (kind == AgentDocumentKind::Subagent
                || (kind == AgentDocumentKind::Skill && home.kind == AgentKind::Codex))
        {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                "description_required",
                "A description is required",
            ));
        }
        io(move || {
            let location = AgentDocuments::new_location(kind, &home, &name);
            let file = AgentPath::appending(&location.folder, &location.file);
            let item = if kind == AgentDocumentKind::Skill {
                location.folder.clone()
            } else {
                file.clone()
            };
            host.files(|files| {
                if files.exists(&item)? {
                    return Err(name_taken());
                }
                files.make_folders(&location.folder)?;
                let made = AgentDocuments::new_text(kind, &name, &description, &text);
                Ok(files.write(&file, made.as_bytes())?)
            })?;
            Ok(file)
        })
        .await
    }
    .await;
    handled(
        &call,
        answer.map(|path| Reply::json(StatusCode::OK, &obj! { "path" => path })),
    )
}

/// Saves what the form changed: the name (a skill's folder and a subagent's
/// file follow it), the description, the text.
pub async fn save_document(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let body = body(&mut call).await;
    let answer = async {
        let kind = document_kind(&call, &home)?;
        let start = text_field(body.as_ref(), "path")
            .filter(|start| SetupPaths::document(start, kind, &home))
            .ok_or_else(not_a_document)?;
        let saved_name = text_field(body.as_ref(), "savedName").unwrap_or_default();
        let name = text_field(body.as_ref(), "name")
            .map(|name| name.trim().to_string())
            .filter(|name| kind.names_file() && *name != saved_name);
        let description = text_field(body.as_ref(), "description").map(|it| it.trim().to_string());
        let text = text_field(body.as_ref(), "body");
        if let Some(name) = &name
            && let Some(problem) = AgentDocuments::name_problem(name, kind)
        {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                &problem,
                "That name can't be used",
            ));
        }
        io(move || {
            host.files(|files| {
                let mut path = start.clone();
                if let Some(name) = &name {
                    let skill = kind == AgentDocumentKind::Skill;
                    let item = if skill {
                        AgentPath::deleting_last_component(&start)
                    } else {
                        start.clone()
                    };
                    let item_name = AgentPath::last_component(&item);
                    let named_after_it = if skill {
                        item_name == saved_name
                    } else {
                        item_name == format!("{saved_name}.md")
                    };
                    if named_after_it {
                        let wanted = if skill {
                            name.clone()
                        } else {
                            format!("{name}.md")
                        };
                        let target = AgentPath::appending(
                            &AgentPath::deleting_last_component(&item),
                            &wanted,
                        );
                        if files.exists(&target)? {
                            return Err(name_taken());
                        }
                        files.rename(&item, &target)?;
                        path = if skill {
                            AgentPath::appending(&target, "SKILL.md")
                        } else {
                            target
                        };
                    }
                }
                // Read again: only what the form changed is replaced.
                let now = files.read(&path)?.map(|data| self::text(&data));
                let mut document = AgentFrontmatterDocument::from_text(&now.unwrap_or_default());
                if let Some(name) = &name {
                    document.set("name", Some(name));
                }
                if let Some(description) = &description {
                    let value = (!description.is_empty()).then_some(description.as_str());
                    document.set("description", value);
                }
                if let Some(text) = &text {
                    document.body = text.clone();
                }
                files.write(&path, document.text().as_bytes())?;
                Ok(path)
            })
        })
        .await
    }
    .await;
    handled(
        &call,
        answer.map(|path| Reply::json(StatusCode::OK, &obj! { "path" => path })),
    )
}

/// There is no Recycle Bin here: the page asks first, as for any delete
/// that can't be undone.
pub async fn delete_document(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let item = call.query.get("item").map(str::to_string);
    let answer = async {
        let kind = document_kind(call, &home)?;
        // Memory notes are Claude Code's to keep.
        if kind == AgentDocumentKind::Memory {
            return Err(refused(
                StatusCode::BAD_REQUEST,
                "cannot_delete",
                "Memory notes can't be deleted here",
            ));
        }
        let item = item
            .filter(|item| SetupPaths::document(item, kind, &home))
            .ok_or_else(not_a_document)?;
        io(move || host.files(|files| Ok(files.delete(&item)?))).await
    }
    .await;
    handled(call, answer.map(|()| ok()))
}

/// One of the agent's text files, read whole: its instructions,
/// settings.json, config.toml.
pub async fn file(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let answer = match allowed_path(call.query.get("path"), &home) {
        Err(error) => Err(error),
        Ok(path) => {
            io(move || {
                host.files(|files| {
                    // The time first: a change between the two then shows as
                    // one at Save.
                    let at = files.modified_at(&path)?;
                    let data = files.read(&path)?;
                    Ok(obj! {
                        "text" => data.as_deref().map(text).unwrap_or_default(),
                        "readAt" => if data.is_none() { None } else { at },
                        "host" => &host.config.name,
                        "shown" => SetupViews::shown(&path, &home),
                    })
                })
            })
            .await
        }
    };
    handled(
        call,
        answer.map(|answer| Reply::json(StatusCode::OK, &answer)),
    )
}

/// Written whole, unless the host changed the file since the page read it,
/// as when the CLI saved a setting meanwhile.
pub async fn save_file(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let body = body(&mut call).await;
    let answer = async {
        let path = allowed_path(text_field(body.as_ref(), "path").as_deref(), &home)?;
        let text = text_field(body.as_ref(), "text")
            .ok_or_else(|| refused(StatusCode::BAD_REQUEST, "no_text", "Nothing to save"))?;
        let read_at = body
            .as_ref()
            .and_then(|body| body.get("readAt"))
            .and_then(JsonVal::as_num)
            .map(|at| at as i64);
        io(move || {
            host.files(|files| {
                if files.modified_at(&path)? != read_at {
                    return Err(refused(
                        StatusCode::CONFLICT,
                        "file_changed",
                        "The file changed on the host",
                    ));
                }
                Ok(files.write(&path, text.as_bytes())?)
            })
        })
        .await
    }
    .await;
    handled(&call, answer.map(|()| ok()))
}

/// A setting the Setup pages apply when a row is tapped, read again and
/// written back.
pub async fn save_setting(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let body = body(&mut call).await;
    let value = text_field(body.as_ref(), "value")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let enabled = body
        .as_ref()
        .and_then(|body| body.get("enabled"))
        .and_then(JsonVal::as_bool);
    let setting = call.param("setting");
    let answer = io(move || {
        let kind = home.kind;
        if kind == AgentKind::Claude && setting == "model" {
            host.edit_settings(&home, |it| {
                AgentClaudeSettings::applying(value.as_deref(), it)
            })
        } else if kind == AgentKind::Claude && setting == "plugin" {
            let key = value
                .clone()
                .ok_or_else(|| refused(StatusCode::BAD_REQUEST, "no_plugin", "Which plugin?"))?;
            let on = enabled
                .ok_or_else(|| refused(StatusCode::BAD_REQUEST, "no_switch", "On or off?"))?;
            host.edit_settings(&home, |it| {
                AgentClaudeSettings::applying_plugin(&key, on, it)
            })
        } else if kind == AgentKind::Codex && setting == "model" {
            host.edit_config(&home, |it| {
                CodexConfigToml::setting(CodexConfigToml::MODEL, value.as_deref(), it)
            })
        } else if kind == AgentKind::Codex
            && (setting == CodexConfigToml::APPROVAL_POLICY
                || setting == CodexConfigToml::SANDBOX_MODE)
        {
            let known = if setting == CodexConfigToml::APPROVAL_POLICY {
                CodexConfigToml::APPROVAL_POLICIES
            } else {
                CodexConfigToml::SANDBOX_MODES
            };
            if let Some(value) = &value
                && !known.contains(&value.as_str())
            {
                return Err(refused(
                    StatusCode::BAD_REQUEST,
                    "unknown_value",
                    "Codex has no such setting",
                ));
            }
            host.edit_config(&home, |it| {
                CodexConfigToml::setting(&setting, value.as_deref(), it)
            })
        } else {
            Err(no_such_setting(&home))
        }
    })
    .await;
    handled(&call, answer.map(|()| ok()))
}

/// Claude Code's permissions as a form: the default mode and the allow and
/// deny rules.
pub async fn permissions(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let answer = async {
        if home.kind != AgentKind::Claude {
            return Err(no_such_setting(&home));
        }
        let path = AgentPath::appending(&home.path, "settings.json");
        io(move || {
            let data = host
                .files(|files| Ok(files.read(&path)?))?
                .unwrap_or_default();
            Ok(match AgentPermissions::from_settings(&data) {
                Ok(it) => obj! {
                    "mode" => it.mode.as_deref(),
                    "modes" => optional_texts(it.offered_modes()),
                    "allow" => it.allow.clone(),
                    "deny" => it.deny.clone(),
                    "path" => &path,
                    "host" => &host.config.name,
                },
                // A file Claude Code can't read either: the page offers the
                // file itself.
                Err(error) => obj! {
                    "unreadable" => error.message(),
                    "path" => &path,
                    "host" => &host.config.name,
                },
            })
        })
        .await
    }
    .await;
    handled(
        call,
        answer.map(|answer| Reply::json(StatusCode::OK, &answer)),
    )
}

pub async fn save_permissions(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let body = body(&mut call).await;
    let answer = async {
        if home.kind != AgentKind::Claude {
            return Err(no_such_setting(&home));
        }
        let rules = |key: &str| -> Vec<String> {
            let mut seen = IndexSet::new();
            for item in body
                .as_ref()
                .and_then(|body| body.get(key))
                .and_then(JsonVal::as_arr)
                .into_iter()
                .flatten()
            {
                if let Some(rule) = item.as_str().map(str::trim).filter(|it| !it.is_empty()) {
                    seen.insert(rule.to_string());
                }
            }
            seen.into_iter().collect()
        };
        let form = AgentPermissions {
            mode: text_field(body.as_ref(), "mode").filter(|it| !it.is_empty()),
            allow: rules("allow"),
            deny: rules("deny"),
        };
        // Read again: only the fields of the form are replaced.
        io(move || host.edit_settings(&home, |it| form.applying(it))).await
    }
    .await;
    handled(&call, answer.map(|()| ok()))
}
