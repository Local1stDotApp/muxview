//! Which session each running agent counts for,
//! including a terminal this server opened that Herdr names no session for.
//! And what a session list asks the host for: the logs it has not read, a
//! few commands at once; and a list of folders, the newest log of each.

mod common;

use std::sync::{Arc, Mutex};

use indexmap::IndexSet;
use muxview_core::{
    AgentError, AgentHome, AgentHost, AgentHostFiles, AgentKind, AgentRemote, HerdrAgent,
    HerdrAgentStatus, Result,
};
use muxview_web::config::HostConfig;
use muxview_web::hosts::Host;
use muxview_web::known_hosts::KnownHostsFile;
use muxview_web::views;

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
fn a_host_that_cannot_be_reached_does_not_say_who_runs_a_session() {
    let host = host();
    for id in [SESSION, "agent:t1"] {
        assert!(host.agent(AgentKind::Codex, id).is_err(), "{id}");
    }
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

/// A host that answers the two commands a session list runs, from the logs
/// it is given, and notes which logs each title read named.
#[derive(Default)]
struct Logs {
    /// Each log's number and when it was last written.
    logs: Mutex<Vec<(usize, u64)>>,
    reads: Mutex<Vec<Vec<usize>>>,
    /// How many logs share a folder; all of them where it is 0.
    per_folder: usize,
}

impl Logs {
    fn of(count: usize) -> Arc<Logs> {
        Logs::in_folders(count, 0)
    }

    fn in_folders(count: usize, per_folder: usize) -> Arc<Logs> {
        let logs = Logs {
            per_folder,
            ..Logs::default()
        };
        // The first is the newest.
        *logs.logs.lock().unwrap() = (0..count).map(|n| (n, 1_000_000 - n as u64)).collect();
        Arc::new(logs)
    }

    /// The folder the agent worked in when it wrote log `n`.
    fn folder(&self, n: usize) -> String {
        match self.per_folder {
            0 => "shop".into(),
            share => format!("shop-{}", n / share),
        }
    }

    fn id(n: usize) -> String {
        format!("00000000-0000-4000-8000-{n:012}")
    }

    fn written(&self, n: usize, at: u64) {
        for log in self.logs.lock().unwrap().iter_mut() {
            if log.0 == n {
                log.1 = at;
            }
        }
    }

    /// The logs each title read named, and none after.
    fn take_reads(&self) -> Vec<Vec<usize>> {
        std::mem::take(&mut *self.reads.lock().unwrap())
    }
}

impl AgentHost for Logs {
    fn id(&self) -> String {
        "desk".into()
    }

    fn name(&self) -> String {
        "Desk".into()
    }

    fn uses_herdr(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        let logs = self.logs.lock().unwrap().clone();
        if command.contains("xf-s ") {
            let mut listing = String::from("xf-plain\n");
            for (n, written) in &logs {
                listing += &format!(
                    "xf-s {written} 100 projects/-srv-{}/{}.jsonl\n",
                    self.folder(*n),
                    Logs::id(*n)
                );
            }
            return Ok((listing + "xf-done\n").into_bytes());
        }
        if command.contains("xf-f ") {
            let named: Vec<usize> = logs
                .iter()
                .map(|(n, _)| *n)
                .filter(|n| command.contains(&Logs::id(*n)))
                .collect();
            let mut found = String::new();
            for n in &named {
                let folder = self.folder(*n);
                found += &format!(
                    "xf-f /home/sam/.claude/projects/-srv-{folder}/{}.jsonl\n\"aiTitle\":\"Order {n}\"\n\"cwd\":\"/srv/{folder}\"\n",
                    Logs::id(*n)
                );
            }
            self.reads.lock().unwrap().push(named);
            return Ok((found + "xf-done\n").into_bytes());
        }
        Err(AgentError::io(format!("unexpected command: {command}")))
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::io("no files"))
    }
}

fn listing(logs: &Arc<Logs>) -> (Host, AgentHome) {
    let mut config = HostConfig::new("desk", "Desk", "127.0.0.1", "sam");
    config.port = 1;
    config.password = Some("x".into());
    let known = Arc::new(KnownHostsFile::new(
        common::temp_dir("hosts").join("known_hosts"),
    ));
    let mut host = Host::new(&config, &known);
    host.remote = AgentRemote::new(logs.clone());
    let home = AgentHome {
        kind: AgentKind::Claude,
        path: "/home/sam/.claude".into(),
        binary_installed: true,
    };
    (host, home)
}

fn sorted(reads: Vec<Vec<usize>>) -> Vec<usize> {
    let mut all: Vec<usize> = reads.into_iter().flatten().collect();
    all.sort_unstable();
    all
}

