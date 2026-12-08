//! Muxview's web server: the page, the API it calls, and an SSH host for the
//! agent core. A port of the Kotlin server in `src/main/kotlin` (Ktor and
//! sshj) with the same routes, answers, headers and files, so either server
//! can take the other's place behind the same data folder.

pub mod api;
pub mod auth;
pub mod completions;
pub mod config;
pub mod host_keys;
pub mod hosts;
pub mod http;
pub mod java;
pub mod known_hosts;
pub mod searching;
pub mod setup;
pub mod ssh;
pub mod statics;
pub mod streams;
pub mod switching;
pub mod views;
