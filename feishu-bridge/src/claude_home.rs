//! What the bridge reads from Claude Code's own folder (`~/.claude`, or
//! `$CLAUDE_CONFIG_DIR`). Read only: the bridge never writes there.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use muxview_core::{AgentIdleTabs, time};
use serde_json::Value;

pub struct ClaudeHome {
    root: PathBuf,
}

/// A session's log in a folder, as `//resume` lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionLog {
    pub id: String,
    pub log: PathBuf,
    pub modified: SystemTime,
    /// The title Claude Code gave it, else its first message.
    pub title: Option<String>,
}

/// A Claude Code process running now, from Claude Code's own record of it
/// (`sessions/<pid>.json`).
#[derive(Debug, Clone, PartialEq)]
pub struct OpenSession {
    pub pid: u32,
    pub session_id: String,
    pub name: Option<String>,
    /// Claude Code says it is in a turn (`"status": "busy"`).
    pub busy: bool,
    /// The Herdr pane the process was started in, if it was started in one.
    pub pane: Option<StartedIn>,
}

/// The Herdr pane a process was started in, as Herdr wrote it into the
/// pane's environment (`HERDR_SESSION`, `HERDR_PANE_ID`). It says where to
/// look and proves nothing: a pane can move, and the process can leave its
/// foreground. Herdr says what runs in a pane now.
#[derive(Debug, Clone, PartialEq)]
pub struct StartedIn {
    pub session: Option<String>,
    pub pane_id: String,
}

/// A folder sessions ran in, with when its newest log last changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub path: PathBuf,
    pub last_used: SystemTime,
}

impl ClaudeHome {
    pub fn new(root: PathBuf) -> Self {
        ClaudeHome { root }
    }

    /// `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
    pub fn from_env() -> Self {
        let root = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude")
            });
        ClaudeHome::new(root)
    }

    /// The folder itself (`~/.claude`).
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    /// The log of `session_id`: `projects/<folder>/<id>.jsonl`. The folder is
    /// named after the working folder in a way that cannot be undone, so it
    /// is looked for rather than worked out.
    pub fn log(&self, session_id: &str) -> Option<PathBuf> {
        let name = format!("{}.jsonl", session_id.to_lowercase());
        std::fs::read_dir(self.projects())
            .ok()?
            .flatten()
            .map(|project| project.path().join(&name))
            .find(|path| path.is_file())
    }

    /// The folders sessions ran in, the most recently used first: from the
    /// newest log of each project, which names its working folder near its
    /// top. Folders that no longer exist are left out.
    pub fn recent_folders(&self, limit: usize) -> Vec<Folder> {
        let Ok(projects) = std::fs::read_dir(self.projects()) else {
            return Vec::new();
        };
        let mut folders: Vec<Folder> = projects
            .flatten()
            .filter_map(|project| newest_log(&project.path()))
            .filter_map(|(log, modified)| {
                let cwd = first_cwd(&log)?;
                Path::new(&cwd).is_dir().then(|| Folder {
                    path: PathBuf::from(cwd),
                    last_used: modified,
                })
            })
            .collect();
        folders.sort_by_key(|f| std::cmp::Reverse(f.last_used));
        folders.dedup_by(|a, b| a.path == b.path);
        folders.truncate(limit);
        folders
    }

    /// The sessions that ran in `folder`, the most recently changed first.
    pub fn sessions_in(&self, folder: &Path, limit: usize) -> Vec<SessionLog> {
        let Ok(projects) = std::fs::read_dir(self.projects()) else {
            return Vec::new();
        };
        let mut sessions: Vec<(PathBuf, SystemTime)> = projects
            .flatten()
            .filter(|project| {
                newest_log(&project.path())
                    .and_then(|(log, _)| first_cwd(&log))
                    .is_some_and(|cwd| Path::new(&cwd) == folder)
            })
            .flat_map(|project| session_logs(&project.path()))
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.1));
        sessions.truncate(limit);
        sessions
            .into_iter()
            .map(|(log, modified)| SessionLog {
                id: log
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                title: log_title(&log),
                log,
                modified,
            })
            .collect()
    }

    /// The sessions whose id starts with `prefix` (a whole id, or enough of
    /// one), in any folder.
    pub fn sessions_named(&self, prefix: &str) -> Vec<String> {
        let prefix = prefix.trim().to_lowercase();
        if prefix.len() < 4 {
            return Vec::new();
        }
        let Ok(projects) = std::fs::read_dir(self.projects()) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = projects
            .flatten()
            .flat_map(|project| session_logs(&project.path()))
            .filter_map(|(log, _)| Some(log.file_stem()?.to_string_lossy().into_owned()))
            .filter(|id| id.starts_with(&prefix))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The Claude Code processes running now, and the session each has
    /// open. A record left by a process that has gone is not counted.
    pub fn open_sessions(&self) -> Vec<OpenSession> {
        let Ok(records) = std::fs::read_dir(self.root.join("sessions")) else {
            return Vec::new();
        };
        records
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|entry| {
                let record: Value =
                    serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok()?;
                let pid = u32::try_from(record["pid"].as_u64()?).ok()?;
                let started = record["procStart"].as_str().map(str::to_string);
                if !process_runs(pid, started.as_deref()) {
                    return None;
                }
                Some(OpenSession {
                    pid,
                    session_id: record["sessionId"].as_str()?.to_lowercase(),
                    name: record["name"].as_str().map(str::to_string),
                    busy: record["status"].as_str() == Some("busy"),
                    pane: std::fs::read(format!("/proc/{pid}/environ"))
                        .ok()
                        .and_then(|environ| started_in(&environ)),
                })
            })
            .collect()
    }
}

