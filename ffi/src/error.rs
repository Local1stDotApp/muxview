//! The one error the apps see from the core, and back: what a host the apps
//! implement (a log runner, later the server) throws reaches the core as one
//! of these, and the core's errors reach the apps the same way.

use std::fmt;

use muxview_core::{AgentError, HerdrError};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum FfiError {
    /// Herdr answered with an error, or the core answers in its place.
    Herdr { code: String, reason: String },
    /// A transport that failed, a timeout, a file that could not be read or
    /// written (Kotlin's `IOException`).
    Io { reason: String },
    /// The server's reply could not be read (`AgentLogReader.BadReply`).
    BadReply,
    /// Any other failure.
    Other { reason: String },
}

impl fmt::Display for FfiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FfiError::Herdr { reason, .. }
            | FfiError::Io { reason }
            | FfiError::Other { reason } => f.write_str(reason),
            FfiError::BadReply => f.write_str(AgentError::BAD_REPLY_MESSAGE),
        }
    }
}

impl std::error::Error for FfiError {}

impl From<AgentError> for FfiError {
    fn from(error: AgentError) -> Self {
        match error {
            AgentError::Herdr(HerdrError { code, message }) => FfiError::Herdr {
                code,
                reason: message,
            },
            AgentError::Io(message) => FfiError::Io { reason: message },
            AgentError::BadReply => FfiError::BadReply,
            AgentError::Other(message) => FfiError::Other { reason: message },
        }
    }
}

impl From<FfiError> for AgentError {
    fn from(error: FfiError) -> Self {
        match error {
            FfiError::Herdr { code, reason } => AgentError::herdr(code, reason),
            FfiError::Io { reason } => AgentError::Io(reason),
            FfiError::BadReply => AgentError::BadReply,
            FfiError::Other { reason } => AgentError::Other(reason),
        }
    }
}

/// A host that broke its own contract (a callback that panicked or returned
/// something UniFFI could not read) counts as any other failure.
impl From<uniffi::UnexpectedUniFFICallbackError> for FfiError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        FfiError::Other {
            reason: error.reason,
        }
    }
}
