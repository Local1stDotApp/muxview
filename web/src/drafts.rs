//! What was typed into a conversation's message box and not sent yet, kept by
//! the server so every browser signed in to it finds the same draft. The page
//! keeps a copy in each browser too, which shows at once and holds what was
//! typed while the server couldn't be reached.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use muxview_core::json::{Json, JsonVal, JsonValObj};

/// One conversation's draft: its text, and when the server took it (ms).
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub text: String,
    pub at: i64,
}

/// The drafts, by `host/kind/session`, oldest first.
pub struct Drafts {
    store: Option<PathBuf>,
    entries: Mutex<Vec<(String, Draft)>>,
    now: fn() -> i64,
}

impl Drafts {
    /// Past this many, the oldest go first, as in the apps and the page.
    pub const LIMIT: usize = 40;

    /// The longest key: a host's id, an agent's kind and a session's id.
    pub const MAX_KEY: usize = 512;

    /// Kept in `store` when there is one, else for as long as the server runs.
    pub fn new(store: Option<PathBuf>) -> Drafts {
        Drafts::with_clock(store, now_millis)
    }

    pub fn with_clock(store: Option<PathBuf>, now: fn() -> i64) -> Drafts {
        let entries = store.as_ref().map(load).unwrap_or_default();
        Drafts {
            store,
            entries: Mutex::new(entries),
            now,
        }
    }

    /// The key a conversation's draft is kept under; a session's id in any case is the same session.
    pub fn key(host: &str, kind: &str, session: &str) -> String {
        format!("{host}/{kind}/{}", session.to_lowercase())
    }

    /// Every draft, as the page reads them: `{key: {text, at}}`.
    pub fn all(&self) -> JsonVal {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut map = JsonValObj::new();
        for (key, draft) in entries.iter() {
            map.insert(key.clone(), json(draft));
        }
        JsonVal::Obj(map)
    }

    pub fn get(&self, key: &str) -> Option<Draft> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, d)| d.clone())
    }

    /// Keeps `text` as the draft under `key`, or none for a blank box; when
    /// the server took it, later than any draft before it.
    pub fn set(&self, key: &str, text: &str) -> i64 {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let latest = entries.iter().map(|(_, d)| d.at).max().unwrap_or(0);
        let at = (self.now)().max(latest + 1);
        entries.retain(|(k, _)| k != key);
        if !text.trim().is_empty() {
            entries.push((
                key.to_string(),
                Draft {
                    text: text.to_string(),
                    at,
                },
            ));
            let over = entries.len().saturating_sub(Self::LIMIT);
            entries.drain(..over);
        }
        if let Some(path) = &self.store
            && let Err(message) = crate::auth::write_private(path, &stored(&entries))
        {
            eprintln!(
                "muxview-web: can't keep drafts in {}: {message}",
                path.display()
            );
        }
        at
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn json(draft: &Draft) -> JsonVal {
    let mut map = JsonValObj::new();
    map.insert("text".into(), JsonVal::Str(draft.text.clone()));
    map.insert("at".into(), JsonVal::Num(draft.at as f64));
    JsonVal::Obj(map)
}

/// The file: `{"drafts": [{"key", "text", "at"}]}`, oldest first.
fn stored(entries: &[(String, Draft)]) -> String {
    let items: Vec<JsonVal> = entries
        .iter()
        .map(|(key, draft)| {
            let mut map = JsonValObj::new();
            map.insert("key".into(), JsonVal::Str(key.clone()));
            map.insert("text".into(), JsonVal::Str(draft.text.clone()));
            map.insert("at".into(), JsonVal::Num(draft.at as f64));
            JsonVal::Obj(map)
        })
        .collect();
    let mut file = JsonValObj::new();
    file.insert("drafts".into(), JsonVal::Arr(items));
    Json::stringify(&JsonVal::Obj(file))
}

/// What the file holds; none when it is missing or can't be read.
fn load(path: &PathBuf) -> Vec<(String, Draft)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = Json::parse(&text) else {
        eprintln!("muxview-web: can't read drafts in {}", path.display());
        return Vec::new();
    };
    let mut entries: Vec<(String, Draft)> = value
        .get("drafts")
        .map(JsonVal::arr)
        .unwrap_or_default()
        .iter()
        .filter_map(|item| {
            let key = item.get("key")?.as_str()?.to_string();
            let text = item.get("text")?.as_str()?.to_string();
            let at = item.get("at").map(JsonVal::long).unwrap_or(0);
            (!key.is_empty() && !text.trim().is_empty()).then_some((key, Draft { text, at }))
        })
        .collect();
    entries.sort_by_key(|(_, draft)| draft.at);
    let over = entries.len().saturating_sub(Drafts::LIMIT);
    entries.drain(..over);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};

    static CLOCK: AtomicI64 = AtomicI64::new(1_000);

    fn tick() -> i64 {
        CLOCK.fetch_add(10, Ordering::SeqCst)
    }

    fn folder(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("muxview-drafts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn keeps_finds_and_clears() {
        let drafts = Drafts::with_clock(None, tick);
        let key = Drafts::key("lab", "claude", "AB-12");
        assert_eq!(key, "lab/claude/ab-12");
        let at = drafts.set(&key, "half a thought");
        assert_eq!(
            drafts.get(&key),
            Some(Draft {
                text: "half a thought".into(),
                at
            })
        );
        drafts.set(&key, "  \n ");
        assert_eq!(drafts.get(&key), None);
        assert_eq!(drafts.all(), JsonVal::Obj(JsonValObj::new()));
    }

    #[test]
    fn later_writes_are_later_whatever_the_clock() {
        fn stopped() -> i64 {
            5
        }
        let drafts = Drafts::with_clock(None, stopped);
        let first = drafts.set("lab/claude/a", "one");
        let second = drafts.set("lab/claude/b", "two");
        assert!(second > first);
    }

    #[test]
    fn the_oldest_goes_past_the_limit() {
        let drafts = Drafts::with_clock(None, tick);
        for i in 0..=Drafts::LIMIT {
            drafts.set(&format!("lab/codex/s{i}"), &format!("words {i}"));
        }
        assert_eq!(drafts.get("lab/codex/s0"), None);
        assert!(drafts.get("lab/codex/s1").is_some());
        drafts.set("lab/codex/s1", "words 1 again");
        drafts.set("lab/codex/s99", "words 99");
        assert!(
            drafts.get("lab/codex/s1").is_some(),
            "one written again counts as new"
        );
        assert_eq!(drafts.get("lab/codex/s2"), None, "so the next oldest goes");
    }

    #[test]
    fn a_new_server_finds_them_in_its_file() {
        let path = folder("file").join("drafts.json");
        let drafts = Drafts::with_clock(Some(path.clone()), tick);
        let at = drafts.set("lab/claude/ab-12", "kept \"quoted\"\nover lines");
        drafts.set("lab/grok/gone", "for a moment");
        drafts.set("lab/grok/gone", "");
        let again = Drafts::with_clock(Some(path.clone()), tick);
        assert_eq!(
            again.get("lab/claude/ab-12"),
            Some(Draft {
                text: "kept \"quoted\"\nover lines".into(),
                at
            })
        );
        assert_eq!(again.get("lab/grok/gone"), None);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
            0,
            "the owner's alone"
        );
    }

    #[test]
    fn a_file_that_cant_be_read_holds_none() {
        let path = folder("broken").join("drafts.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(
            Drafts::with_clock(Some(path), tick).all(),
            JsonVal::Obj(JsonValObj::new())
        );
    }
}
