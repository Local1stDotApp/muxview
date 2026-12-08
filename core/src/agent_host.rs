// Port of agent/AgentHost.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: F

use crate::prelude::*;

/// One server the agents run on, as a client reaches it. `AgentRemote` runs
/// every command and writes every file through this; how the client gets
/// there (an SSH session, a shell on the same machine) is the client's own.
/// Every call blocks; run it off the main thread.
pub trait AgentHost: Send + Sync {
    /// A stable key for what a client keeps about this server between calls.
    fn id(&self) -> String;

    /// The server's name as the person knows it, for titles.
    fn name(&self) -> String;

    /// Whether Herdr keeps sessions running here; the live side of Herdr's
    /// TUI and herdr-core exists only then.
    fn uses_herdr(&self) -> bool;

    /// Whether the agents in Rex's terminals are reached here, where Rex is
    /// installed. Yes unless a client says otherwise.
    fn uses_rex(&self) -> bool {
        true
    }

    /// Runs one POSIX `sh` command and returns what it printed on stdout.
    /// Blocks. A connection that died while the client was away is replaced
    /// once.
    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>>;

    /// Runs `block` with the server's files. A connection that died while
    /// the client was away is replaced once, and `block` runs again on the
    /// new one. The object-safe form of Kotlin's generic `withFiles`; call
    /// the free function [`with_files`] for a block that returns a value.
    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()>;
}

/// The few file operations an attachment upload needs.
pub trait AgentHostFiles {
    /// Whether anything exists at `path`.
    fn exists(&self, path: &str) -> Result<bool>;

    /// The login's home folder; "/" when it has none.
    fn home_directory(&self) -> Result<String>;

    /// Creates `path` with `mode` permissions and writes `bytes`; fails if it
    /// already exists.
    fn create_new(&self, path: &str, bytes: &[u8], mode: u32) -> Result<()>;

    fn remove(&self, path: &str) -> Result<()>;
}

/// Kotlin's `host.withFiles { files -> … }`: runs `block` with the server's
/// files and returns what it returned. The block may run twice (once more on
/// a new connection); the last run's value is the one returned.
pub fn with_files<T>(
    host: &dyn AgentHost,
    mut block: impl FnMut(&dyn AgentHostFiles) -> Result<T>,
) -> Result<T> {
    let mut value: Option<T> = None;
    host.with_files(&mut |files| {
        value = Some(block(files)?);
        Ok(())
    })?;
    value.ok_or_else(|| AgentError::other("The host ran no file block"))
}
