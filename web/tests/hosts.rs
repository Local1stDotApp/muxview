//! Port of HostsTest.kt: which session each running agent counts for,
//! including a terminal this server opened that Herdr names no session for.

mod common;

use std::sync::Arc;

use muxview_core::{AgentKind, HerdrAgent, HerdrAgentStatus};
use muxview_web::config::HostConfig;
use muxview_web::hosts::Host;
use muxview_web::known_hosts::KnownHostsFile;

const SESSION: &str = "019a7c20-1f2e-7d3c-8b4a-5e6f7a8b9c01";

/// Connects only when asked to run something, which these tests never do;
/// where one tries (a Claude Code pane, whose desk `/clear` would be looked
/// for), nothing listens.
fn host() -> Arc<Host> {
    let mut config = HostConfig::new("desk", "Desk", "127.0.0.1", "sam");
    config.port = 1;
    config.password = Some("x".into());
    let known = Arc::new(KnownHostsFile::new(
        common::temp_dir("hosts").join("known_hosts"),
    ));
    Arc::new(Host::new(&config, &known))
}

fn codex(pane: &str, session_id: Option<&str>) -> HerdrAgent {
    let mut agent = HerdrAgent::new(pane);
    agent.agent = Some("codex".into());
    agent.status = HerdrAgentStatus::Idle;
    agent.session_id = session_id.map(str::to_string);
    agent.session = Some("@hc".into());
    agent
}

#[test]
fn an_agent_herdr_names_a_session_for_runs_it() {
    let host = host();
    let agent = codex("t1", Some(&SESSION.to_uppercase()));
    assert_eq!(
        Some(&agent),
        host.by_session(AgentKind::Codex, std::slice::from_ref(&agent))
            .get(SESSION)
    );
}

#[test]
fn a_terminal_opened_here_runs_its_session_while_herdr_names_none() {
    let host = host();
    let started = codex("t2", None);
    let listed = std::slice::from_ref(&started);
    assert_eq!(None, host.by_session(AgentKind::Codex, listed).get(SESSION));
    host.opened(AgentKind::Codex, SESSION, &started);
    assert_eq!(
        Some(&started),
        host.by_session(AgentKind::Codex, listed).get(SESSION)
    );
    // Another kind's sessions are not this terminal's.
    assert_eq!(
        None,
        host.by_session(AgentKind::Claude, listed).get(SESSION)
    );
    // Once Herdr names another session for it, that one is what it runs.
    let moved = codex("t2", Some("11111111-2222-3333-4444-555555555555"));
    assert_eq!(
        None,
        host.by_session(AgentKind::Codex, &[moved]).get(SESSION)
    );
}

#[test]
fn a_closed_terminal_is_forgotten() {
    let host = host();
    let started = codex("t3", None);
    host.opened(AgentKind::Codex, SESSION, &started);
    assert!(host.by_session(AgentKind::Codex, &[]).is_empty());
    // A new terminal that happens to get the same id later is not taken for it.
    assert_eq!(
        None,
        host.by_session(AgentKind::Codex, &[codex("t3", None)])
            .get(SESSION)
    );
}
