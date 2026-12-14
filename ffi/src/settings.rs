//! What Setup and New Session read and write: Claude Code's settings and
//! permissions, the folder's summary, Codex's config and models, the
//! options a session starts with, and the documents (skills, subagents,
//! commands, memories, rules). Every function takes and gives text or
//! bytes; the apps read and write the files.

use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::IndexMap;
use muxview_core::{
    AgentClaudeSettings, AgentDocumentKind, AgentDocumentSummary, AgentDocuments,
    AgentDocumentsLocation, AgentFrontmatterDocument, AgentHome, AgentModelName, AgentPermissions,
    AgentPlugins, AgentSetupSummary, AgentStartOptions, CodexConfigToml, CodexModel,
    CodexModelCatalog, CodexPlugin, Json,
};

use crate::FfiAgentKind;
use crate::error::FfiError;

// region Shared

/// Where an agent lives on one server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAgentHome {
    pub kind: FfiAgentKind,
    pub path: String,
    pub binary_installed: bool,
}

impl From<FfiAgentHome> for AgentHome {
    fn from(home: FfiAgentHome) -> Self {
        AgentHome {
            kind: home.kind.into(),
            path: home.path,
            binary_installed: home.binary_installed,
        }
    }
}

impl From<&AgentHome> for FfiAgentHome {
    fn from(home: &AgentHome) -> Self {
        FfiAgentHome {
            kind: home.kind.into(),
            path: home.path.clone(),
            binary_installed: home.binary_installed,
        }
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| text.to_string()).collect()
}

// endregion

// region Claude Code's settings and plugins

/// One `enabledPlugins` entry: `"name@marketplace": true | false`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPluginFlag {
    pub key: String,
    pub enabled: bool,
}

/// The fields of Claude Code's `settings.json` the apps show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiClaudeSettings {
    pub model: Option<String>,
    pub permission_mode: Option<String>,
    pub enabled_plugins: Vec<FfiPluginFlag>,
}

impl From<AgentClaudeSettings> for FfiClaudeSettings {
    fn from(settings: AgentClaudeSettings) -> Self {
        FfiClaudeSettings {
            model: settings.model,
            permission_mode: settings.permission_mode,
            enabled_plugins: settings
                .enabled_plugins
                .into_iter()
                .map(|(key, enabled)| FfiPluginFlag { key, enabled })
                .collect(),
        }
    }
}

/// Reads the fields; an empty file is an empty settings object.
#[uniffi::export]
pub fn claude_settings_read(settings: Vec<u8>) -> Result<FfiClaudeSettings, FfiError> {
    Ok(AgentClaudeSettings::from_settings(&settings)?.into())
}

/// The models the picker offers, as Claude Code's aliases.
#[uniffi::export]
pub fn claude_settings_known_models() -> Vec<String> {
    strings(AgentClaudeSettings::KNOWN_MODELS)
}

/// The rows to offer for a file whose `model` is `model`: not set, the
/// known aliases, and the file's own value when it is another.
#[uniffi::export]
pub fn claude_settings_offered_models(model: Option<String>) -> Vec<Option<String>> {
    AgentClaudeSettings {
        model,
        permission_mode: None,
        enabled_plugins: IndexMap::new(),
    }
    .offered_models()
}

/// Sets or clears `model`, keeping the rest of the file.
#[uniffi::export]
pub fn claude_settings_applying(
    model: Option<String>,
    settings: Vec<u8>,
) -> Result<Vec<u8>, FfiError> {
    Ok(AgentClaudeSettings::applying(model.as_deref(), &settings)?)
}

/// Turns one plugin on or off, keeping the rest of the file.
#[uniffi::export]
pub fn claude_settings_applying_plugin(
    key: String,
    enabled: bool,
    settings: Vec<u8>,
) -> Result<Vec<u8>, FfiError> {
    Ok(AgentClaudeSettings::applying_plugin(
        &key, enabled, &settings,
    )?)
}

/// The plugins `installed_plugins.json` lists.
#[uniffi::export]
pub fn plugins_installed(data: Vec<u8>) -> Vec<String> {
    AgentPlugins::installed(&data)
}

/// A plugin's key as its name and marketplace.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPluginKey {
    pub name: String,
    pub marketplace: Option<String>,
}

#[uniffi::export]
pub fn plugins_split(key: String) -> FfiPluginKey {
    let (name, marketplace) = AgentPlugins::split(&key);
    FfiPluginKey { name, marketplace }
}

// endregion

// region Permissions

