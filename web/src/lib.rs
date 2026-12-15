//! Muxview's web server: the page, the API it calls, and an SSH host for the
//! agent core. Its routes, answers, headers and data-folder files stay as the
//! page and an existing data folder expect.

pub mod api;
pub mod attachments;
pub mod auth;
pub mod completions;
pub mod config;
pub mod drafts;
pub mod header_values;
pub mod host_keys;
pub mod hosts;
pub mod http;
pub mod idle_tabs;
pub mod java;
pub mod known_hosts;
pub mod multipart;
pub mod searching;
pub mod setup;
pub mod ssh;
pub mod statics;
pub mod streams;
pub mod switching;
pub mod utf8;
pub mod views;
