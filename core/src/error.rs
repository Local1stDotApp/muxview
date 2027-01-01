use std::fmt;

/// What a function of the core can fail with, as one error type. Any `Err`
/// is an error to handle, whatever its kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentError {
    /// Herdr answered with an error, or the core answers in its place.
    Herdr(HerdrError),
    /// A transport that failed, a timeout, a file that could not be read or
    /// written.
    Io(String),
    /// An answer that could not be read ([`Self::BAD_REPLY_MESSAGE`]).
    BadReply,
    /// Anything else: text that does not parse, a state that cannot be.
    Other(String),
}

/// `Result` with the core's error by default.
pub type Result<T, E = AgentError> = std::result::Result<T, E>;

impl AgentError {
    /// What [`AgentError::BadReply`] says.
    pub const BAD_REPLY_MESSAGE: &str = "The server's reply could not be read";

    pub fn io(message: impl Into<String>) -> Self {
        AgentError::Io(message.into())
    }

    pub fn other(message: impl Into<String>) -> Self {
        AgentError::Other(message.into())
    }

    pub fn herdr(code: impl Into<String>, message: impl Into<String>) -> Self {
        AgentError::Herdr(HerdrError::new(code, message))
    }

    /// The error's message.
    pub fn message(&self) -> &str {
        match self {
            AgentError::Herdr(error) => &error.message,
            AgentError::Io(message) | AgentError::Other(message) => message,
            AgentError::BadReply => Self::BAD_REPLY_MESSAGE,
        }
    }

    /// Whether it is an I/O failure: `BadReply` is one too, a `HerdrError`
    /// is not.
    pub fn is_io(&self) -> bool {
        matches!(self, AgentError::Io(_) | AgentError::BadReply)
    }

    /// The `HerdrError`, if that is what failed.
    pub fn as_herdr(&self) -> Option<&HerdrError> {
        match self {
            AgentError::Herdr(error) => Some(error),
            _ => None,
        }
    }

    /// The Herdr error code, for a `HerdrError`.
    pub fn herdr_code(&self) -> Option<&str> {
        self.as_herdr().map(|error| error.code.as_str())
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for AgentError {}

impl From<HerdrError> for AgentError {
    fn from(error: HerdrError) -> Self {
        AgentError::Herdr(error)
    }
}

impl From<std::io::Error> for AgentError {
    fn from(error: std::io::Error) -> Self {
        AgentError::Io(error.to_string())
    }
}

/// An error Herdr answered with, e.g. `server_not_running`, `agent_blocked`.
/// Equal when code and message are; it prints its message.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct HerdrError {
    pub code: String,
    pub message: String,
}

impl HerdrError {
    pub const SERVER_NOT_RUNNING: &str = "server_not_running";
    pub const AGENT_BLOCKED: &str = "agent_blocked";
    pub const AGENT_NOT_READY: &str = "agent_not_ready";

    /// Claude Code's input box kept text XFiles could not clear, so the
    /// message was not typed after it.
    pub const INPUT_NOT_EMPTY: &str = "input_not_empty";

    /// Herdr is missing, or it printed nothing this client understands.
    pub const NO_REPLY: &str = "no_reply";

    /// Herdr handed back an agent that runs another session than the one
    /// asked for.
    pub const OTHER_SESSION: &str = "other_session";

    /// The agent's terminal ended, or runs no agent now.
    pub const AGENT_GONE: &str = "agent_not_found";

    /// The agent did not go back to the session it was sent to with its own
    /// `/resume`.
    pub const NOT_RESUMED: &str = "not_resumed";

    /// No session on the server has the id asked for.
    pub const NO_SESSION: &str = "no_session";

    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        HerdrError {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Printed as `HerdrError(code=…, message=…)`.
impl fmt::Debug for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HerdrError(code={}, message={})",
            self.code, self.message
        )
    }
}

impl fmt::Display for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HerdrError {}
