use crate::prelude::*;

/// `/resume`: every CLI's own way to go back to an earlier session, in the
/// same process and the same tab.
///
/// On its own it opens the CLI's picker, a list drawn over its box that a
/// client has no use for: the log never holds it, and Herdr calls the agent
/// idle while it is up. So a client shows the folder's sessions itself
/// (`AgentConversation::resumable`) and sends the one picked by its id,
/// which all four take (`AgentConversation::resume`): Claude Code 2.1.358,
/// Codex 0.179.0, Grok Build 2.0.25 and the Antigravity CLI 1.6.7.
pub struct AgentResume;

/// What a message that goes back to a session asks for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentResumeAsked {
    /// The session it names by its whole id, in lowercase.
    pub session: Option<String>,
    /// Else the words after the command, to look for among the sessions.
    pub words: String,
}

impl AgentResume {
    /// The command and its aliases, the command first.
    pub fn commands(kind: AgentKind) -> &'static [&'static str] {
        match kind {
            AgentKind::Claude => &["/resume", "/continue"],
            AgentKind::Codex | AgentKind::Grok | AgentKind::Agy => &["/resume"],
        }
    }

    /// What `text` asks for, where it is `kind`'s command: its first word, on
    /// a message of one line. None for any other message.
    pub fn asked(text: &str, kind: AgentKind) -> Option<AgentResumeAsked> {
        let text = text.trim();
        if text.contains(['\n', '\r']) {
            return None;
        }
        let (command, rest) = text.split_once([' ', '\t']).unwrap_or((text, ""));
        if !Self::commands(kind).contains(&command) {
            return None;
        }
        let words = rest.trim();
        let id = words.to_lowercase();
        Some(if is_session_id(&id) {
            AgentResumeAsked {
                session: Some(id),
                words: String::new(),
            }
        } else {
            AgentResumeAsked {
                session: None,
                words: words.to_string(),
            }
        })
    }

    /// The message that takes session `id` up.
    pub fn message(kind: AgentKind, id: &str) -> String {
        format!("{} {id}", Self::commands(kind)[0])
    }

    /// The sessions of `listed` in the folder a conversation runs in: the
    /// folder of `current`, its own session, or where that has no log yet,
    /// `cwd`. None for one whose folder takes reading its log first.
    pub fn in_folder(
        session: &AgentSession,
        current: Option<&AgentSession>,
        cwd: Option<&str>,
    ) -> Option<bool> {
        if let Some(current) = current
            && current.has_project()
            && session.has_project()
        {
            return Some(session.project_key() == current.project_key());
        }
        let cwd = cwd.or(current.and_then(|current| current.cwd.as_deref()))?;
        if let Some(own) = &session.cwd {
            return Some(own == cwd);
        }
        if session.agent == AgentKind::Claude {
            return Some(AgentPath::last_component(&session.folder()) == Self::claude_folder(cwd));
        }
        if session.details_loaded {
            return Some(false);
        }
        None
    }

    /// The name of the folder Claude Code keeps `cwd`'s logs in.
    fn claude_folder(cwd: &str) -> String {
        cwd.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect()
    }
}