/// Whether `pid` runs and is the process that wrote the record: the start
/// time Linux gives it (`/proc/<pid>/stat`, field 22) is the one recorded.
fn process_runs(pid: u32, started: Option<&str>) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some(started) = started else {
        return true;
    };
    // The name in parentheses may hold spaces; the fields follow the last ")".
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map(|(_, rest)| rest.split_whitespace().collect())
        .unwrap_or_default();
    fields.get(19) == Some(&started)
}

/// The Herdr pane named in a process's environment, as Linux keeps it
/// (`/proc/<pid>/environ`: `NAME=value` entries, each ended by a NUL).
fn started_in(environ: &[u8]) -> Option<StartedIn> {
    let value = |name: &str| {
        environ
            .split(|byte| *byte == 0)
            .filter_map(|entry| std::str::from_utf8(entry).ok())
            .find_map(|entry| entry.strip_prefix(name)?.strip_prefix('='))
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    Some(StartedIn {
        pane_id: value("HERDR_PANE_ID")?,
        session: value("HERDR_SESSION"),
    })
}

/// A project's session logs, with when each last changed.
fn session_logs(project: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = std::fs::read_dir(project) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "jsonl"))
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with("agent-"))
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.modified().ok()?)))
        .collect()
}

/// The title Claude Code last gave a session (`ai-title`, near the end),
/// else the first thing typed in it.
pub fn log_title(log: &Path) -> Option<String> {
    const TAIL: u64 = 256 * 1024;
    let mut file = File::open(log).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let titled = String::from_utf8_lossy(&tail)
        .lines()
        .rev()
        .filter(|line| line.contains("\"ai-title\""))
        .find_map(|line| {
            let value: Value = serde_json::from_str(line).ok()?;
            value["aiTitle"].as_str().map(str::to_string)
        });
    if titled.is_some() {
        return titled;
    }
    let mut head = vec![0u8; 256 * 1024];
    let read = File::open(log).ok()?.read(&mut head).ok()?;
    head.truncate(read);
    String::from_utf8_lossy(&head).lines().find_map(|line| {
        let value: Value = serde_json::from_str(line).ok()?;
        if value["type"] != "user" || value["isMeta"] == true {
            return None;
        }
        let text = value["message"]["content"].as_str()?.trim();
        (!text.is_empty() && !text.starts_with('<')).then(|| text.chars().take(60).collect())
    })
}

/// The folder a session ran in, as its log names it.
pub fn session_cwd(log: &Path) -> Option<String> {
    first_cwd(log)
}

