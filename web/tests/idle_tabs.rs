//! The server's look for idle tabs: only hosts that keep sessions in Herdr
//! are looked at, and a look at a real host runs through. The live test uses
//! the agent fixture named by `MUXVIEW_TEST_SSH=ADDRESS:PORT`, signed in to
//! as `xfiles` / `xfiles`, and is skipped when that isn't set.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use muxview_web::api::WebState;
use muxview_web::auth::Auth;
use muxview_web::config::HostConfig;
use muxview_web::hosts::Hosts;
use muxview_web::idle_tabs::look;
use muxview_web::known_hosts::KnownHostsFile;

fn state(config: HostConfig) -> WebState {
    let dir = common::temp_dir("idle-tabs");
    let hosts = Hosts::new(
        &[config],
        Arc::new(KnownHostsFile::new(dir.join("known_hosts"))),
    );
    WebState::new(hosts, Auth::new("token-for-tests", None))
}

/// A host that keeps no sessions in Herdr is never reached: this one's
/// address answers nobody, so a connection would wait out its timeout.
#[test]
fn a_host_without_herdr_is_left_alone() {
    let mut config = HostConfig::new("box", "Box", "192.0.2.1", "someone");
    config.password = Some("secret".into());
    config.herdr = false;
    let started = Instant::now();
    look(&state(config));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
#[ignore = "needs agent_remote"]
fn a_look_at_a_herdr_host_runs_through() {
    let Some((address, port)) = std::env::var("MUXVIEW_TEST_SSH").ok().and_then(|value| {
        let (address, port) = value.rsplit_once(':')?;
        Some((address.to_string(), port.parse().ok()?))
    }) else {
        eprintln!("MUXVIEW_TEST_SSH is not set; skipped");
        return;
    };
    let mut config = HostConfig::new("box", "Box", &address, "xfiles");
    config.port = port;
    config.password = Some("xfiles".into());
    config.herdr = true;
    let state = state(config);
    look(&state);
    // The host's folders were found on the way, and are kept for the next look.
    let host = state.hosts.get("box").unwrap();
    assert!(!host.homes(false).unwrap().is_empty());
}