#[uniffi::remote(Record)]
pub struct AgentPermissions {
    pub mode: Option<String>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

/// The `permissions` block of Claude Code's settings.
#[uniffi::export]
pub fn permissions_read(settings: Vec<u8>) -> Result<AgentPermissions, FfiError> {
    Ok(AgentPermissions::from_settings(&settings)?)
}

#[uniffi::export]
pub fn permissions_known_modes() -> Vec<String> {
    strings(AgentPermissions::KNOWN_MODES)
}

#[uniffi::export]
pub fn permissions_offered_modes(permissions: AgentPermissions) -> Vec<Option<String>> {
    permissions.offered_modes()
}

#[uniffi::export]
pub fn permissions_selected_mode(permissions: AgentPermissions) -> Option<String> {
    permissions.selected_mode().map(str::to_string)
}

/// `to` with this block in place of its own, the rest of the file kept.
#[uniffi::export]
pub fn permissions_applying(
    permissions: AgentPermissions,
    to: Vec<u8>,
) -> Result<Vec<u8>, FfiError> {
    Ok(permissions.applying(&to)?)
}

/// A rule as typed, cleaned; null when it says nothing new.
#[uniffi::export]
pub fn permissions_cleaned(rule: String, existing: Vec<String>) -> Option<String> {
    AgentPermissions::cleaned(&rule, &existing)
}

// endregion

// region The folder's summary

#[uniffi::remote(Enum)]
pub enum AgentDocumentKind {
    Skill,
    Subagent,
    Command,
    Memory,
    Rule,
}

#[uniffi::remote(Record)]
pub struct CodexPlugin {
    pub name: String,
    pub display_name: String,
    pub summary: Option<String>,
    pub version: Option<String>,
    pub marketplace: String,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDocumentCount {
    pub kind: AgentDocumentKind,
    pub count: i32,
}

/// What Setup shows about a home: how many documents of each kind, the
/// settings files, Codex's plugins.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSetupSummary {
    pub counts: Vec<FfiDocumentCount>,
    pub synced_skills: i32,
    pub settings: Option<Vec<u8>>,
    pub installed_plugins: Option<Vec<u8>>,
    pub codex_override: bool,
    pub codex_plugins: Vec<CodexPlugin>,
}

/// The one command that reads a home's summary.
#[uniffi::export]
pub fn setup_command(home: FfiAgentHome) -> String {
    AgentSetupSummary::command(&home.into())
}

/// The summary in what that command printed; null when it was cut short.
#[uniffi::export]
pub fn setup_parse(output: String) -> Option<FfiSetupSummary> {
    AgentSetupSummary::parse(&output).map(|summary| FfiSetupSummary {
        counts: summary
            .counts
            .iter()
            .map(|(kind, count)| FfiDocumentCount {
                kind: *kind,
                count: *count,
            })
            .collect(),
        synced_skills: summary.synced_skills,
        settings: summary.settings,
        installed_plugins: summary.installed_plugins,
        codex_override: summary.codex_override,
        codex_plugins: summary.codex_plugins,
    })
}

// endregion

// region Codex's config.toml

/// The keys Setup edits, and the values it offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCodexConfigKeys {
    pub model: String,
    pub approval_policy: String,
    pub sandbox_mode: String,
    pub approval_policies: Vec<String>,
    pub sandbox_modes: Vec<String>,
}

#[uniffi::export]
pub fn codex_config_keys() -> FfiCodexConfigKeys {
    FfiCodexConfigKeys {
        model: CodexConfigToml::MODEL.to_string(),
        approval_policy: CodexConfigToml::APPROVAL_POLICY.to_string(),
        sandbox_mode: CodexConfigToml::SANDBOX_MODE.to_string(),
        approval_policies: strings(CodexConfigToml::APPROVAL_POLICIES),
        sandbox_modes: strings(CodexConfigToml::SANDBOX_MODES),
    }
}

/// Whether `key` can be set in `text` without losing anything.
#[uniffi::export]
pub fn codex_config_editable(key: String, text: String) -> bool {
    CodexConfigToml::editable(&key, &text)
}

#[uniffi::export]
pub fn codex_config_value(key: String, text: String) -> Option<String> {
    CodexConfigToml::value(&key, &text)
}

/// `text` with `key` set to `value`, or taken out when null.
#[uniffi::export]
pub fn codex_config_setting(key: String, value: Option<String>, text: String) -> String {
    CodexConfigToml::setting(&key, value.as_deref(), &text)
}

// endregion

// region Starting a session

#[uniffi::remote(Record)]
pub struct AgentStartOptions {
    pub mode: Option<String>,
    pub effort: Option<String>,
    pub model: Option<String>,
}

