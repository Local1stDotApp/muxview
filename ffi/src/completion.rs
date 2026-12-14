//! Completion in the message box: `/` commands and `@` files, and the
//! attachments a message refers to. The core's own types cross as they are.

use muxview_core::{
    AgentAttachments, AgentCommand, AgentCommandSource, AgentCompletion, AgentCompletionEdit,
    AgentCompletionItem, AgentCompletionItemKind, AgentCompletionKind, AgentCompletionToken,
};

use crate::FfiAgentKind;

#[uniffi::remote(Enum)]
pub enum AgentCommandSource {
    BuiltIn,
    Project,
    User,
    Plugin,
}

#[uniffi::remote(Record)]
pub struct AgentCommand {
    pub name: String,
    pub description: String,
    pub hint: Option<String>,
    pub aliases: Vec<String>,
    pub source: AgentCommandSource,
    pub plugin: Option<String>,
}

#[uniffi::remote(Enum)]
pub enum AgentCompletionKind {
    Command,
    File,
}

#[uniffi::remote(Record)]
pub struct AgentCompletionToken {
    pub kind: AgentCompletionKind,
    pub start: i32,
    pub end: i32,
    pub query: String,
}

#[uniffi::remote(Enum)]
pub enum AgentCompletionItemKind {
    Command,
    File,
    Folder,
}

#[uniffi::remote(Record)]
pub struct AgentCompletionItem {
    pub label: String,
    pub detail: String,
    pub insert: String,
    pub kind: AgentCompletionItemKind,
    pub tag: Option<String>,
    pub hint: Option<String>,
}

#[uniffi::remote(Record)]
pub struct AgentCompletionEdit {
    pub text: String,
    pub cursor: i32,
}

/// How many items a list offers at most.
#[uniffi::export]
pub fn completion_limit() -> i32 {
    AgentCompletion::LIMIT
}

/// The word being completed at `cursor`: a `/` command at the start, or an
/// `@` file anywhere.
#[uniffi::export]
pub fn completion_token(text: String, cursor: i32) -> Option<AgentCompletionToken> {
    AgentCompletion::token(&text, cursor)
}

/// The agent's own commands.
#[uniffi::export]
pub fn completion_built_in(kind: FfiAgentKind) -> Vec<AgentCommand> {
    AgentCompletion::built_in(kind.into())
}

/// The agent's commands with the server's own (`custom`) among them.
#[uniffi::export]
pub fn completion_merged(kind: FfiAgentKind, custom: Vec<AgentCommand>) -> Vec<AgentCommand> {
    AgentCompletion::merged(kind.into(), &custom)
}

/// The commands that match `query`, best first.
#[uniffi::export]
pub fn completion_command_items(
    commands: Vec<AgentCommand>,
    query: String,
    kind: FfiAgentKind,
    limit: i32,
) -> Vec<AgentCompletionItem> {
    AgentCompletion::command_items(&commands, &query, kind.into(), limit)
}

/// The files and folders that match `query`, best first.
#[uniffi::export]
pub fn completion_file_items(
    paths: Vec<String>,
    query: String,
    kind: FfiAgentKind,
    limit: i32,
) -> Vec<AgentCompletionItem> {
    AgentCompletion::file_items(&paths, &query, kind.into(), limit)
}

/// How near `text` is to `query` when the letters are in order but apart;
/// null when they aren't all there.
#[uniffi::export]
pub fn completion_near_score(query: String, text: String) -> Option<f64> {
    AgentCompletion::near_score(&query, &text)
}

/// The text with `item` in place of `token`, and where the cursor goes.
#[uniffi::export]
pub fn completion_apply(
    text: String,
    token: AgentCompletionToken,
    item: AgentCompletionItem,
) -> AgentCompletionEdit {
    AgentCompletion::apply(&text, &token, &item)
}

/// Where uploaded attachments go, their file mode, and the largest one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAttachmentConstants {
    pub directory: String,
    pub file_mode: u32,
    pub max_bytes: i32,
}

#[uniffi::export]
pub fn attachment_constants() -> FfiAttachmentConstants {
    FfiAttachmentConstants {
        directory: AgentAttachments::DIRECTORY.to_string(),
        file_mode: AgentAttachments::FILE_MODE,
        max_bytes: AgentAttachments::MAX_BYTES,
    }
}

/// A name for a file on the server, from the one the person's file has.
#[uniffi::export]
pub fn attachment_remote_name(preferred: String) -> String {
    AgentAttachments::remote_name(&preferred)
}

/// A random token that keeps one upload's names apart from another's.
#[uniffi::export]
pub fn attachment_token() -> String {
    AgentAttachments::token()
}

/// Where each of `names` goes in `directory`.
#[uniffi::export]
pub fn attachment_plan(directory: String, names: Vec<String>, token: String) -> Vec<String> {
    AgentAttachments::plan(&directory, &names, &token)
}

/// How the agent's message box refers to a file (`@/tmp/…`).
#[uniffi::export]
pub fn attachment_reference(path: String, kind: FfiAgentKind) -> String {
    AgentAttachments::reference(&path, kind.into())
}

/// `text` with `reference` in place of `start..end` (UTF-16 units).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiInserted {
    pub text: String,
    pub cursor: i32,
}

#[uniffi::export]
pub fn attachment_inserting(reference: String, text: String, start: i32, end: i32) -> FfiInserted {
    let (text, cursor) = AgentAttachments::inserting(&reference, &text, start, end);
    FfiInserted { text, cursor }
}
