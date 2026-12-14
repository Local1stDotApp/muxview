//! Muxview's agent core: finds the agents on a server, reads their logs and
//! drives them through Herdr, herdr-core or Rex. A faithful port of the
//! Kotlin `android/agent-core`, whose code and tests are its specification.
//! It reaches a server only through [`AgentHost`], which each client
//! implements; every call blocks.
//!
//! One module per Kotlin file, all re-exported here, so the crate reads like
//! the Kotlin package: [`prelude`] brings every type into scope.

// Names and shapes follow the Kotlin original (`HerdrCLI`, nested types
// flattened into long names, data classes with many fields), and the ports
// keep its control flow so the two can be read side by side.
#![allow(
    clippy::upper_case_acronyms,
    clippy::enum_variant_names,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::large_enum_variant,
    clippy::wrong_self_convention,
    clippy::should_implement_trait,
    clippy::len_without_is_empty,
    clippy::inherent_to_string,
    clippy::new_without_default,
    clippy::needless_range_loop,
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::comparison_chain,
    clippy::nonminimal_bool,
    clippy::if_same_then_else,
    clippy::doc_lazy_continuation,
    clippy::doc_overindented_list_items
)]

pub mod error;
pub mod kt;
pub mod prelude;

pub mod agent_attachments;
pub mod agent_command_list;
pub mod agent_completion;
pub mod agent_conversation;
pub mod agent_dialog_layout;
pub mod agent_document;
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
pub use grok_turn_ends::*;
pub use herdr_cli::*;
pub use herdr_core::*;
pub use json::*;
pub use login_env::*;
pub use rex::*;
pub use terminal_runtime::*;
pub use transcript::*;
