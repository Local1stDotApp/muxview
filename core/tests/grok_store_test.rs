//! Sessions of Grok Build 2, which keeps each in a SQLite database: how they
//! are listed, read, followed, paged and searched. The databases are made by
//! `fixtures/agent-host/grok_store.py`, in the shape Grok Build 2.0.25 writes,
//! and read by the scripts themselves in the system's `sh`.

mod temp_dir;

use muxview_core::prelude::*;
use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use temp_dir::TempDir;

const ID: &str = "01a2f3c4-5d6e-7f80-9a1b-2c3d4e5f6a11";
const START: i64 = 1_790_000_000_000;

fn json(text: &str) -> Json {
    Json::parse(text).unwrap_or_else(|error| panic!("{error:?}: {text}"))
}

/// Writes a session into Grok's folder `grok` and returns the path a list
/// knows it by. `rest` is what comes after the id, as JSON members.
fn session(grok: &Path, id: &str, rest: &str) -> String {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/agent-host/grok_store.py"
    );
    let mut python = Command::new("python3")
        .arg(script)
        .arg(grok)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python3");
    let input = format!(r#"{{"id":"{id}","cwd":"/home/dev/garden","at":{START},{rest}}}"#);
    json(&input);
    python
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = python.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn sh(script: &str) -> String {
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Runs the scripts here, and counts them.
#[derive(Default)]
struct Here {
    looks: RefCell<Vec<usize>>,
}

impl AgentLogReaderRunner for Here {
    fn run(&self, lines: &[String]) -> Result<Vec<u8>> {
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(lines.join("; "))
            .output()?;
        self.looks.borrow_mut().push(output.stdout.len());
        Ok(output.stdout)
    }
}

fn read(outcome: Result<AgentLogReaderOutcome>) -> SessionTranscript {
    match outcome {
        Ok(AgentLogReaderOutcome::Read {
            transcript: Some(transcript),
            ..
        }) => transcript,
        other => panic!("{other:?}"),
    }
}

/// The transcript as short lines: what kind of row, its mark, its text.
fn rows(transcript: &SessionTranscript) -> Vec<String> {
    use SessionTranscriptEntryKind as Kind;
    transcript
        .entries
        .iter()
        .map(|entry| {
            let kind = match &entry.kind {
                Kind::User => "you".to_string(),
                Kind::Assistant => "grok".to_string(),
                Kind::Thinking => "thought".to_string(),
                Kind::Tool { name } => format!("[{name}]"),
                Kind::ToolResult { failed: false } => "=".to_string(),
                Kind::ToolResult { failed: true } => "= failed".to_string(),
                Kind::Turn { .. } => "--".to_string(),
                Kind::Note => format!("note {}", entry.mark.as_deref().unwrap_or("")),
                Kind::Compacted { .. } => "compacted".to_string(),
            };
            let text: String = entry.text.chars().take(120).collect();
            format!("{} {}", kind.trim(), text.replace('\n', "⏎"))
        })
        .collect()
}

fn look(path: &str) -> SessionTranscript {
    let reader = AgentLogReader::new(AgentLogReader::FIRST_BYTES, AgentLogReader::PAGE_BYTES);
    read(reader.read_more(&[path.to_string()], &Here::default()))
}

const TURNS: &str = r#"
  {"user":"Which bed needs water?\nLook at @/tmp/leaf.png","ms":5200,"effort":"high","steps":[
    {"think":"The beans want shade."},
    {"say":"I'll look."},
    {"tool":"Shell","args":{"command":"ls beds","description":"List the beds"},"result":"exit: 0\nbeans\nsquash\n"},
    {"tool":"Read","args":{"path":"/home/dev/garden/beds.txt","offset":3,"limit":10},"result":"3→beans"},
    {"tool":"Grep","args":{"pattern":"bean","path":"/home/dev/garden"},"result":"<workspace_result workspace_path=\"/home/dev/garden\">\n./beds.txt\n  3:beans\n</workspace_result>"},
    {"say":"The **beans** do."}]},
  {"user":"Water them","ms":2700,"outcome":2,"words":"cancelled from grok TUI","steps":[
    {"tool":"Shell","args":{"command":"cat hose"},"result":"exit: 1\ncat: hose: No such file or directory"},
    {"tool":"Write","args":{"path":"/home/dev/garden/log.txt","contents":"wet"},"result":"Refused","error":true},
    {"say":"Water is r"}]},
  {"user":"Go on","ms":80,"outcome":3,"words":"API error (status 400 Bad Request): invalid_request_error: The well is dry"},
  {"shell":"echo done","stdout":"done\n"},
  {"user":"<system_notification>\nThe following task has finished.\n<task>\nkind: subagent\nstatus: success\ntask_id: 1\ntitle: Walk the beds\ndetail: All dry.\nTwo of them very.\n</task>\n</system_notification>\n<user_query>Go on.</user_query>",
   "simulated":true,"ms":6300,"steps":[{"say":"Noted."}]},
  {"user":"","images":2,"ms":1000,"compacted":{"after":0,"summary":"The beans were dry."},"steps":[{"say":"Two leaves."}]}"#;

const SHOWN: &[&str] = &[
    "you Which bed needs water?⏎Look at @/tmp/leaf.png",
    "thought The beans want shade.",
    "grok I'll look.",
    "[Ran] ls beds",
    "= beans⏎squash",
    "[Read] /home/dev/garden/beds.txt · lines 3-12",
    "= 3→beans",
    "[Grep] bean · /home/dev/garden",
    "= ./beds.txt⏎  3:beans",
    "grok The **beans** do.",
    "-- Worked for 5.2s",
    "you Water them",
    "[Ran] cat hose",
    "= failed cat: hose: No such file or directory",
    "[Write] /home/dev/garden/log.txt",
    "= failed Refused",
    "grok Water is r",
    "-- Turn cancelled by user in 2.7s.",
    "you Go on",
    "note ┃ Bad request (400): invalid_request_error: The well is dry",
    "[Ran (user)] echo done",
    "= done",
    "note • Subagent completed: “Walk the beds”⏎All dry.⏎Two of them very.",
    "grok Noted.",
    "-- Worked for 6.3s",
    "you [Image]⏎[Image]",
    "compacted The beans were dry.",
    "grok Two leaves.",
    "-- Worked for 1.0s",
];

#[test]
fn a_session_shows_as_groks_screen_shows_it() {
    let folder = TempDir::new("grok-store");
    let path = session(folder.path(), ID, &format!(r#""turns":[{TURNS}]"#));
    let transcript = look(&path);
    assert_eq!(rows(&transcript), SHOWN);
    assert_eq!(transcript.run.model.as_deref(), Some("grok-4.7-build"));
}

#[test]
fn a_running_session_is_read_with_its_journal() {
    let files = |folder: &str| sh(&format!("ls {folder}"));
    let folder = TempDir::new("grok-store");
    let live = session(
        folder.path(),
        ID,
        r#""live":true,"turns":[{"user":"Water the beans","steps":[{"say":"I will."}]}],
           "running":{"tool":"Shell","args":{"command":"sleep 60"}}"#,
    );
    let within = AgentPath::deleting_last_component(&live);
    assert!(files(&within).contains("session.sqlite-wal"));
    // The call under way has no step yet, and the turn no end.
    assert_eq!(
        rows(&look(&live)),
        ["you Water the beans", "grok I will.", "[Ran] sleep 60"]
    );
    assert!(files(&within).contains("session.sqlite-wal"));
}

#[test]
fn a_closed_session_in_a_folder_with_odd_characters_reads_and_leaves_no_file() {
    let folder = TempDir::new("grok store #1 100%3f?");
    let path = session(folder.path(), ID, &format!(r#""turns":[{TURNS}]"#));
    let within = AgentPath::deleting_last_component(&path);
    let files = || {
        let mut names: Vec<_> = std::fs::read_dir(&within)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let before = files();
    assert_eq!(before.len(), 3, "{before:?}");
    assert_eq!(rows(&look(&path)), SHOWN);
    assert_eq!(files(), before);
}

/// Each of the three programs that can read the database, alone on the PATH.
/// One the machine lacks is left out, but at least one is there.
#[test]
fn any_of_the_three_programs_reads_the_same() {
    let folder = TempDir::new("grok-store");
    let grok = folder.path().join("grok");
    let path = session(&grok, ID, &format!(r#""turns":[{TURNS}]"#));
    let database = format!(
        "{}/session.sqlite",
        AgentPath::deleting_last_component(&path)
    );
    let which = |name: &str| sh(&format!("command -v {name}")).trim().to_string();
    let run = |bin: &Path| {
        let output = Command::new("/bin/sh")
            .env("PATH", bin)
            .arg("-c")
            .arg(format!(
                "{}; xf_sql {} \"select 'xf '||key from ItemTable\"",
                GrokStore::shell(),
                AgentShell::quote(&database)
            ))
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    let bin = |name: &str| {
        let bin = folder.path().join(format!("bin-{name}"));
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(which("sed"), bin.join("sed")).unwrap();
        bin
    };
    let mut readers = 0;
    for name in ["sqlite3", "python3"] {
        let program = which(name);
        if program.is_empty() {
            continue;
        }
        let bin = bin(name);
        std::fs::write(
            bin.join(name),
            format!("#!/bin/sh\nexec {program} \"$@\"\n"),
        )
        .unwrap();
        sh(&format!("chmod +x {}", bin.join(name).display()));
        assert_eq!(run(&bin), "xf agentHost:sessionManifest", "{name}");
        readers += 1;
    }
    assert!(readers > 0);
    let none = bin("none");
    assert_eq!(run(&none), "xf-no-sqlite");
    // Grok's own Node, beside its sessions. The one here must know SQLite.
    let node = which("node");
    let knows = !node.is_empty()
        && sh(&format!(
            "{node} --no-warnings -e 'require(\"node:sqlite\");console.log(1)' 2>/dev/null"
        )) == "1\n";
    if knows {
        let own = grok.join("runtime/0f/node/bin");
        std::fs::create_dir_all(&own).unwrap();
        std::os::unix::fs::symlink(&node, own.join("node")).unwrap();
        assert_eq!(run(&none), "xf agentHost:sessionManifest", "node");
    }
}

#[test]
fn a_server_that_cannot_read_one_says_what_it_needs() {
    struct Without;
    impl AgentLogReaderRunner for Without {
        fn run(&self, _: &[String]) -> Result<Vec<u8>> {
            Ok(b"xf-no-sqlite\n\nxf-end\n".to_vec())
        }
    }
    let reader = AgentLogReader::new(1 << 20, 4 << 20);
    let path = format!("/home/dev/.grok/agent-host/sessions/{ID}/meta.json");
    let error = reader.read_more(&[path], &Without).unwrap_err();
    assert_eq!(
        error.message(),
        "Reading this Grok session needs sqlite3 or python3 on the server"
    );
}

#[test]
fn a_look_reads_only_what_came_since() {
    let folder = TempDir::new("grok-store");
    let first = r#"{"user":"Water the beans","ms":900,"steps":[{"say":"Done."}]}"#;
    let write = |turns: &str| session(folder.path(), ID, &format!(r#""turns":[{turns}]"#));
    let path = vec![write(first)];
    let here = Here::default();
    let reader = AgentLogReader::new(1 << 20, 4 << 20);
    let before = rows(&read(reader.read_more(&path, &here)));
    assert_eq!(
        before,
        ["you Water the beans", "grok Done.", "-- Worked for 0.9s"]
    );
    assert!(matches!(
        reader.read_more(&path, &here),
        Ok(AgentLogReaderOutcome::Unchanged)
    ));
    // The turn as it begins, then with its end.
    write(&format!(r#"{first},{{"user":"And the squash"}}"#));
    let after = rows(&read(reader.read_more(&path, &here)));
    assert_eq!(after[3..], ["you And the squash"]);
    write(&format!(
        r#"{first},{{"user":"And the squash","ms":400,"steps":[{{"say":"It rained."}}]}}"#
    ));
    let after = rows(&read(reader.read_more(&path, &here)));
    assert_eq!(after[..3], before);
    assert_eq!(
        after[3..],
        [
            "you And the squash",
            "grok It rained.",
            "-- Worked for 0.4s"
        ]
    );
    // Another database in its place is read from its end again.
    std::fs::remove_dir_all(AgentPath::deleting_last_component(&path[0])).unwrap();
    assert!(matches!(
        reader.read_more(&path, &here),
        Ok(AgentLogReaderOutcome::Missing)
    ));
    write(r#"{"user":"A new garden","ms":100}"#);
    assert_eq!(
        rows(&read(reader.read_more(&path, &here))),
        ["you A new garden", "-- Worked for 0.1s"]
    );
}

/// Thirty turns whose tools printed a lot, each with an answer of its own.
fn long(folder: &Path) -> (String, Vec<String>) {
    let turns = (0..30)
        .map(|at| {
            let output = format!("line of bed {at}\\n").repeat(40);
            let compacted = if at == 17 {
                r#""compacted":{"after":1,"summary":"Seventeen turns."},"#
            } else {
                ""
            };
            format!(
                r#"{{"user":"Bed {at}?",{compacted}"ms":1000,"steps":[
                  {{"tool":"Shell","args":{{"command":"look {at}"}},"result":"exit: 0\n{output}"}},
                  {{"say":"Bed {at} is {}."}}]}}"#,
                if at == 6 { "a Marrow's" } else { "fine" }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let path = session(folder, ID, &format!(r#""turns":[{turns}]"#));
    let whole = rows(&look(&path));
    assert_eq!(whole.len(), 30 * 5 + 1);
    (path, whole)
}

#[test]
fn the_first_look_takes_the_end_and_earlier_stretches_join_up_exactly() {
    let folder = TempDir::new("grok-store");
    let (path, whole) = long(folder.path());
    let here = Here::default();
    let reader = AgentLogReader::new(12 << 10, 24 << 10);
    let end = rows(&read(reader.read_more(std::slice::from_ref(&path), &here)));
    assert!(
        end.len() > 3 && end.len() < whole.len() / 3,
        "{}",
        end.len()
    );
    assert_eq!(end[..], whole[whole.len() - end.len()..]);
    let mut shown = end;
    let mut steps = 0;
    while reader.has_earlier() {
        let earlier = reader.read_earlier(&here).unwrap().unwrap();
        let now = rows(earlier.transcript.as_ref().unwrap());
        assert_eq!(now.len(), shown.len() + earlier.entries as usize);
        assert_eq!(now[now.len() - shown.len()..], shown[..]);
        assert!(earlier.entries > 0 || !reader.has_earlier());
        shown = now;
        steps += 1;
    }
    assert!(steps > 2, "{steps}");
    assert_eq!(shown, whole);
    assert!(reader.read_earlier(&here).unwrap().is_none());
    // What is said after that shows below all of it.
    assert!(matches!(
        reader.read_more(&[path], &here),
        Ok(AgentLogReaderOutcome::Unchanged)
    ));
}

#[test]
fn find_reads_back_to_the_newest_earlier_mention() {
    let folder = TempDir::new("grok-store");
    let (path, whole) = long(folder.path());
    let here = Here::default();
    let reader = AgentLogReader::new(8 << 10, 24 << 10);
    read(reader.read_more(&[path], &here));
    assert!(
        reader
            .read_earlier_matching(&here, "zebra")
            .unwrap()
            .is_none()
    );
    let found = reader
        .read_earlier_matching(&here, "a marrow's")
        .unwrap()
        .unwrap();
    let now = rows(found.transcript.as_ref().unwrap());
    assert_eq!(now[..], whole[whole.len() - now.len()..]);
    let at = now
        .iter()
        .position(|row| row == "grok Bed 6 is a Marrow's.");
    // With some of what came before it, and not all.
    assert!(at.is_some_and(|at| at > 3), "{at:?}");
    assert!(reader.has_earlier());
}

fn home(folder: &Path) -> AgentHome {
    AgentHome {
        kind: AgentKind::Grok,
        path: folder.to_str().unwrap().to_string(),
        binary_installed: true,
    }
}

#[test]
fn a_list_has_the_sessions_grok_opened_with_their_folder_and_title() {
    let folder = TempDir::new("grok-store");
    let home = home(folder.path());
    let one = r#"{"user":"Hello","ms":100,"steps":[{"say":"Hi."}]}"#;
    let named = session(
        folder.path(),
        ID,
        &format!(r#""title":"Water the \"beans\"","turns":[{one}]"#),
    );
    let child = "01a2f3c4-5d6e-7f80-9a1b-2c3d4e5f6a12";
    session(
        folder.path(),
        child,
        &format!(r#""opened":false,"turns":[{one}]"#),
    );
    // Not named yet: Grok shows what was typed.
    let new = "01a2f3c4-5d6e-7f80-9a1b-2c3d4e5f6a13";
    session(folder.path(), new, &format!(r#""turns":[{one}]"#));
    let typed = folder.path().join("sessions/%2Fhome%2Fdev%2Fgarden");
    std::fs::create_dir_all(&typed).unwrap();
    std::fs::write(
        typed.join("prompt_history.jsonl"),
        format!(
            "{{\"timestamp\":\"t\",\"session_id\":\"{ID}\",\"prompt\":\"Water\",\"is_bash\":false}}\n{{\"timestamp\":\"t\",\"session_id\":\"{new}\",\"prompt\":\"Hello\\nthere\",\"is_bash\":false}}\n"
        ),
    )
    .unwrap();
    // A session of Grok Build 1 that Grok Build 2 went on with, and one it
    // did not.
    let old = "01a2f3c4-5d6e-7f80-9a1b-2c3d4e5f6a14";
    for id in [ID, old] {
        let folder = typed.join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("chat_history.jsonl"), "{}\n").unwrap();
        std::fs::write(
            folder.join("summary.json"),
            "{\n  \"info\": {\"cwd\": \"/home/dev/garden\"},\n  \"session_summary\": \"Before\"\n}\n",
        )
        .unwrap();
        sh(&format!(
            "touch -t 202601010000 '{}/chat_history.jsonl'",
            folder.display()
        ));
    }

    let list = AgentSessionScan::parse_list(&sh(&AgentSessionScan::list_command(&home)), &home)
        .expect("a whole list");
    let paths: Vec<String> = list.iter().map(|session| session.path.clone()).collect();
    let details = sh(&AgentSessionScan::detail_command(&paths, AgentKind::Grok));
    let list = AgentSessionScan::apply(&AgentSessionScan::parse_details(&details), &list);
    let mut shown: Vec<_> = list
        .iter()
        .map(|session| {
            assert_eq!(session.cwd.as_deref(), Some("/home/dev/garden"));
            assert!(session.has_project());
            (session.id.as_str(), session.display_title().unwrap())
        })
        .collect();
    shown.sort();
    assert_eq!(
        shown,
        [
            (ID, "Water the \"beans\"".to_string()),
            (new, "Hello".to_string()),
            (old, "Before".to_string()),
        ]
    );
    let found =
        AgentSessionScan::parse_list(&sh(&AgentSessionScan::find_command(&home, ID)), &home)
            .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, named);

    // An open tab's log is the one Grok writes now.
    let logs = AgentIdleTabs::log_command(&home, &[ID.to_string()], false);
    let logs = AgentIdleTabs::parse_logs(&sh(&logs), AgentKind::Grok).unwrap();
    assert_eq!(logs[ID].file.modified as f64, found[0].mtime);
}

#[test]
fn a_search_finds_words_said_and_done() {
    let folder = TempDir::new("grok-store '1'");
    let path = session(folder.path(), ID, &format!(r#""turns":[{TURNS}]"#));
    let search = |query: &str| {
        let script = AgentSessionSearch::script(query, std::slice::from_ref(&path));
        let (hits, done) = AgentSessionSearch::parse(&sh(&script.join("; ")));
        assert!(done, "{query}");
        assert!(hits.len() < 2);
        let hit = hits.first()?;
        assert_eq!(hit.path, path);
        AgentSessionSearch::verify(hit, query)
    };
    assert_eq!(search("I'LL LOOK").as_deref(), Some("I'll look."));
    assert_eq!(
        search("the **beans** do").as_deref(),
        Some("The **beans** do.")
    );
    assert!(
        search("which bed")
            .unwrap()
            .starts_with("Which bed needs water?")
    );
    assert!(search("cat hose").unwrap().contains("cat hose"));
    assert!(search("no such file").unwrap().contains("No such file"));
    assert_eq!(search("zebra"), None);
    // What only the model is told is not what anyone said.
    assert_eq!(search("you are a coding agent"), None);
    assert_eq!(search("workspace path"), None);
    assert_eq!(search("experimental_content"), None);
}

#[test]
fn a_store_session_is_known_by_its_path() {
    let path = format!("/home/dev/.grok/agent-host/sessions/{ID}/meta.json");
    assert!(GrokStore::holds(&path));
    assert_eq!(GrokStore::id(&path).as_deref(), Some(ID));
    for other in [
        format!("/home/dev/.grok/agent-host/sessions/{ID}/session.sqlite"),
        format!("/home/dev/.grok/xagent-host/sessions/{ID}/meta.json"),
        format!("/home/dev/.grok/sessions/%2Fhome/{ID}/chat_history.jsonl"),
        "/home/dev/.grok/agent-host/sessions/notes/meta.json".to_string(),
    ] {
        assert!(!GrokStore::holds(&other), "{other}");
    }
}
