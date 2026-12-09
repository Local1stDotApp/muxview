//! Who may use the page. The page drives coding agents on the hosts, so every
//! call but signing in needs the token, or the cookie that signing in with it
//! gives. Calls that change something also need [`Auth::HEADER`], which a
//! page on another site cannot send.
//!
//! Sign-ins outlast a restart: the store, in the data folder, keeps each
//! session's cookie as a hash keyed with the token, never the cookie itself,
//! and when it runs out. The key is the token, so a new token signs every
//! browser out. Without a store, sign-ins last as long as the server. The
//! store's format is the Kotlin server's, byte for byte, so swapping one
//! server for the other keeps everyone signed in.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{KeyInit, Mac};
use indexmap::IndexMap;
use muxview_core::kt;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Mutex;

type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

pub struct Auth {
    token: String,
    store: Option<PathBuf>,
    now: Clock,
    /// Session hashes and when each runs out, in the order they began.
    sessions: Mutex<IndexMap<String, i64>>,
    failures: Mutex<HashMap<String, Failures>>,
    store_lock: Mutex<()>,
    header: String,
}

#[derive(Debug, Clone, Copy)]
struct Failures {
    count: i32,
    since: i64,
}

impl Auth {
    pub const COOKIE: &str = "muxview_session";
    pub const HEADER: &str = "X-Muxview";
    pub const SESSION_MILLIS: i64 = 30 * 24 * 3_600 * 1_000;
    pub const MAX_FAILURES: i32 = 10;
    pub const LOCKOUT_MILLIS: i64 = 10 * 60 * 1_000;

    pub fn new(token: &str, store: Option<PathBuf>) -> Auth {
        Auth::with_clock(token, store, Box::new(kt::now_millis))
    }

    pub fn with_clock(token: &str, store: Option<PathBuf>, now: Clock) -> Auth {
        let mut auth = Auth {
            token: token.to_string(),
            store,
            now,
            sessions: Mutex::new(IndexMap::new()),
            failures: Mutex::new(HashMap::new()),
            store_lock: Mutex::new(()),
            header: String::new(),
        };
        auth.header = format!("muxview-sessions-1 {}", auth.digest("sessions"));
        auth.load();
        auth
    }

    /// True when `presented` is the token. Comparing takes the same time
    /// whatever it holds.
    pub fn matches(&self, presented: &str) -> bool {
        let a = presented.as_bytes();
        let b = self.token.as_bytes();
        let mut differ = a.len() ^ b.len();
        for (index, byte) in b.iter().enumerate() {
            differ |= usize::from(a.get(index).copied().unwrap_or(0) ^ byte);
        }
        differ == 0
    }

    /// A new signed-in session's cookie value.
    pub fn sign_in(&self) -> String {
        let cookie = Auth::random_token();
        let until = (self.now)() + Auth::SESSION_MILLIS;
        lock(&self.sessions).insert(self.digest(&cookie), until);
        self.save();
        cookie
    }

    /// Ends the cookie's session, also for every later run of the server.
    pub fn sign_out(&self, cookie: Option<&str>) {
        let Some(cookie) = cookie else { return };
        let removed = lock(&self.sessions)
            .shift_remove(&self.digest(cookie))
            .is_some();
        if removed {
            self.save();
        }
    }

    /// Whether the cookie belongs to a session that has not run out.
    pub fn knows(&self, cookie: Option<&str>) -> bool {
        let Some(cookie) = cookie else { return false };
        let id = self.digest(cookie);
        let mut sessions = lock(&self.sessions);
        let Some(&until) = sessions.get(&id) else {
            return false;
        };
        if until < (self.now)() {
            sessions.shift_remove(&id);
            return false;
        }
        true
    }

    /// Whether a bearer token in the Authorization header is the token.
    pub fn bearer(&self, header: Option<&str>) -> bool {
        match header.and_then(|header| header.strip_prefix("Bearer ")) {
            Some(presented) => self.matches(kt::trim(presented)),
            None => false,
        }
    }

    /// Whether `client` has to wait before trying the token again.
    pub fn locked_out(&self, client: &str) -> bool {
        let mut failures = lock(&self.failures);
        let Some(seen) = failures.get(client).copied() else {
            return false;
        };
        if (self.now)() - seen.since > Auth::LOCKOUT_MILLIS {
            failures.remove(client);
            return false;
        }
        seen.count >= Auth::MAX_FAILURES
    }