/// The session a `/clear` (or `/new`, `/reset`) began this log from, as
/// its `derived-from` line says (line 3 since Claude Code 2.1.330), and
/// whether that is settled: the line was found, or the log is past the
/// lines that would hold it.
pub fn cleared_parent(log: &Path) -> (Option<String>, bool) {
    const HEAD_LINES: usize = 12;
    let mut head = vec![0u8; 64 * 1024];
    let Some(read) = File::open(log)
        .ok()
        .and_then(|mut file| file.read(&mut head).ok())
    else {
        return (None, false);
    };
    head.truncate(read);
    let text = String::from_utf8_lossy(&head);
    // A line still being written is not read yet.
    let whole = text.matches('\n').count();
    for line in text.lines().take(whole.min(HEAD_LINES)) {
        if !line.contains("\"derived-from\"") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let parent = value["sessions"].as_array().and_then(|sessions| {
            sessions
                .iter()
                .find(|s| s["via"] == "clear")
                .and_then(|s| s["id"].as_str())
                .map(str::to_lowercase)
        });
        return (parent, true);
    }
    (None, whole >= HEAD_LINES)
}

fn newest_log(project: &Path) -> Option<(PathBuf, SystemTime)> {
    std::fs::read_dir(project)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "jsonl"))
        // Subagent logs are not sessions of their own.
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with("agent-"))
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.modified().ok()?)))
        .max_by_key(|(_, modified)| *modified)
}

/// The `cwd` a log names in its first lines.
fn first_cwd(log: &Path) -> Option<String> {
    let mut head = vec![0u8; 64 * 1024];
    let read = File::open(log).ok()?.read(&mut head).ok()?;
    head.truncate(read);
    String::from_utf8_lossy(&head)
        .lines()
        .filter(|line| line.contains("\"cwd\""))
        .find_map(|line| {
            let value: Value = serde_json::from_str(line).ok()?;
            value["cwd"].as_str().map(str::to_string)
        })
}

/// Whether Claude Code has a scheduled task to come in this session, which
/// lives in its process alone.
pub fn runs_later(log: &Path) -> std::io::Result<bool> {
    let lines = BufReader::new(File::open(log)?).split(b'\n');
    let lines = lines.map_while(Result::ok);
    let lines = lines.map(|line| String::from_utf8_lossy(&line).into_owned());
    Ok(AgentIdleTabs::runs_later(lines, time::now_millis()))
}

