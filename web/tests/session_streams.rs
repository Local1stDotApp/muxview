//! Port of SessionStreamsTest.kt: a page's conversation stream, taken up
//! again by a browser that reconnects, and what its events carry.

mod common;

use std::sync::Arc;

use muxview_core::{AgentHome, AgentKind, SessionTranscript, SessionTranscriptAgent};
use muxview_web::config::HostConfig;
use muxview_web::hosts::Host;
use muxview_web::known_hosts::KnownHostsFile;
use muxview_web::streams::{OutboxRow, SessionStream, SessionStreams, SseEvent, desk_queued};

const SESSION: &str = "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01";

/// Connects only when asked to run something, which these tests never do.
fn host() -> Arc<Host> {
    let mut config = HostConfig::new("desk", "Desk", "127.0.0.1", "sam");
    config.port = 1;
    config.password = Some("x".into());
    let known = Arc::new(KnownHostsFile::new(
        common::temp_dir("streams").join("known_hosts"),
    ));
    Arc::new(Host::new(&config, &known))
}

fn home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Claude,
        path: "/home/sam/.claude".into(),
        binary_installed: true,
    }
}

#[test]
fn a_browser_that_connects_again_takes_up_its_stream() {
    let (host, home) = (host(), home());
    let streams = SessionStreams::default();
    let (first, first_connection) = streams.open(&host, &home, SESSION, None);
    streams.close(&first, first_connection);
    let (again, connection) = streams.open(&host, &home, SESSION, Some(&first.id));
    assert!(Arc::ptr_eq(&first, &again));
    assert_ne!(first_connection, connection);
    // The page shows it again.
    assert_eq!(
        streams
            .shown("desk", AgentKind::Claude)
            .into_iter()
            .collect::<Vec<_>>(),
        [SESSION]
    );
}

#[test]
fn a_stream_is_taken_up_only_for_its_own_session() {
    let (host, home) = (host(), home());
    let streams = SessionStreams::default();
    let (first, _) = streams.open(&host, &home, SESSION, None);
    let (other, _) = streams.open(
        &host,
        &home,
        "8b2d3f01-4c5e-4a7b-8d2f-3e4a5b6c7d02",
        Some(&first.id),
    );
    assert_ne!(first.id, other.id);
    let (unknown, _) = streams.open(&host, &home, SESSION, Some("no-such-stream"));
    assert_ne!(first.id, unknown.id);
}

#[test]
fn an_older_connection_stops_looking_once_a_newer_one_took_the_stream() {
    let (host, home) = (host(), home());
    let streams = SessionStreams::default();
    let (stream, older) = streams.open(&host, &home, SESSION, None);
    let (_, newer) = streams.open(&host, &home, SESSION, Some(&stream.id));
    // Answered before anything is read on the host.
    assert_eq!(stream.look(older).expect("no read"), None);
    // The older connection closing leaves the stream open for the newer one.
    streams.close(&stream, older);
    assert_eq!(stream.closed_at(), None);
    streams.close(&stream, newer);
    assert!(stream.closed_at().is_some());
    assert!(streams.shown("desk", AgentKind::Claude).is_empty());
}

#[test]
#[ignore = "needs agent_outbox"]
fn each_change_to_the_outbox_counts() {
    let (host, home) = (host(), home());
    let (stream, _) = SessionStreams::default().open(&host, &home, SESSION, None);
    let (first, first_revision) = stream.add("Run the tests", Some("a1"));
    let (second, second_revision) = stream.add("Then the docs", Some("b2"));
    assert_eq!(first_revision + 1, second_revision);
    assert_ne!(first, second);
    stream.sent(first);
    stream.unsent(second);
    assert_eq!(stream.pause(), SessionStream::FAST_LOOK);
}

fn row(id: i32, text: &str, state: &str) -> OutboxRow {
    OutboxRow {
        id,
        nonce: None,
        text: text.into(),
        state: state.into(),
    }
}

#[test]
fn the_queue_shows_only_what_was_not_sent_from_the_page() {
    let mut transcript =
        SessionTranscript::new(SessionTranscriptAgent::ClaudeCode, None, Vec::new());
    transcript.queued = vec!["typed  at\nthe desk".into(), "Run the tests".into()];
    let outbox = [row(1, "Run the   tests", "queued")];
    assert_eq!(
        desk_queued(Some(&transcript), &outbox),
        ["typed  at\nthe desk"]
    );
    // A message on its way but not read off the queue yet keeps the queue as
    // it is.
    let sending = [row(1, "Run the tests", "sending")];
    assert_eq!(desk_queued(Some(&transcript), &sending), transcript.queued);
    // The log keeps the start of a long message, cut with an ellipsis.
    let mut long = transcript.clone();
    long.queued = vec!["Please read the whole design doc and…".into()];
    let typed = [row(
        2,
        "Please read the whole design doc and tell me what is missing",
        "queued",
    )];
    assert!(desk_queued(Some(&long), &typed).is_empty());
}

#[test]
fn the_hello_event_names_its_stream() {
    assert_eq!(
        SseEvent::with_id("hello", "{}", "s1").text(),
        "id: s1\nevent: hello\ndata: {}\n\n"
    );
    assert_eq!(
        SseEvent::new("live", "{}").text(),
        "event: live\ndata: {}\n\n"
    );
}