#[test]
fn a_list_read_again_reads_only_the_logs_written_since() {
    let logs = Logs::of(3);
    let (host, home) = listing(&logs);
    let first = host.sessions(&home).unwrap();
    assert_eq!(vec![0, 1, 2], sorted(logs.take_reads()));
    assert_eq!(Some("Order 1"), first[1].title.as_deref());

    // Nothing was written: no log is read again. Every list once read its
    // first forty logs again, a second and a half on a Mac.
    let again = host.sessions(&home).unwrap();
    assert_eq!(Vec::<Vec<usize>>::new(), logs.take_reads());
    assert_eq!(first, again);

    logs.written(2, 2_000_000);
    let after = host.sessions(&home).unwrap();
    assert_eq!(vec![vec![2]], logs.take_reads());
    assert_eq!(Logs::id(2), after[0].id);
    assert_eq!(Some("Order 2"), after[0].title.as_deref());
    assert_eq!(Some("Order 0"), after[1].title.as_deref());
}

#[test]
fn a_list_comes_with_titles_for_its_first_screen_read_a_few_logs_a_command() {
    let logs = Logs::of(50);
    let (host, home) = listing(&logs);
    let sessions = host.sessions(&home).unwrap();
    assert_eq!(50, sessions.len());
    let reads = logs.take_reads();
    // Four commands at once, five logs each, and no log twice.
    assert_eq!(
        vec![5, 5, 5, 5],
        reads.iter().map(Vec::len).collect::<Vec<_>>()
    );
    assert_eq!((0..20).collect::<Vec<_>>(), sorted(reads));
    // The list keeps its order, newest first, whichever command answered first.
    for (n, session) in sessions.iter().enumerate() {
        assert_eq!(Logs::id(n), session.id);
        assert_eq!(n < 20, session.details_loaded, "log {n}");
    }
}

#[test]
fn rows_that_scroll_into_view_get_their_titles_and_keep_them() {
    let logs = Logs::of(50);
    let (host, home) = listing(&logs);
    host.sessions(&home).unwrap();
    logs.take_reads();

    let wanted: IndexSet<String> = [Logs::id(30), Logs::id(31), Logs::id(3)]
        .into_iter()
        .collect();
    let filled = host.details(&home, &wanted).unwrap();
    // One command for so few, and none for the row whose title was read.
    assert_eq!(vec![vec![30, 31]], logs.take_reads());
    let titles: Vec<Option<&str>> = filled
        .iter()
        .map(|session| session.title.as_deref())
        .collect();
    assert_eq!(
        vec![Some("Order 3"), Some("Order 30"), Some("Order 31")],
        titles
    );

    // The next list has them, with nothing read.
    let again = host.sessions(&home).unwrap();
    assert_eq!(Vec::<Vec<usize>>::new(), logs.take_reads());
    assert_eq!(Some("Order 31"), again[31].title.as_deref());
}

#[test]
fn the_new_session_form_reads_the_newest_log_of_each_folder_it_offers() {
    // Sixty logs, two a folder. The list reads its first twenty, ten folders'.
    let logs = Logs::in_folders(60, 2);
    let (host, home) = listing(&logs);
    let projects = host.projects(&home, 12).unwrap();
    // Then one command for the newest log of the eleventh and the twelfth.
    let reads = logs.take_reads();
    assert_eq!(Some(&vec![20, 22]), reads.last());
    assert_eq!((0..20).chain([20, 22]).collect::<Vec<_>>(), sorted(reads));
    assert_eq!(30, projects.len());
    assert_eq!(Some("/srv/shop-11"), projects[11].cwd.as_deref());
    assert_eq!(None, projects[12].cwd.as_deref());
    // The form offers the folders it knows, the newest first.
    let offered = views::projects(&projects, None);
    assert_eq!(12, offered.len());
    assert_eq!(
        r#"{"name":"shop-0","cwd":"/srv/shop-0"}"#,
        offered[0].to_string()
    );

    // Again, nothing is read. The form once took its folders from the
    // sessions whose titles the list had read, and offered three of ten.
    host.projects(&home, 12).unwrap();
    assert_eq!(Vec::<Vec<usize>>::new(), logs.take_reads());

    // The Projects tab reads the rest, one log a folder.
    let all = host.projects(&home, usize::MAX).unwrap();
    assert_eq!(
        (12..30).map(|folder| folder * 2).collect::<Vec<_>>(),
        sorted(logs.take_reads())
    );
    assert!(all.iter().all(|project| project.cwd.is_some()));
}