/// What the latest answer in the log was given, in tokens: what the next
/// turn sends, cache included. None before the first answer.
pub fn context_tokens(log: &Path) -> Option<u64> {
    const TAIL: u64 = 512 * 1024;
    let mut file = File::open(log).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let text = String::from_utf8_lossy(&tail);
    text.lines()
        .rev()
        .filter(|line| line.contains("\"usage\""))
        .find_map(|line| {
            let value: Value = serde_json::from_str(line).ok()?;
            let usage = &value["message"]["usage"];
            let count = |key: &str| usage[key].as_u64().unwrap_or(0);
            usage.is_object().then(|| {
                count("input_tokens")
                    + count("cache_creation_input_tokens")
                    + count("cache_read_input_tokens")
            })
        })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn home() -> (PathBuf, ClaudeHome) {
        let dir = std::env::temp_dir().join(format!(
            "feishu-bridge-claude-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("projects")).unwrap();
        (dir.clone(), ClaudeHome::new(dir))
    }

    fn write(path: &Path, lines: &[&str]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::create(path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    #[test]
    fn finds_a_log_by_its_session_id() {
        let (dir, home) = home();
        let log = dir.join("projects/-tmp-a/0f8e2c1a-4b5d-4e6f-8a9b-0c1d2e3f4a5b.jsonl");
        write(&log, &["{}"]);
        assert_eq!(home.log("0F8E2C1A-4B5D-4E6F-8A9B-0C1D2E3F4A5B"), Some(log));
        assert_eq!(home.log("nope"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_folders_that_still_exist_from_their_logs() {
        let (dir, home) = home();
        let real = dir.join("work");
        std::fs::create_dir_all(&real).unwrap();
        let cwd_line = format!(r#"{{"type":"user","cwd":"{}"}}"#, real.display());
        write(
            &dir.join("projects/-x-work/s1.jsonl"),
            &[r#"{"type":"summary"}"#, &cwd_line],
        );
        write(
            &dir.join("projects/-gone/s2.jsonl"),
            &[r#"{"cwd":"/no/such/folder"}"#],
        );
        let folders = home.recent_folders(10);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].path, real);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_a_folders_sessions_newest_first_with_their_titles() {
        let (dir, home) = home();
        let real = dir.join("work");
        std::fs::create_dir_all(&real).unwrap();
        let cwd = format!(
            r#"{{"type":"user","cwd":"{}","message":{{"content":"fix the build"}}}}"#,
            real.display()
        );
        write(
            &dir.join("projects/-x-work/aaaa1111-0000-4000-8000-000000000001.jsonl"),
            &[&cwd],
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        write(
            &dir.join("projects/-x-work/bbbb2222-0000-4000-8000-000000000002.jsonl"),
            &[&cwd, r#"{"type":"ai-title","aiTitle":"Release notes"}"#],
        );
        write(&dir.join("projects/-x-work/agent-1.jsonl"), &[&cwd]);
        let sessions = home.sessions_in(&real, 10);
        let titles: Vec<_> = sessions
            .iter()
            .map(|s| (s.id.as_str(), s.title.as_deref()))
            .collect();
        assert_eq!(
            titles,
            [
                (
                    "bbbb2222-0000-4000-8000-000000000002",
                    Some("Release notes")
                ),
                (
                    "aaaa1111-0000-4000-8000-000000000001",
                    Some("fix the build")
                ),
            ]
        );
        assert_eq!(
            home.sessions_named("BBBB2"),
            ["bbbb2222-0000-4000-8000-000000000002"]
        );
        assert!(
            home.sessions_named("bb").is_empty(),
            "too short to name one"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
    fn a_running_claude_code_counts_and_one_that_has_gone_does_not() {
        let (dir, home) = home();
        let pid = std::process::id();
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let started = stat
            .rsplit_once(')')
            .unwrap()
            .1
            .split_whitespace()
            .nth(19)
            .unwrap()
            .to_owned();
        let record = |pid: u32, started: &str, id: &str| {
            format!(r#"{{"pid":{pid},"sessionId":"{id}","procStart":"{started}","name":"desk"}}"#)
        };
        write(
            &dir.join(format!("sessions/{pid}.json")),
            &[&record(pid, &started, "S-1")],
        );
        // The same pid, started at another time: a record left behind.
        write(&dir.join("sessions/1.json"), &[&record(pid, "1", "s-2")]);
        // Where this test runs decides the pane (a Herdr pane, or none).
        let open: Vec<OpenSession> = home
            .open_sessions()
            .into_iter()
            .map(|open| OpenSession { pane: None, ..open })
            .collect();
        assert_eq!(
            open,
            [OpenSession {
                pid,
                session_id: "s-1".into(),
                name: Some("desk".into()),
                busy: false,
                pane: None,
            }]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_process_names_the_herdr_pane_it_was_started_in() {
        let environ =
            b"HOME=/home/dana\0HERDR_PANE_ID=w7:p1\0XHERDR_SESSION=no\0HERDR_SESSION=flow\0";
        assert_eq!(
            started_in(environ),
            Some(StartedIn {
                session: Some("flow".into()),
                pane_id: "w7:p1".into(),
            })
        );
        // Herdr's default session may go unnamed; no pane means no Herdr.
        assert_eq!(
            started_in(b"HERDR_PANE_ID=w1:p2\0\xff\xfe=1\0"),
            Some(StartedIn {
                session: None,
                pane_id: "w1:p2".into(),
            })
        );
        assert_eq!(
            started_in(b"HOME=/home/dana\0HERDR_PANE_ID=\0HERDR_SESSION=flow\0"),
            None
        );
        assert_eq!(started_in(b""), None);
    }

    #[test]
    fn reads_the_last_answers_context() {
        let (dir, _) = home();
        let log = dir.join("s.jsonl");
        write(
            &log,
            &[
                r#"{"type":"assistant","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":100}}}"#,
                r#"{"type":"assistant","message":{"usage":{"input_tokens":2,"cache_creation_input_tokens":30,"cache_read_input_tokens":90000}}}"#,
                r#"{"type":"user","message":{"content":"next"}}"#,
            ],
        );
        assert_eq!(context_tokens(&log), Some(90032));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