    pub fn failed(&self, client: &str) {
        let now = (self.now)();
        let mut failures = lock(&self.failures);
        let next = match failures.get(client) {
            None => Failures {
                count: 1,
                since: now,
            },
            // The window starts at the first failure; it doesn't slide.
            Some(old) if now - old.since > Auth::LOCKOUT_MILLIS => Failures {
                count: 1,
                since: now,
            },
            Some(old) => Failures {
                count: old.count + 1,
                since: old.since,
            },
        };
        failures.insert(client.to_string(), next);
    }

    pub fn succeeded(&self, client: &str) {
        lock(&self.failures).remove(client);
    }

    /// `text` as the store keeps it: an HMAC-SHA256 keyed with the token.
    fn digest(&self, text: &str) -> String {
        // HMAC takes a key of any length, so this never fails.
        let mut mac = match hmac::Hmac::<sha2::Sha256>::new_from_slice(self.token.as_bytes()) {
            Ok(mac) => mac,
            Err(_) => return String::new(),
        };
        mac.update(text.as_bytes());
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }

    /// Reads the sessions that haven't run out; a store written under another
    /// token counts for nothing.
    fn load(&mut self) {
        let Some(path) = self.store.as_ref().filter(|path| path.is_file()) else {
            return;
        };
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let text = kt::string_from_utf8(&bytes);
        let lines = reader_lines(&text);
        if lines.first().copied() != Some(self.header.as_str()) {
            return;
        }
        let time = (self.now)();
        let sessions = self
            .sessions
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for line in &lines[1..] {
            let parts: Vec<&str> = line.split(' ').collect();
            let Some(until) = parts.get(1).and_then(|until| kt::to_long_or_null(until)) else {
                continue;
            };
            if parts.len() == 2 && until > time {
                sessions.insert(parts[0].to_string(), until);
            }
        }
    }

    /// Writes the sessions that haven't run out. When that fails, they last
    /// as long as the server.
    fn save(&self) {
        let Some(path) = self.store.as_ref() else {
            return;
        };
        let _held = lock(&self.store_lock);
        let time = (self.now)();
        let mut text = format!("{}\n", self.header);
        for (id, until) in lock(&self.sessions).iter() {
            if *until > time {
                text.push_str(&format!("{id} {until}\n"));
            }
        }
        if let Err(message) = write_private(path, &text) {
            eprintln!(
                "muxview-web: can't keep sign-ins in {}: {message}",
                path.display()
            );
        }
    }

    /// 24 random bytes as unpadded base64url, for a token or a cookie.
    pub fn random_token() -> String {
        let mut bytes = [0u8; 24];
        // The system's random source failing leaves nothing safe to hand out.
        if getrandom::fill(&mut bytes).is_err() {
            panic!("the system's random source failed");
        }
        URL_SAFE_NO_PAD.encode(bytes)
    }
}

/// Writes `.<name>.tmp` beside `path` readable by its owner alone, then moves
/// it over `path` in one step, as the Kotlin server does.
pub(crate) fn write_private(path: &std::path::Path, text: &str) -> Result<(), String> {
    let absolute = std::path::absolute(path).map_err(|error| error.to_string())?;
    let folder = absolute.parent().ok_or_else(|| "no folder".to_string())?;
    let name = absolute
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = folder.join(format!(".{name}.tmp"));
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        // Java's default 0666 without its read bits: only the owner's comes back below.
        .mode(0o622)
        .open(&temp);
    let mut file = opened.map_err(|error| crate::config::java_io_message(&temp, &error))?;
    file.write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    drop(file);
    let mode = std::fs::metadata(&temp)
        .map_err(|error| error.to_string())?
        .permissions()
        .mode();
    std::fs::set_permissions(
        &temp,
        std::fs::Permissions::from_mode((mode & !0o444) | 0o400),
    )
    .map_err(|error| error.to_string())?;
    std::fs::rename(&temp, path).map_err(|error| error.to_string())
}

/// `File.readLines()`: lines end at `\n`, `\r` or `\r\n`; no empty last line.
fn reader_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find(['\n', '\r']) {
            Some(end) => {
                lines.push(&rest[..end]);
                let skip = if rest[end..].starts_with("\r\n") {
                    2
                } else {
                    1
                };
                rest = &rest[end + skip..];
            }
            None => {
                lines.push(rest);
                rest = "";
            }
        }
    }
    lines
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
