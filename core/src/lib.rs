//! Muxview's agent core: finds the agents on a server, reads their logs and
//! drives them through Herdr, herdr-core or Rex. The Android and iOS apps
//! call it through the `ffi` crate. It reaches a server only through
//! [`AgentHost`], which each client implements; every call blocks.
//!
//! One module per topic, all re-exported here: [`prelude`] brings every type
//! into scope.

pub mod error;
pub mod ids;
pub mod prelude;
pub mod text;
pub mod time;

pub mod agent_attachments;
pub mod agent_command_list;
pub mod agent_completion;
pub mod agent_conversation;
pub mod agent_dialog_layout;
pub mod agent_document;
pub mod agent_folders;
pub mod agent_host;
pub mod agent_idle_tabs;
pub mod agent_kind;
pub mod agent_live_summary;
pub mod agent_live_switch;
pub mod agent_log_window;
pub mod agent_outbox;
pub mod agent_permissions;
pub mod agent_process_session;
pub mod agent_remote;
pub mod agent_runs;
pub mod agent_session_index;
pub mod agent_session_search;
pub mod agent_settings;
pub mod agent_setup_summary;
pub mod agent_start_options;
pub mod agent_turn_watch;
pub mod agy_records;
pub mod agy_screens;
pub mod claude_input_box;
pub mod claude_live_switch;
pub mod claude_new_session;
pub mod claude_screens;
pub mod codex_command_output;
pub mod codex_live_switch;
pub mod codex_models;
pub mod codex_new_session;
pub mod codex_screens;
pub mod grok_screens;
pub mod grok_store;
pub mod grok_turn_ends;
pub mod herdr_cli;
pub mod herdr_core;
pub mod json;
pub mod login_env;
pub mod rex;
pub mod terminal_runtime;
pub mod transcript;

pub use error::*;

pub use agent_attachments::*;
pub use agent_command_list::*;
pub use agent_completion::*;
pub use agent_conversation::*;
pub use agent_dialog_layout::*;
pub use agent_document::*;
pub use agent_folders::*;
pub use agent_host::*;
pub use agent_idle_tabs::*;
pub use agent_kind::*;
pub use agent_live_summary::*;
pub use agent_live_switch::*;
pub use agent_log_window::*;
pub use agent_outbox::*;
pub use agent_permissions::*;
pub use agent_process_session::*;
pub use agent_remote::*;
pub use agent_runs::*;
pub use agent_session_index::*;
pub use agent_session_search::*;
pub use agent_settings::*;
pub use agent_setup_summary::*;
pub use agent_start_options::*;
pub use agent_turn_watch::*;
pub use agy_records::*;
pub use agy_screens::*;
pub use claude_input_box::*;
pub use claude_live_switch::*;
pub use claude_new_session::*;
pub use claude_screens::*;
pub use codex_command_output::*;
pub use codex_live_switch::*;
pub use codex_models::*;
pub use codex_new_session::*;
pub use codex_screens::*;
pub use grok_screens::*;
pub use grok_store::*;
pub use grok_turn_ends::*;
pub use herdr_cli::*;
pub use herdr_core::*;
pub use json::*;
pub use login_env::*;
pub use rex::*;
pub use terminal_runtime::*;
pub use transcript::*;
