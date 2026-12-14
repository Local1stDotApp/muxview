//! Muxview's agent core for the Android and iOS apps, through UniFFI.
//!
//! The apps reach the core only through what this crate exports, and the
//! core knows nothing of UniFFI. Nothing exported may panic: Swift calls a
//! function that throws nothing with `try!`, so a panic would end the app.

use muxview_core::agent_kind::AgentKind;

pub mod completion;
pub mod conversation;
pub mod error;
pub mod log_reader;
pub mod remote;
pub mod screens;
pub mod settings;
pub mod transcript;

uniffi::setup_scaffolding!("muxview");

/// One of the agents, as the functions that differ by agent take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiAgentKind {
    Claude,
    Codex,
    Grok,
    Agy,
}

impl From<FfiAgentKind> for AgentKind {
    fn from(kind: FfiAgentKind) -> Self {
        match kind {
            FfiAgentKind::Claude => AgentKind::Claude,
            FfiAgentKind::Codex => AgentKind::Codex,
            FfiAgentKind::Grok => AgentKind::Grok,
            FfiAgentKind::Agy => AgentKind::Agy,
        }
    }
}

impl From<AgentKind> for FfiAgentKind {
    fn from(kind: AgentKind) -> Self {
        match kind {
            AgentKind::Claude => FfiAgentKind::Claude,
            AgentKind::Codex => FfiAgentKind::Codex,
            AgentKind::Grok => FfiAgentKind::Grok,
            AgentKind::Agy => FfiAgentKind::Agy,
        }
    }
}

/// What the apps need to know about one agent, read once when they start.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentKindInfo {
    /// `claude`, `codex`, `grok` or `agy`: the name the apps save.
    pub raw_value: String,
    /// The agent's own folder, relative to the login's home directory.
    pub folder_name: String,
    /// Product name; not translated.
    pub display_name: String,
    /// Who speaks in a conversation; not translated.
    pub speaker_name: String,
    /// `herdr agent start --kind`, and the label Herdr reports for a pane.
    pub herdr_kind: String,
    /// The source the agent's Herdr integration hook reports a session under.
    pub herdr_source: String,
    /// The command that starts the agent.
    pub binary_name: String,
    /// Folders that hold session logs, as a glob under the home folder.
    pub session_dir_glob: String,
    /// The log file in each of those folders, as a glob.
    pub session_file_glob: String,
    /// The agent's own instructions file.
    pub instructions_file_name: String,
    /// The agent's settings file in its folder.
    pub settings_file_name: String,
    /// Whether a new session takes its id from the app at start.
    pub takes_session_id: bool,
}

impl From<AgentKind> for AgentKindInfo {
    fn from(kind: AgentKind) -> Self {
        AgentKindInfo {
            raw_value: kind.raw_value().to_string(),
            folder_name: kind.folder_name().to_string(),
            display_name: kind.display_name().to_string(),
            speaker_name: kind.speaker_name().to_string(),
            herdr_kind: kind.herdr_kind().to_string(),
            herdr_source: kind.herdr_source().to_string(),
            binary_name: kind.binary_name().to_string(),
            session_dir_glob: kind.session_dir_glob().to_string(),
            session_file_glob: kind.session_file_glob().to_string(),
            instructions_file_name: kind.instructions_file_name().to_string(),
            settings_file_name: kind.settings_file_name().to_string(),
            takes_session_id: kind.takes_session_id(),
        }
    }
}

/// Every agent the apps know, in the order they list them.
#[uniffi::export]
pub fn agent_kinds() -> Vec<AgentKindInfo> {
    AgentKind::ALL
        .into_iter()
        .map(AgentKindInfo::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_kind_in_order() {
        let raw: Vec<String> = agent_kinds()
            .into_iter()
            .map(|info| info.raw_value)
            .collect();
        assert_eq!(raw, ["claude", "codex", "grok", "agy"]);
    }

    #[test]
    fn carries_each_kinds_folder_and_names() {
        let agy = agent_kinds().pop().unwrap();
        assert_eq!(agy.folder_name, ".gemini/antigravity-cli");
        assert_eq!(agy.display_name, "Antigravity CLI");
        assert_eq!(agy.herdr_source, "herdr:antigravity_cli");
        assert!(!agy.takes_session_id);
    }
}
