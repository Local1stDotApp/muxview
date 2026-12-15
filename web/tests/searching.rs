//! A search answers one JSON line per batch, and
//! a session shows once, with the words of its newest file.

use std::collections::{HashMap, HashSet};

use muxview_core::json::Json;
use muxview_core::{AgentKind, AgentSession};
use muxview_web::obj;
use muxview_web::searching::{done, failed, hits, progress};

fn session(id: &str, files: &[&str]) -> AgentSession {
    let mut session = AgentSession::new(id, AgentKind::Codex, *files.last().unwrap(), 0.0, 10);
    session.earlier_parts = files[..files.len() - 1]
        .iter()
        .map(|f| f.to_string())
        .collect();
    session
}

#[test]
fn each_answer_is_one_line_of_json() {
    let lines = [
        progress(0, 8, Vec::new()),
        // A snippet's own line break stays inside its JSON string.
        progress(3, 8, vec![obj! { "id" => "a1", "snippet" => "two\nlines" }]),
        done(),
        failed("No route to host"),
    ];
    for line in &lines {
        assert!(line.ends_with('\n'), "{line}");
        assert_eq!(line.matches('\n').count(), 1, "{line}");
    }
    let progress = Json::parse(&lines[1]).unwrap();
    assert_eq!(
        progress
            .get("searched")
            .unwrap()
            .to_i64()
            .unwrap_or_default(),
        3
    );
    assert_eq!(
        progress.get("total").unwrap().to_i64().unwrap_or_default(),
        8
    );
    let hits = progress.get("hits").unwrap().as_array().unwrap_or_default();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].get("id").unwrap().text(), "a1");
    assert_eq!(hits[0].get("snippet").unwrap().text(), "two\nlines");
    assert!(
        Json::parse(&lines[2])
            .unwrap()
            .get("done")
            .unwrap()
            .as_bool()
            .unwrap_or_default()
    );
    assert_eq!(
        Json::parse(&lines[3]).unwrap().get("error").unwrap().text(),
        "No route to host"
    );
}

#[test]
fn a_session_shows_once_with_the_words_of_its_newest_file() {
    let thread = session("t1", &["/logs/t1-older.jsonl", "/logs/t1-newer.jsonl"]);
    let other = session("s2", &["/logs/s2.jsonl"]);
    let by_path: HashMap<String, AgentSession> = [
        ("/logs/t1-older.jsonl", &thread),
        ("/logs/t1-newer.jsonl", &thread),
        ("/logs/s2.jsonl", &other),
    ]
    .into_iter()
    .map(|(path, session)| (path.to_string(), session.clone()))
    .collect();
    let mut seen = HashSet::new();
    let found = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(path, snippet)| (path.to_string(), snippet.to_string()))
            .collect()
    };
    // The newest file is searched first; a log no session lists is left out.
    let first = hits(
        &found(&[
            ("/logs/t1-newer.jsonl", "newer words"),
            ("/logs/s2.jsonl", "other words"),
            ("/logs/gone.jsonl", "lost words"),
        ]),
        &by_path,
        &mut seen,
    );
    let pairs: Vec<(String, String)> = first
        .iter()
        .map(|hit| {
            (
                hit.get("id").unwrap().text(),
                hit.get("snippet").unwrap().text(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        [
            ("t1".to_string(), "newer words".to_string()),
            ("s2".to_string(), "other words".to_string())
        ]
    );
    // The thread's older file, in a later batch, adds nothing.
    let later = hits(
        &found(&[("/logs/t1-older.jsonl", "older words")]),
        &by_path,
        &mut seen,
    );
    assert!(later.is_empty());
}
