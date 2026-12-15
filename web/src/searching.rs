//! A search of an agent's sessions, as the apps search them
//! (`AgentSessionSearch`): the logs are read where they are, newest first, a
//! batch at a time, and a session counts only where its conversation shows
//! the words. The answer is one JSON line per batch, sent as each batch is
//! done, so recent sessions show while older ones are still being read; the
//! page stops the search by closing the request.

use std::collections::{HashMap, HashSet};

use bytes::Bytes;
use http::StatusCode;
use muxview_core::json::{Json, JsonVal};
use muxview_core::{AgentSession, AgentSessionSearch, text};

use crate::api::{Call, WebState, denied, io, target};
use crate::http::Reply;
use crate::obj;

/// A longer query is not a search a person typed.
pub const MAX_QUERY: usize = 200;

pub fn progress(searched: usize, total: usize, hits: Vec<JsonVal>) -> String {
    Json::stringify(&obj! { "hits" => hits, "searched" => searched, "total" => total }) + "\n"
}

pub fn done() -> String {
    Json::stringify(&obj! { "done" => true }) + "\n"
}

pub fn failed(message: &str) -> String {
    Json::stringify(&obj! { "error" => message }) + "\n"
}

/// The sessions a batch's hits belong to, each once, with the words around
/// the match.
pub fn hits(
    found: &[(String, String)],
    by_path: &HashMap<String, AgentSession>,
    seen: &mut HashSet<String>,
) -> Vec<JsonVal> {
    found
        .iter()
        .filter_map(|(path, snippet)| {
            // The newest file of a session is searched first; its words stay.
            let session = by_path
                .get(path)
                .filter(|session| seen.insert(session.id.clone()))?;
            Some(obj! { "id" => &session.id, "snippet" => snippet })
        })
        .collect()
}

pub async fn search(state: &WebState, call: &Call) -> Reply {
    if let Some(answer) = denied(state, call, false) {
        return answer;
    }
    let (host, home) = match target(state, call).await {
        Ok(target) => target,
        Err(answer) => return answer,
    };
    let query = call.query.get("q").unwrap_or("").trim().to_string();
    if !AgentSessionSearch::is_searchable(&query) || text::utf16_len(&query) > MAX_QUERY {
        return Reply::fail(
            StatusCode::BAD_REQUEST,
            "Type two characters or more to search",
            None,
        );
    }
    let sessions = {
        let (host, home) = (host.clone(), home.clone());
        io(move || Ok(host.known(&home)?)).await
    };
    let sessions = match sessions {
        Ok(sessions) => sessions,
        Err(error) => return Reply::fail(StatusCode::BAD_GATEWAY, &error.message(), None),
    };
    let (sender, receiver) = tokio::sync::mpsc::channel::<Bytes>(16);
    tokio::spawn(async move {
        let mut by_path = HashMap::new();
        for session in &sessions {
            for path in session.parts() {
                by_path.insert(path, session.clone());
            }
        }
        let mut searched = HashSet::new();
        let mut seen = HashSet::new();
        // The page closed the search when a line can't go: another word was
        // typed, or it went elsewhere.
        let first = progress(0, sessions.len(), Vec::new());
        if sender.send(Bytes::from(first)).await.is_err() {
            return;
        }
        let batches = AgentSessionSearch::batches(
            &sessions,
            &AgentSessionSearch::BATCH_SIZES,
            AgentSessionSearch::MAX_FILES,
        );
        for batch in batches {
            let found = {
                let (host, query, batch) = (host.clone(), query.clone(), batch.clone());
                io(move || {
                    let script = AgentSessionSearch::script(&query, &batch);
                    let output = host.remote.run_packed(&script, 180)?;
                    let output = String::from_utf8_lossy(&output).into_owned();
                    // Only where the conversation shows the words, as Find
                    // will.
                    Ok(AgentSessionSearch::parse(&output)
                        .0
                        .iter()
                        .filter_map(|hit| {
                            AgentSessionSearch::verify(hit, &query)
                                .map(|snippet| (hit.path.clone(), snippet))
                        })
                        .collect::<Vec<_>>())
                })
                .await
            };
            let found = match found {
                Ok(found) => found,
                Err(error) => {
                    let _ = sender.send(Bytes::from(failed(&error.message()))).await;
                    return;
                }
            };
            for path in &batch {
                if let Some(session) = by_path.get(path) {
                    searched.insert(session.id.clone());
                }
            }
            let line = progress(
                searched.len(),
                sessions.len(),
                hits(&found, &by_path, &mut seen),
            );
            if sender.send(Bytes::from(line)).await.is_err() {
                return;
            }
        }
        let _ = sender.send(Bytes::from(done())).await;
    });
    Reply::stream(
        StatusCode::OK,
        &[("cache-control", "no-store"), ("x-accel-buffering", "no")],
        "application/x-ndjson",
        receiver,
    )
}
