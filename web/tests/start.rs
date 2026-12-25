//! What a new session can start with, and a terminal
//! started here before its log is found.

mod common;

use std::sync::Arc;

use muxview_core::json::Json;
use muxview_core::{AgentHome, AgentKind, AgentStartOptions};
use muxview_web::config::HostConfig;
use muxview_web::hosts::{Host, terminal_id};
use muxview_web::known_hosts::KnownHostsFile;
use muxview_web::streams::SessionStreams;
use muxview_web::views::start_choices;

fn strings(value: &Json) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_default()
        .iter()
        .map(Json::text)
        .collect()
}

#[test]
fn claude_code_offers_its_modes_models_and_efforts() {
    let choices = start_choices(AgentKind::Claude, None);
    assert_eq!(
        AgentStartOptions::MODES,
        strings(choices.get("modes").unwrap())
    );
    let models = choices
        .get("models")
        .unwrap()
        .as_array()
        .unwrap_or_default();
    let ids: Vec<String> = models
        .iter()
        .map(|model| model.get("id").unwrap().text())
        .collect();
    assert_eq!(AgentStartOptions::MODELS, ids);
    // The page names Claude Code's models itself.
    assert!(models[0].get("title").is_none_or(Json::is_null));
    let efforts = choices.get("efforts").unwrap();
    assert_eq!(
        AgentStartOptions::EFFORTS,
        strings(efforts.get("").unwrap())
    );
    assert_eq!(Some(true), choices.get("ultracode").unwrap().as_bool());
}

#[test]
fn only_claude_code_starts_with_ultracode() {
    for kind in [AgentKind::Codex, AgentKind::Grok, AgentKind::Agy] {
        let choices = start_choices(kind, None);
        assert_eq!(Some(false), choices.get("ultracode").unwrap().as_bool());
    }
}

#[test]
fn codex_without_its_list_offers_no_model_and_its_own_efforts() {
    let choices = start_choices(AgentKind::Codex, None);
    assert_eq!(
        AgentStartOptions::CODEX_MODES,
        strings(choices.get("modes").unwrap())
    );
    assert!(
        choices
            .get("models")
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .is_empty()
    );
    let efforts = choices.get("efforts").unwrap();
    assert_eq!(
        AgentStartOptions::CODEX_EFFORTS,
        strings(efforts.get("").unwrap())
    );
}

#[test]
fn a_terminal_started_here_is_named_by_its_agent_id() {
    assert_eq!(Some("default/w1:p6"), terminal_id("agent:default/w1:p6"));
    assert_eq!(None, terminal_id("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"));
    assert_eq!(None, terminal_id("agent:"));
}

#[test]
fn a_stream_for_a_terminal_has_no_session_until_its_log_is_found() {
    let mut config = HostConfig::new("desk", "Desk", "127.0.0.1", "sam");
    config.port = 1;
    config.password = Some("x".into());
    let known = Arc::new(KnownHostsFile::new(
        common::temp_dir("start").join("known_hosts"),
    ));
    let host = Arc::new(Host::new(&config, &known));
    let home = AgentHome {
        kind: AgentKind::Codex,
        path: "/home/sam/.codex".into(),
        binary_installed: true,
    };
    let (stream, _) = SessionStreams::default().open(&host, &home, "agent:default/w1:p6", None);
    assert_eq!(None, stream.session_id());
    assert!(stream.shows("desk", AgentKind::Codex, "agent:default/w1:p6"));
    // Not a session the page lists yet.
    let streams = SessionStreams::default();
    streams.open(&host, &home, "agent:default/w1:p6", None);
    assert!(streams.shown("desk", AgentKind::Codex).is_empty());
}