#[uniffi::remote(Record)]
pub struct CodexModel {
    pub slug: String,
    pub display_name: String,
    pub summary: Option<String>,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub listed: bool,
}

#[uniffi::remote(Record)]
pub struct CodexModelCatalog {
    pub models: Vec<CodexModel>,
}

/// The choices each agent offers when a session starts.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiStartConstants {
    pub bypass_mode: String,
    pub modes: Vec<String>,
    pub efforts: Vec<String>,
    pub models: Vec<String>,
    pub codex_ask: String,
    pub codex_approve_for_me: String,
    pub codex_full_access: String,
    pub codex_read_only: String,
    pub codex_modes: Vec<String>,
    pub codex_efforts: Vec<String>,
    pub grok_modes: Vec<String>,
    pub grok_efforts: Vec<String>,
    pub agy_modes: Vec<String>,
    pub agy_efforts: Vec<String>,
}

#[uniffi::export]
pub fn start_constants() -> FfiStartConstants {
    FfiStartConstants {
        bypass_mode: AgentStartOptions::BYPASS_MODE.to_string(),
        modes: strings(AgentStartOptions::MODES),
        efforts: strings(AgentStartOptions::EFFORTS),
        models: strings(AgentStartOptions::MODELS),
        codex_ask: AgentStartOptions::CODEX_ASK.to_string(),
        codex_approve_for_me: AgentStartOptions::CODEX_APPROVE_FOR_ME.to_string(),
        codex_full_access: AgentStartOptions::CODEX_FULL_ACCESS.to_string(),
        codex_read_only: AgentStartOptions::CODEX_READ_ONLY.to_string(),
        codex_modes: strings(AgentStartOptions::CODEX_MODES),
        codex_efforts: strings(AgentStartOptions::CODEX_EFFORTS),
        grok_modes: strings(AgentStartOptions::GROK_MODES),
        grok_efforts: strings(AgentStartOptions::GROK_EFFORTS),
        agy_modes: strings(AgentStartOptions::AGY_MODES),
        agy_efforts: strings(AgentStartOptions::AGY_EFFORTS),
    }
}

/// The options with only what `kind` knows kept.
#[uniffi::export]
pub fn start_options_known(
    options: AgentStartOptions,
    kind: FfiAgentKind,
    codex: Option<CodexModelCatalog>,
) -> AgentStartOptions {
    options.known(kind.into(), codex.as_ref())
}

#[uniffi::export]
pub fn start_options_is_empty(options: AgentStartOptions, kind: FfiAgentKind) -> bool {
    options.is_empty(kind.into())
}

/// The CLI's flags for the options.
#[uniffi::export]
pub fn start_options_arguments(
    options: AgentStartOptions,
    kind: FfiAgentKind,
    codex: Option<CodexModelCatalog>,
) -> Vec<String> {
    options.arguments(kind.into(), codex.as_ref())
}

#[uniffi::export]
pub fn start_options_codex_preset_label(preset: String) -> Option<String> {
    AgentStartOptions::codex_preset_label(&preset)
}

#[uniffi::export]
pub fn start_options_modes(kind: FfiAgentKind) -> Vec<String> {
    strings(AgentStartOptions::modes(kind.into()))
}

#[uniffi::export]
pub fn start_options_efforts(kind: FfiAgentKind) -> Vec<String> {
    strings(AgentStartOptions::efforts(kind.into()))
}

#[uniffi::export]
pub fn start_options_models(kind: FfiAgentKind, codex: Option<CodexModelCatalog>) -> Vec<String> {
    AgentStartOptions::models(kind.into(), codex.as_ref())
}

/// The efforts `model` takes, for `kind`.
#[uniffi::export]
pub fn start_options_efforts_for(
    kind: FfiAgentKind,
    model: Option<String>,
    codex: Option<CodexModelCatalog>,
) -> Vec<String> {
    AgentStartOptions::efforts_for(kind.into(), model.as_deref(), codex.as_ref())
}

/// The preset a Codex config's approval policy, reviewer and sandbox make.
#[uniffi::export]
pub fn start_options_codex_preset(
    approval: Option<String>,
    reviewer: Option<String>,
    sandbox: Option<String>,
) -> Option<String> {
    AgentStartOptions::codex_preset(approval.as_deref(), reviewer.as_deref(), sandbox.as_deref())
}

/// A model id as people read it ("claude-opus-5-5" as "Opus 5.5").
#[uniffi::export]
pub fn agent_model_display(id: String) -> String {
    AgentModelName::display(&id)
}

