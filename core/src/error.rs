// Port of HerdrError (agent/HerdrCLI.kt) and of the exceptions the Kotlin code
// throws, in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: F

use std::fmt;

/// What a Kotlin function of the core throws, as one error type. A Kotlin
/// `throw` becomes `return Err(…)`, and `catch (_: Exception)` matches any
/// `Err`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentError {
    /// Kotlin's `HerdrError`: Herdr answered with an error, or the core
    /// answers in its place.
    Herdr(HerdrError),
    /// `IOException` and its subclasses: a transport that failed, a timeout,
    /// a file that could not be read or written.
    Io(String),
    /// `AgentLogReader.BadReply`, an `IOException` with a fixed message.
    BadReply,
    /// Any other exception: `error(…)`'s `IllegalStateException`,
    /// `require`'s `IllegalArgumentException`, a parse that failed.
    Other(String),
}

/// `Result` with the core's error by default.
pub type Result<T, E = AgentError> = std::result::Result<T, E>;

impl AgentError {
    /// The message of `AgentLogReader.BadReply`.
    pub const BAD_REPLY_MESSAGE: &str = "The server's reply could not be read";

    /// An `IOException(message)`.
    pub fn io(message: impl Into<String>) -> Self {
        AgentError::Io(message.into())
    }

    /// Any other exception with this message.
    pub fn other(message: impl Into<String>) -> Self {
        AgentError::Other(message.into())
    }

    /// A `HerdrError(code, message)`.
    pub fn herdr(code: impl Into<String>, message: impl Into<String>) -> Self {
        AgentError::Herdr(HerdrError::new(code, message))
    }

    /// The exception's `message`, as Kotlin has it.
    pub fn message(&self) -> &str {
        match self {
            AgentError::Herdr(error) => &error.message,
            AgentError::Io(message) | AgentError::Other(message) => message,
            AgentError::BadReply => Self::BAD_REPLY_MESSAGE,
        }
    }

    /// Kotlin's `catch (e: IOException)`: `BadReply` is an `IOException`
    /// too, a `HerdrError` is not.
    pub fn is_io(&self) -> bool {
        matches!(self, AgentError::Io(_) | AgentError::BadReply)
    }

    /// Kotlin's `catch (e: HerdrError)`.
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

    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        HerdrError {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Kotlin's `toString()`: `HerdrError(code=…, message=…)`.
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
