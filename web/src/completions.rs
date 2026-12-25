//! The commands and files the message box completes, as the agent's CLI
//! offers them (see `AgentCompletion`). What a server lists is kept a little
//! while, so a word typed letter by letter costs one listing, not one a key.
//! Everything here only reads.

use std::collections::HashMap;
use std::sync::Mutex;

use muxview_core::json::Json;
use muxview_core::{AgentCommand, AgentCompletionItem, AgentFileSearch, AgentHome, Result, time};

use crate::hosts::Host;
use crate::obj;

/// A session's agent stays in its folder.
pub const FOLDER_MS: i64 = 5 * 60_000;

/// A new command or file shows within this.
pub const LIST_MS: i64 = 30_000;

type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// What a listing of files was for, and the paths it gave.
type Listing = (String, Vec<String>);

struct Kept<T> {
    value: T,
    at: i64,
}

pub struct Completions {
    now: Clock,
    folders: Mutex<HashMap<String, Kept<Option<String>>>>,
    commands: Mutex<HashMap<String, Kept<Vec<AgentCommand>>>>,
    files: Mutex<HashMap<String, Kept<Listing>>>,
}

impl Default for Completions {
    fn default() -> Self {
        Completions::with_clock(Box::new(time::now_millis))
    }
}

impl Completions {
    pub fn with_clock(now: Clock) -> Completions {
        Completions {
            now,
            folders: Mutex::new(HashMap::new()),
            commands: Mutex::new(HashMap::new()),
            files: Mutex::new(HashMap::new()),
        }
    }

    fn fresh(&self, at: i64, ms: i64) -> bool {
        (self.now)() - at < ms
    }

    /// The session's folder: where its agent runs, else where its log says
    /// it started. Blocking.
    pub fn folder(
        &self,
        host: &Host,
        home: &AgentHome,
        session_id: &str,
    ) -> Result<Option<String>> {
        let key = format!(
            "{}|{}|{}",
            host.config.id,
            home.kind.raw_value(),
            session_id.to_lowercase()
        );
        if let Some(kept) = lock(&self.folders).get(&key)
            && self.fresh(kept.at, FOLDER_MS)
        {
            return Ok(kept.value.clone());
        }
        let running = host
            .agent(home.kind, session_id)
            .ok()
            .flatten()
            .and_then(|agent| agent.cwd)
            .filter(|cwd| !cwd.is_empty());
        let cwd = match running {
            Some(cwd) => Some(cwd),
            None => host
                .remote
                .session(home, session_id)?
                .and_then(|session| session.cwd),
        };
        let at = (self.now)();
        lock(&self.folders).insert(
            key,
            Kept {
                value: cwd.clone(),
                at,
            },
        );
        Ok(cwd)
    }

    /// The CLI's own commands and those its files add, for an agent working
    /// in `cwd`. Blocking.
    pub fn commands(
        &self,
        host: &Host,
        home: &AgentHome,
        cwd: Option<&str>,
    ) -> Result<Vec<AgentCommand>> {
        let key = format!(
            "{}|{}|{}",
            host.config.id,
            home.kind.raw_value(),
            cwd.unwrap_or("null")
        );
        if let Some(kept) = lock(&self.commands).get(&key)
            && self.fresh(kept.at, LIST_MS)
        {
            return Ok(kept.value.clone());
        }
        let listed = host.remote.commands(home, cwd)?;
        let at = (self.now)();
        lock(&self.commands).insert(
            key,
            Kept {
                value: listed.clone(),
                at,
            },
        );
        Ok(listed)
    }

    /// The paths for `query` in `cwd`. A word typed on from one the server
    /// listed whole is looked up in that listing: what holds the longer
    /// word's letters in order is among what held the shorter's. Blocking.
    pub fn host_files(&self, host: &Host, cwd: &str, query: &str) -> Result<Vec<String>> {
        let key = format!("{}|{cwd}", host.config.id);
        self.files(&key, query, |query| {
            host.remote.completion_files(cwd, query)
        })
    }

    pub fn files(
        &self,
        key: &str,
        query: &str,
        list: impl FnOnce(&str) -> Result<Vec<String>>,
    ) -> Result<Vec<String>> {
        if let Some(kept) = lock(&self.files).get(key)
            && self.fresh(kept.at, LIST_MS)
        {
            let (listed_for, paths) = &kept.value;
            if let Some(narrowed) = AgentFileSearch::narrowed(listed_for, paths, query) {
                return Ok(narrowed);
            }
        }
        let listed = list(query)?;
        let at = (self.now)();
        lock(&self.files).insert(
            key.to_string(),
            Kept {
                value: (query.to_string(), listed.clone()),
                at,
            },
        );
        Ok(listed)
    }

    /// One row as the page reads it.
    pub fn row(item: &AgentCompletionItem) -> Json {
        obj! {
            "label" => &item.label,
            "detail" => &item.detail,
            "insert" => &item.insert,
            "kind" => item.kind.name().to_lowercase(),
            "tag" => item.tag.clone(),
            "hint" => item.hint.clone(),
            "enterSends" => item.enter_sends(),
            "opensFolder" => item.opens_folder(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