// endregion

// region Codex's models

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCodexModelConstants {
    pub file_name: String,
    pub effort_order: Vec<String>,
}

#[uniffi::export]
pub fn codex_model_constants() -> FfiCodexModelConstants {
    FfiCodexModelConstants {
        file_name: CodexModelCatalog::FILE_NAME.to_string(),
        effort_order: strings(CodexModelCatalog::EFFORT_ORDER),
    }
}

/// The models Codex's picker lists.
#[uniffi::export]
pub fn codex_catalog_listed(catalog: CodexModelCatalog) -> Vec<CodexModel> {
    catalog.listed()
}

#[uniffi::export]
pub fn codex_catalog_model(catalog: CodexModelCatalog, slug: String) -> Option<CodexModel> {
    catalog.model(&slug).cloned()
}

#[uniffi::export]
pub fn codex_catalog_efforts(catalog: CodexModelCatalog, slug: Option<String>) -> Vec<String> {
    catalog.efforts(slug.as_deref())
}

#[uniffi::export]
pub fn codex_catalog_display_name(slug: String, catalog: Option<CodexModelCatalog>) -> String {
    CodexModelCatalog::display_name(&slug, catalog.as_ref())
}

/// The command that reads a home's models cache.
#[uniffi::export]
pub fn codex_catalog_command_lines(home: FfiAgentHome) -> Vec<String> {
    CodexModelCatalog::command_lines(&home.into())
}

/// The catalog in the models cache's text.
#[uniffi::export]
pub fn codex_catalog_parse(text: String) -> Option<CodexModelCatalog> {
    CodexModelCatalog::parse(&text)
}

/// The catalog the apps saved as JSON (`codex_catalog_to_json`).
#[uniffi::export]
pub fn codex_catalog_from_json(json: Option<String>) -> Option<CodexModelCatalog> {
    let value = json.and_then(|json| Json::parse(&json).ok());
    CodexModelCatalog::from_json(value.as_ref())
}

/// The catalog as JSON text, for the apps to save.
#[uniffi::export]
pub fn codex_catalog_to_json(catalog: CodexModelCatalog) -> String {
    Json::stringify(&catalog.to_json())
}

// endregion

// region Documents

#[uniffi::remote(Record)]
pub struct AgentDocumentSummary {
    pub kind: AgentDocumentKind,
    pub path: String,
    pub name: String,
    pub description: Option<String>,
    pub excerpt: Option<String>,
    pub read_only: bool,
    pub group: Option<String>,
}

#[uniffi::remote(Record)]
pub struct AgentDocumentsLocation {
    pub folder: String,
    pub file: String,
}

/// A Markdown file with a YAML header (`---` … `---`) of simple `key: value`
/// lines, edited in place: every line the app does not change stays as it
/// was. Calls take turns.
#[derive(uniffi::Object)]
#[uniffi::export(Debug, Eq, Hash)]
pub struct FfiFrontmatterDocument {
    document: Mutex<AgentFrontmatterDocument>,
}

impl FfiFrontmatterDocument {
    fn document(&self) -> MutexGuard<'_, AgentFrontmatterDocument> {
        self.document
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Two documents are equal when they hold the same lines. One lock is let go
/// before the other is taken, so two threads comparing a pair both ways
/// never wait on each other.
impl PartialEq for FfiFrontmatterDocument {
    fn eq(&self, other: &Self) -> bool {
        if std::ptr::eq(self, other) {
            return true;
        }
        let mine = self.document().clone();
        mine == *other.document()
    }
}

impl Eq for FfiFrontmatterDocument {}

impl std::hash::Hash for FfiFrontmatterDocument {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.document().hash(state);
    }
}

impl std::fmt::Debug for FfiFrontmatterDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.document().fmt(f)
    }
}

#[uniffi::export]
impl FfiFrontmatterDocument {
    #[uniffi::constructor]
    pub fn from_text(text: String) -> Arc<Self> {
        Arc::new(FfiFrontmatterDocument {
            document: Mutex::new(AgentFrontmatterDocument::from_text(&text)),
        })
    }

    #[uniffi::constructor]
    pub fn new(header: Option<Vec<String>>, gap: String, body: String) -> Arc<Self> {
        Arc::new(FfiFrontmatterDocument {
            document: Mutex::new(AgentFrontmatterDocument::new(
                header.as_deref(),
                &gap,
                &body,
            )),
        })
    }

    pub fn text(&self) -> String {
        self.document().text()
    }

    pub fn header(&self) -> Option<Vec<String>> {
        self.document().header.clone()
    }

    pub fn gap(&self) -> String {
        self.document().gap.clone()
    }

    pub fn body(&self) -> String {
        self.document().body.clone()
    }

    pub fn set_header(&self, header: Option<Vec<String>>) {
        self.document().header = header;
    }

    pub fn set_gap(&self, gap: String) {
        self.document().gap = gap;
    }

    pub fn set_body(&self, body: String) {
        self.document().body = body;
    }

    pub fn value(&self, key: String) -> Option<String> {
        self.document().value(&key)
    }

    pub fn set(&self, key: String, value: Option<String>) {
        self.document().set(&key, value.as_deref());
    }

    pub fn copy(&self) -> Arc<Self> {
        Arc::new(FfiFrontmatterDocument {
            document: Mutex::new(self.document().clone()),
        })
    }
}

/// `value` as a header line writes it: quoted when YAML would read it as
/// something else.
#[uniffi::export]
pub fn frontmatter_encode(value: String) -> String {
    AgentFrontmatterDocument::encode(&value)
}

/// What the apps need about a kind of document, for `agent`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDocumentKindInfo {
    pub raw_value: String,
    pub folder: String,
    pub can_create: bool,
    pub names_file: bool,
    pub available: bool,
}

#[uniffi::export]
pub fn document_kind_info(kind: AgentDocumentKind, agent: FfiAgentKind) -> FfiDocumentKindInfo {
    let agent = agent.into();
    FfiDocumentKindInfo {
        raw_value: kind.raw_value().to_string(),
        folder: kind.folder(agent).to_string(),
        can_create: kind.can_create(),
        names_file: kind.names_file(),
        available: kind.available(agent),
    }
}

#[uniffi::export]
pub fn document_kind_claude_folder(kind: AgentDocumentKind) -> String {
    kind.claude_folder().to_string()
}

/// Where a document's item is: a skill's folder, any other's file.
#[uniffi::export]
pub fn document_item_path(summary: AgentDocumentSummary) -> String {
    summary.item_path()
}

/// The command that lists a home's documents of `kind`.
#[uniffi::export]
pub fn documents_list_command(kind: AgentDocumentKind, home: FfiAgentHome) -> String {
    AgentDocuments::list_command(kind, &home.into())
}

/// The documents in what that command printed; null when it was cut short.
#[uniffi::export]
pub fn documents_parse_list(
    output: String,
    kind: AgentDocumentKind,
    home: FfiAgentHome,
) -> Option<Vec<AgentDocumentSummary>> {
    AgentDocuments::parse_list(&output, kind, &home.into())
}

/// A document's summary from its front matter and first lines: how a
/// list shows it. `root` is the folder of its kind.
#[uniffi::export]
pub fn documents_summarize(
    kind: AgentDocumentKind,
    agent: FfiAgentKind,
    root: String,
    path: String,
    document: Arc<FfiFrontmatterDocument>,
    excerpt: Vec<String>,
) -> AgentDocumentSummary {
    AgentDocuments::summarize(
        kind,
        agent.into(),
        &root,
        &path,
        &document.document(),
        &excerpt,
    )
}

/// What is wrong with `name` for a new document; null when nothing is.
#[uniffi::export]
pub fn documents_name_problem(name: String, kind: AgentDocumentKind) -> Option<String> {
    AgentDocuments::name_problem(&name, kind)
}

/// Where a new document called `name` goes.
#[uniffi::export]
pub fn documents_new_location(
    kind: AgentDocumentKind,
    home: FfiAgentHome,
    name: String,
) -> AgentDocumentsLocation {
    AgentDocuments::new_location(kind, &home.into(), &name)
}

/// A new document's text.
#[uniffi::export]
pub fn documents_new_text(
    kind: AgentDocumentKind,
    name: String,
    description: String,
    body: String,
) -> String {
    AgentDocuments::new_text(kind, &name, &description, &body)
}

/// The documents in the order the lists show them.
#[uniffi::export]
pub fn documents_sorted(items: Vec<AgentDocumentSummary>) -> Vec<AgentDocumentSummary> {
    AgentDocuments::sorted(&items)
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDocumentsConstants {
    pub done_marker: String,
    pub head_bytes: i32,
}

#[uniffi::export]
pub fn documents_constants() -> FfiDocumentsConstants {
    FfiDocumentsConstants {
        done_marker: AgentDocuments::DONE_MARKER.to_string(),
        head_bytes: AgentDocuments::HEAD_BYTES,
    }
}

// endregion
