// Port of agent/AgentSessionIndexTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview, itself a port of
// `apple/Tests/MuxviewCoreTests/AgentSessionIndexTests.swift`.

mod temp_dir;

use muxview_core::prelude::*;

fn home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Claude,
        path: "/home/dev/.claude".into(),
        binary_installed: true,
    }
}

fn codex_home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Codex,
        path: "/home/dev/.codex".into(),
        binary_installed: true,
    }
}

fn agent_home(kind: AgentKind, path: &str, binary_installed: bool) -> AgentHome {
    AgentHome {
        kind,
        path: path.into(),
        binary_installed,
    }
}

fn set(items: &[&str]) -> IndexSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn probe_finds_folders_and_commands() {
    let output = [
        "Last login: Thu Nov 12",
        "xf-agent claude /home/dev/.claude",
        "xf-bin claude",
        "xf-agent codex /home/dev/.codex",
        "xf-agent grok /home/dev/.grok",
        "xf-bin grok",
        "xf-agent agy /home/dev/.gemini/antigravity-cli",
        "xf-done",
    ]
    .join("\n");
    assert_eq!(
        AgentProbe::parse(&output),
        Some(vec![
            agent_home(AgentKind::Claude, "/home/dev/.claude", true),
            agent_home(AgentKind::Codex, "/home/dev/.codex", false),
            agent_home(AgentKind::Grok, "/home/dev/.grok", true),
            agent_home(AgentKind::Agy, "/home/dev/.gemini/antigravity-cli", false),
        ])
    );
    assert_eq!(AgentProbe::parse("xf-done"), Some(vec![]));
    assert_eq!(
        AgentProbe::parse("xf-agent claude /home/dev/.claude"),
        None,
        "An exec that died is not an answer"
    );
    // The Swift test prints this command (`XFCMD probe`); here it is held to the same text.
    assert_eq!(
        AgentProbe::command(),
        LOGIN.to_string()
            + r#"has() { command -v "$1" >/dev/null 2>&1 && return 0; ${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; "#
            + r#"(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; wait $p; r=$?; kill $k 2>/dev/null; return $r; }; "#
            + r#"for p in claude:.claude codex:.codex grok:.grok agy:.gemini/antigravity-cli; do a=${p%%:*}; d=${p#*:}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done; "#
            // Rex, where it is installed; RexTest's list lines pin the lines that find it.
            + REX_RESOLVE
            + "; "
            + r#"[ -n "$rx" ] && echo xf-rex; "#
            + "echo xf-done'"
    );
}

#[test]
fn list_sorts_newest_first_and_skips_subagent_logs() {
    let output = [
        "xf-s 1794470000 217552 projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl",
        "xf-s 1794473600 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
        "xf-s 1794473700 100 projects/-home-dev-notes/agent-a1b2c3d.jsonl",
        "stat: cannot statx 'projects/empty/*.jsonl': No such file or directory",
        "xf-done",
    ]
    .join("\n");
    let sessions = AgentSessionScan::parse_list(&output, &home()).expect("a listing");
    assert_eq!(
        sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![
            "956f13c0-6812-4ca1-92d3-7f6c2bbeb235",
            "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c",
        ]
    );
    assert_eq!(
        sessions[1].path,
        "/home/dev/.claude/projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl"
    );
    assert_eq!(sessions[1].size, 217_552);
    assert_eq!(sessions[1].mtime, 1_794_470_000.0);
    assert_eq!(
        AgentSessionScan::parse_list("xf-s 1 2 projects/a/b.jsonl", &home()),
        None
    );
    // `XFCMD list` in the Swift test, for each kind of agent.
    assert_eq!(AgentSessionScan::list_command(&home()), LIST_CLAUDE);
    assert_eq!(AgentSessionScan::list_command(&codex_home()), LIST_CODEX);
}

/// The list itself, run by this machine's shell: every log, from a folder
/// for each session (Grok) or many logs in one folder (Claude Code), with
/// names the shell must keep whole, and nothing from empty folders.
#[test]
fn the_list_run_by_the_shell_finds_every_log() {
    let dir = temp_dir::TempDir::new("xf it's a list");
    let run = |home: &AgentHome| -> Vec<AgentSession> {
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(AgentSessionScan::list_command(home))
            .output()
            .expect("a shell");
        AgentSessionScan::parse_list(&String::from_utf8_lossy(&output.stdout), home)
            .expect("a finished list")
    };
    let id = |i: usize| format!("01a0{i:04x}-0000-7000-8000-0000000{i:05x}");

    let grok = dir.path().join("grok home");
    for i in 0..40 {
        let folder = grok.join("sessions/%2Fhome%2Fdev%2Fmy app").join(id(i));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("chat_history.jsonl"), vec![b'x'; i + 1]).unwrap();
        std::fs::write(folder.join("updates.jsonl"), b"{}\n").unwrap();
    }
    // A session folder Grok has not written to yet.
    std::fs::create_dir_all(grok.join("sessions/%2Fhome%2Fdev%2Fmy app").join(id(99))).unwrap();
    let grok_home = AgentHome {
        kind: AgentKind::Grok,
        path: format!("{}/grok home", dir.text()),
        binary_installed: true,
    };
    let sessions = run(&grok_home);
    let mut found: Vec<(String, i64)> = sessions.iter().map(|s| (s.id.clone(), s.size)).collect();
    found.sort();
    assert_eq!(
        (0..40).map(|i| (id(i), i as i64 + 1)).collect::<Vec<_>>(),
        found
    );
    assert!(
        sessions
            .iter()
            .all(|s| s.cwd.as_deref() == Some("/home/dev/my app"))
    );

    let claude = dir.path().join("claude home");
    for (folder, first, count) in [
        ("-home-dev-it's", 103, 3),
        ("-home-dev-a b", 110, 2),
        ("empty", 120, 0),
    ] {
        let folder = claude.join("projects").join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        for i in first..first + count {
            std::fs::write(folder.join(format!("{}.jsonl", id(i))), b"{}\n").unwrap();
        }
        std::fs::write(folder.join("notes.txt"), b"not a log").unwrap();
    }
    let claude_home = AgentHome {
        kind: AgentKind::Claude,
        path: claude.to_str().unwrap().into(),
        binary_installed: true,
    };
    let mut paths: Vec<String> = run(&claude_home).into_iter().map(|s| s.path).collect();
    paths.sort();
    let projects = claude.join("projects");
    assert_eq!(
        vec![
            projects.join(format!("-home-dev-a b/{}.jsonl", id(110))),
            projects.join(format!("-home-dev-a b/{}.jsonl", id(111))),
            projects.join(format!("-home-dev-it's/{}.jsonl", id(103))),
            projects.join(format!("-home-dev-it's/{}.jsonl", id(104))),
            projects.join(format!("-home-dev-it's/{}.jsonl", id(105))),
        ]
        .into_iter()
        .map(|path| path.to_str().unwrap().to_string())
        .collect::<Vec<_>>(),
        paths
    );

    // A home without sessions, or without the folder, lists none and still
    // finishes.
    std::fs::create_dir_all(dir.path().join("codex home/sessions")).unwrap();
    for folder in ["codex home", "nothing here"] {
        let empty = AgentHome {
            kind: AgentKind::Codex,
            path: dir.path().join(folder).to_str().unwrap().into(),
            binary_installed: true,
        };
        assert!(run(&empty).is_empty(), "{folder}");
    }
}

#[test]
fn list_keeps_one_entry_per_session() {
    let output = [
        "xf-s 1794470000 217552 projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl",
        "xf-s 1794473600 0 projects/-home-dev/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl",
        "xf-s 1794470100 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
        "xf-s 1794473000 9100 projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
        "xf-done",
    ]
    .join("\n");
    let sessions = AgentSessionScan::parse_list(&output, &home()).expect("a listing");
    // The newest log that holds anything: an empty one left in another folder is not the session.
    assert_eq!(
        sessions.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
        vec![
            "/home/dev/.claude/projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
            "/home/dev/.claude/projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl",
        ]
    );
}

#[test]
fn codex_rollout_names_carry_the_session_id() {
    assert_eq!(
        AgentSessionScan::session_id_of_file(
            "rollout-2026-11-12T09-05-52-0199A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B.jsonl"
        )
        .as_deref(),
        Some("0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b")
    );
    assert_eq!(AgentSessionScan::session_id_of_file("history.jsonl"), None);
}

#[test]
fn details_decode_json_strings_and_cut_ones() {
    let path = "projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl";
    let output = [
        format!("xf-f {path}"),
        r#""aiTitle":"An earlier title""#.to_string(),
        r#""aiTitle":"Fix the \"deep folder\" guide""#.to_string(),
        r#""lastPrompt":"Bump the version\nand draft notes \u2014 tha"#.to_string(),
        r#""cwd": "/home/dev/code/xfiles""#.to_string(),
        r#""cwd":"/somewhere/else""#.to_string(),
        "xf-f projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl".to_string(),
        "xf-done".to_string(),
    ]
    .join("\n");
    let details = AgentSessionScan::parse_details(&output);
    assert_eq!(
        details[path].title.as_deref(),
        Some(r#"Fix the "deep folder" guide"#)
    );
    assert_eq!(
        details[path].last_prompt.as_deref(),
        Some("Bump the version\nand draft notes — tha…")
    );
    assert_eq!(details[path].cwd.as_deref(), Some("/home/dev/code/xfiles"));
    assert_eq!(
        details.get("projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl"),
        Some(&AgentSessionScanDetail::default())
    );
    // A byte-wise `cut` split the last character.
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\":\"渲染\u{FFFD}", "aiTitle").as_deref(),
        Some("渲染…")
    );
    // `XFCMD detail` in the Swift test.
    assert_eq!(
        AgentSessionScan::detail_command(
            &[path.to_string(), "it's here.jsonl".to_string()],
            AgentKind::Claude
        ),
        LOGIN.to_string()
            + r#"for f in '\''projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl'\'' '\''it'\''\'\'''\''s here.jsonl'\''; do echo "xf-f $f"; "#
            + r#"tail -c 262144 "$f" 2>/dev/null | LC_ALL=C grep -E -o '\''"aiTitle": ?"(\\.|[^"\\])*"'\'' | tail -n 1 | cut -c1-600; "#
            + r#"tail -c 262144 "$f" 2>/dev/null | LC_ALL=C grep -E -o '\''"lastPrompt": ?"(\\.|[^"\\])*"'\'' | tail -n 1 | cut -c1-600; "#
            + r#"LC_ALL=C grep -E -o -m 1 '\''"cwd": ?"(\\.|[^"\\])*"'\'' "$f" 2>/dev/null | cut -c1-1200; done; "#
            + "echo xf-done'"
    );
}

#[test]
fn display_title_prefers_title_then_first_prompt_line() {
    let mut session = AgentSession::new(
        "a",
        AgentKind::Claude,
        "/h/.claude/projects/p/a.jsonl",
        AgentSession::DISTANT_PAST,
        1,
    );
    assert_eq!(session.display_title(), None);
    session = AgentSession {
        last_prompt: Some("\n  Bump the version\nand more".into()),
        ..session
    };
    assert_eq!(session.display_title().as_deref(), Some("Bump the version"));
    session = AgentSession {
        title: Some("Release 1.9".into()),
        ..session
    };
    assert_eq!(session.display_title().as_deref(), Some("Release 1.9"));
}

#[test]
fn projects_group_by_folder_and_take_the_name_from_the_working_folder() {
    fn make(id: &str, folder: &str, time: f64, cwd: Option<&str>) -> AgentSession {
        AgentSession {
            cwd: cwd.map(Into::into),
            ..AgentSession::new(
                id,
                AgentKind::Claude,
                format!("/home/dev/.claude/projects/{folder}/{id}.jsonl"),
                time,
                1,
            )
        }
    }
    let sessions = vec![
        make(
            "c",
            "-home-dev-code-xfiles",
            300.0,
            Some("/home/dev/code/xfiles"),
        ),
        make("b", "-home-dev-notes", 200.0, None),
        make("a", "-home-dev-code-xfiles", 100.0, None),
    ];
    let projects = AgentSessionScan::projects(&sessions);
    assert_eq!(
        projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        vec!["xfiles", "home-dev-notes"]
    );
    assert_eq!(
        projects[0]
            .sessions
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["c", "a"]
    );
    assert_eq!(projects[0].cwd.as_deref(), Some("/home/dev/code/xfiles"));
    assert_eq!(projects[1].cwd, None);
}

#[test]
fn detail_candidates_cover_every_project() {
    let sessions: Vec<AgentSession> = (0..100)
        .map(|index| {
            let folder = if index < 70 {
                "busy".to_string()
            } else {
                format!("p{index}")
            };
            AgentSession::new(
                format!("s{index}"),
                AgentKind::Claude,
                format!("/h/.claude/projects/{folder}/s{index}.jsonl"),
                (1000 - index) as f64,
                1,
            )
        })
        .collect();
    let picked = AgentSessionScan::detail_candidates(&sessions, 60, 80);
    assert_eq!(picked.len(), 80);
    assert_eq!(
        picked[..60].iter().map(|s| &s.id).collect::<Vec<_>>(),
        sessions[..60].iter().map(|s| &s.id).collect::<Vec<_>>()
    );
    // Past the newest 60: one per project not seen yet, not more of "busy".
    assert!(!picked[60..].iter().any(|s| s.folder().ends_with("/busy")));
}

// Live

#[test]
fn live_match_by_id_then_by_folder_and_title() {
    let sessions = vec![
        AgentSession {
            title: Some("Hello".into()),
            cwd: Some("/home/dev/a".into()),
            ..AgentSession::new(
                "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c",
                AgentKind::Claude,
                "/h/p/x/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl",
                AgentSession::DISTANT_PAST,
                1,
            )
        },
        AgentSession {
            title: Some("Release notes".into()),
            cwd: Some("/home/dev/b".into()),
            ..AgentSession::new(
                "956f13c0-6812-4ca1-92d3-7f6c2bbeb235",
                AgentKind::Claude,
                "/h/p/y/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
                AgentSession::DISTANT_PAST,
                1,
            )
        },
    ];
    let agents = vec![
        HerdrAgent {
            agent: Some("claude".into()),
            status: HerdrAgentStatus::Working,
            session_id: Some("F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c".into()),
            ..HerdrAgent::new("w1:p1")
        },
        HerdrAgent {
            agent: Some("claude".into()),
            status: HerdrAgentStatus::Blocked,
            cwd: Some("/home/dev/b".into()),
            title: Some("Release notes".into()),
            ..HerdrAgent::new("w1:p2")
        },
        HerdrAgent {
            agent: Some("claude".into()),
            status: HerdrAgentStatus::Idle,
            cwd: Some("/home/dev/b".into()),
            title: Some("Claude Code".into()),
            ..HerdrAgent::new("w1:p3")
        },
        HerdrAgent {
            agent: Some("codex".into()),
            status: HerdrAgentStatus::Working,
            session_id: Some("zzz".into()),
            ..HerdrAgent::new("w1:p4")
        },
    ];
    let result = AgentLiveMatch::r#match(&sessions, &agents, AgentKind::Claude);
    assert_eq!(
        result
            .by_session
            .get("f52dbfce-0ad1-4d3e-8917-3f2ca95a152c")
            .map(|a| a.pane_id.as_str()),
        Some("w1:p1")
    );
    assert_eq!(
        result
            .by_session
            .get("956f13c0-6812-4ca1-92d3-7f6c2bbeb235")
            .map(|a| a.pane_id.as_str()),
        Some("w1:p2")
    );
    assert_eq!(
        result
            .unmatched
            .iter()
            .map(|a| a.pane_id.as_str())
            .collect::<Vec<_>>(),
        vec!["w1:p3"],
        "A bare folder match is a guess, so it stays unmatched"
    );
}

// Codex

#[test]
fn codex_sessions_take_their_title_from_the_first_prompt() {
    let path = "/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl";
    let output = [
        format!("xf-f {path}"),
        r###""firstPrompt":"## My request for Codex:\nFix the \"login\" test\nand keep it short""###
            .to_string(),
        r#""cwd":"/home/dev/harbor api""#.to_string(),
        "xf-done".to_string(),
    ]
    .join("\n");
    let details = AgentSessionScan::parse_details(&output);
    assert_eq!(
        details[path].first_prompt.as_deref(),
        Some("## My request for Codex:\nFix the \"login\" test\nand keep it short")
    );
    assert_eq!(details[path].cwd.as_deref(), Some("/home/dev/harbor api"));

    let listed = AgentSession::new(
        "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f",
        AgentKind::Codex,
        path,
        AgentSession::DISTANT_PAST,
        1,
    );
    let session = AgentSessionScan::apply(&details, &[listed])[0].clone();
    assert_eq!(
        session.display_title().as_deref(),
        Some("Fix the \"login\" test"),
        "The IDE's heading is not the title"
    );
    assert_eq!(session.project_key(), "/home/dev/harbor api");

    let command = AgentSessionScan::detail_command(&[path.to_string()], AgentKind::Codex);
    assert!(
        command.contains("head -n 210"),
        "Codex's first prompt is near the top, not in the tail"
    );
    assert!(!command.contains("aiTitle"));
    assert!(
        AgentSessionScan::detail_command(&[path.to_string()], AgentKind::Claude)
            .contains("aiTitle")
    );
    // `XFCMD codex detail` in the Swift test.
    assert_eq!(command, DETAIL_CODEX);
}

#[test]
fn codex_file_names_give_the_session_id() {
    assert_eq!(
        AgentSessionScan::session_id_of_file(
            "rollout-2026-11-12T16-15-30-019A7C1E-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"
        )
        .as_deref(),
        Some("019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f")
    );
    // After a revert the file carries the session's id, then the rollout's.
    assert_eq!(
        AgentSessionScan::session_id_of_file(
            "rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f_019a7c20-0000-7000-8000-000000000001.jsonl"
        )
        .as_deref(),
        Some("019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f")
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file("rollout-2026-11-12T16-15-30-notes.jsonl"),
        None
    );
}

#[test]
fn codex_index_gives_every_session_its_folder_and_name() {
    let output = [
        "==> /dev/null <==",
        "==> sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl <==",
        r#""cwd":"/home/dev/harbor""#,
        "==> sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl <==",
        r#""cwd":"/home/dev/harbor""#,
        r#""source":{"subagent""#,
        "==> sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl <==",
        r#""cwd": "/home/dev/Documents/Codex/2026-09-24/notes""#,
        r#""cwd":"/somewhere/else""#,
        "xf-names",
        r#"{"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Why does the login test fail","updated_at":"2026-09-17T02:18:20Z"}"#,
        r#"{"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Fix the login test","updated_at":"2026-09-17T02:18:26Z"}"#,
        r#"{"id":"01A0D181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"Plan the trip","updated_at":"2026-09-24T03:41:30Z"}"#,
        r#"{"id":"01a0d181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"","updated_at":"2026-09-24T03:50:00Z"}"#,
        r#"{"id":"cut short","thread_na"#,
        "xf-done",
    ]
    .join("\n");
    let index = AgentSessionScan::parse_codex_index(&output).expect("an index");
    assert_eq!(index.cwd.len(), 3);
    assert_eq!(
        index
            .cwd
            .get("sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl")
            .map(String::as_str),
        Some("/home/dev/Documents/Codex/2026-09-24/notes"),
        "The session's own folder comes first in its record"
    );
    assert_eq!(
        index.subagents,
        set(&[
            "sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl"
        ])
    );
    let mut names = IndexMap::new();
    names.insert(
        "01a0ad28-417e-7c71-a09e-5f3b2596cab6".to_string(),
        "Fix the login test".to_string(),
    );
    assert_eq!(
        index.names, names,
        "The last name wins; an empty one clears it"
    );
    assert_eq!(
        AgentSessionScan::parse_codex_index("xf-names\n"),
        None,
        "An exec that died is not an answer"
    );

    fn listed(relative: &str) -> AgentSession {
        AgentSession::new(
            AgentSessionScan::session_id_of_file(&AgentPath::last_component(relative))
                .expect("an id"),
            AgentKind::Codex,
            format!("/home/dev/.codex/{relative}"),
            AgentSession::DISTANT_PAST,
            1,
        )
    }
    let sessions = AgentSessionScan::apply_codex_index(
        &index,
        &[
            listed(
                "sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl",
            ),
            listed(
                "sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl",
            ),
            listed(
                "sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl",
            ),
        ],
        &codex_home(),
    );
    assert_eq!(
        sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![
            "01a0d181-0059-79b2-8831-7a9bc40ee9bb",
            "01a0ad28-417e-7c71-a09e-5f3b2596cab6"
        ],
        "A subagent's log is not a session of its own"
    );
    assert_eq!(
        sessions[1].display_title().as_deref(),
        Some("Fix the login test")
    );
    assert!(
        !sessions[1].needs_details(),
        "Named, with its folder: nothing to read"
    );
    assert!(
        sessions[0].needs_details(),
        "No name yet: the first prompt stands in"
    );
    assert_eq!(
        AgentSessionScan::projects(&sessions)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["notes", "harbor"]
    );

    // `XFCMD codex index` and `XFCMD codex name` in the Swift test.
    assert_eq!(
        AgentSessionScan::codex_index_command(&codex_home()),
        CODEX_INDEX
    );
    assert_eq!(
        AgentSessionScan::codex_name_command(&codex_home(), "01a0ad28-417e-7c71-a09e-5f3b2596cab6"),
        CODEX_NAME
    );
}

#[test]
fn codex_thread_in_several_files_is_one_session() {
    let output = [
        "xf-s 1790234826 183353 sessions/2026/09/24/rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl",
        "xf-s 1790150000 69454827 sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl",
        "xf-s 1790220000 18109942 sessions/2026/09/23/rollout-2026-09-23T17-10-42-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0cd88-1401-7df0-aa3c-07f2902be483.jsonl",
        "xf-s 1790200000 500 sessions/2026/09/20/rollout-2026-09-20T09-00-00-01a0c000-0000-7000-8000-000000000001.jsonl",
        "xf-done",
    ]
    .join("\n");
    let sessions = AgentSessionScan::parse_list(&output, &codex_home()).expect("a listing");
    assert_eq!(
        sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![
            "01a0b350-baec-7a11-ab4b-10ef5c8e0a2e",
            "01a0c000-0000-7000-8000-000000000001"
        ]
    );
    let thread = &sessions[0];
    assert_eq!(
        AgentPath::last_component(&thread.path),
        "rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl"
    );
    assert_eq!(
        thread
            .parts()
            .iter()
            .map(|part| kt::take(&AgentPath::last_component(part), 27).to_string())
            .collect::<Vec<_>>(),
        vec![
            "rollout-2026-09-18T15-00-07",
            "rollout-2026-09-23T17-10-42",
            "rollout-2026-09-24T15-27-06"
        ]
    );
    assert_eq!(
        thread.detail_path(),
        "/home/dev/.codex/sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl",
        "The first prompt is in the first file"
    );
    assert_eq!(thread.mtime, 1_790_234_826.0);
    assert_eq!(sessions[1].parts(), vec![sessions[1].path.clone()]);

    // Details read from the first file land on the thread.
    let details = AgentSessionScan::parse_details(&format!(
        "xf-f {}\n\"firstPrompt\":\"Find the old screens\"\nxf-done",
        thread.detail_path()
    ));
    assert_eq!(
        AgentSessionScan::apply(&details, &sessions)[0]
            .display_title()
            .as_deref(),
        Some("Find the old screens")
    );

    let find = AgentSessionScan::find_command(&codex_home(), &thread.id);
    assert!(find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl"));
    assert!(
        find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_*.jsonl"),
        "A thread opened again goes on in a new file"
    );
}

#[test]
fn codex_titles_leave_out_what_the_apps_add_above_the_request() {
    let mut session = AgentSession::new(
        "a",
        AgentKind::Codex,
        "/h/.codex/sessions/2026/09/24/a.jsonl",
        AgentSession::DISTANT_PAST,
        1,
    );
    session = AgentSession {
        first_prompt: Some(
            "\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\n"
                .to_string()
                + "Distinguish instructions in attached documents from the user's request.\n\n## My request:\n"
                + "Why does the app crash at launch?\n<image name=[Image #1] path=\"/tmp/a.png\"></image>",
        ),
        ..session
    };
    assert_eq!(
        session.display_title().as_deref(),
        Some("Why does the app crash at launch?")
    );
    session = AgentSession {
        first_prompt: Some("## Code review guidelines:\n# Review Guidelines\n\nYou are acting as a reviewer.\n## My request:\nPlease review my uncommitted changes".into()),
        ..session
    };
    assert_eq!(
        session.display_title().as_deref(),
        Some("Please review my uncommitted changes")
    );
    session = AgentSession {
        first_prompt: Some("<image name=[Image #1] path=\"/tmp/a.png\"></image>".into()),
        ..session
    };
    assert_eq!(session.display_title().as_deref(), Some("[Image #1]"));
    // Claude Code's prompts are left as they are.
    let claude = AgentSession {
        last_prompt: Some("## My request:\nkeep this heading".into()),
        ..AgentSession::new(
            "b",
            AgentKind::Claude,
            "/h/p/b.jsonl",
            AgentSession::DISTANT_PAST,
            1,
        )
    };
    assert_eq!(claude.display_title().as_deref(), Some("## My request:"));
}

#[test]
fn codex_session_without_its_folder_is_in_no_project() {
    let dated = AgentSession::new(
        "a",
        AgentKind::Codex,
        "/h/.codex/sessions/2026/09/17/a.jsonl",
        AgentSession::DISTANT_PAST,
        1,
    );
    let placed = AgentSession {
        cwd: Some("/home/dev/harbor".into()),
        ..dated.clone()
    };
    assert!(!dated.has_project());
    assert_eq!(
        AgentSessionScan::projects(&[dated, placed])
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["harbor"],
        "Not a project named after the day"
    );
}

#[test]
fn list_read_again_keeps_details_of_logs_that_did_not_change() {
    let path = "/h/.claude/projects/p/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl";
    let read = AgentSession {
        title: Some("Release notes".into()),
        cwd: Some("/home/dev/p".into()),
        details_loaded: true,
        ..AgentSession::new(
            "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c",
            AgentKind::Claude,
            path,
            100.0,
            10,
        )
    };
    let same = AgentSession::new(read.id.clone(), AgentKind::Claude, path, read.mtime, 10);
    let grown = AgentSession::new(read.id.clone(), AgentKind::Claude, path, 200.0, 20);
    let mut known = IndexMap::new();
    known.insert(path.to_string(), read.clone());
    let carried = AgentSessionScan::carry(&known, &[same])[0].clone();
    assert_eq!(carried.title.as_deref(), Some("Release notes"));
    assert!(!carried.needs_details());
    assert!(
        AgentSessionScan::carry(&known, &[grown])[0].needs_details(),
        "A log that changed is read again"
    );

    // Codex's names come from its index each time, not from an old read.
    let codex_path =
        "/h/.codex/sessions/2026/09/17/rollout-x-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl";
    let codex_read = AgentSession {
        title: Some("Old name".into()),
        first_prompt: Some("Fix it".into()),
        cwd: Some("/home/dev/p".into()),
        details_loaded: true,
        ..AgentSession::new(
            "01a0ad28-417e-7c71-a09e-5f3b2596cab6",
            AgentKind::Codex,
            codex_path,
            read.mtime,
            1,
        )
    };
    let codex_again = AgentSession::new(
        codex_read.id.clone(),
        AgentKind::Codex,
        codex_path,
        read.mtime,
        1,
    );
    let mut codex_known = IndexMap::new();
    codex_known.insert(codex_path.to_string(), codex_read);
    let codex_carried = AgentSessionScan::carry(&codex_known, &[codex_again])[0].clone();
    assert_eq!(codex_carried.title, None);
    assert_eq!(codex_carried.display_title().as_deref(), Some("Fix it"));
}

#[test]
fn details_cut_off_before_the_end_leave_the_last_log_for_later() {
    let output = [
        "xf-f /h/a.jsonl",
        r#""aiTitle":"First""#,
        "xf-f /h/b.jsonl",
        r#""aiTitle":"Sec"#,
    ]
    .join("\n");
    let details = AgentSessionScan::parse_details(&output);
    assert_eq!(details["/h/a.jsonl"].title.as_deref(), Some("First"));
    assert_eq!(details.get("/h/b.jsonl"), None, "Its lines may be missing");
}

#[test]
fn list_only_reads_files_with_plain_sh() {
    // zsh ends a script at a glob that matches nothing, as in a Codex
    // folder with no sessions yet; `sh` passes the pattern on.
    assert!(AgentSessionScan::list_command(&codex_home()).starts_with("exec /bin/sh -c "));
    assert!(AgentSessionScan::find_command(&codex_home(), "x").starts_with("exec /bin/sh -c "));
}

// Kotlin only: what Swift gets from Foundation is spelled out in the port.
// Every expected value below is what the Swift original returns for the same input.

#[test]
fn find_command_takes_only_the_safe_part_of_an_id() {
    assert_eq!(
        AgentSessionScan::find_command(&codex_home(), "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"),
        FIND_CODEX
    );
    let unsafe_command =
        AgentSessionScan::find_command(&home(), "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f; rm -rf ~");
    assert_eq!(unsafe_command, FIND_UNSAFE);
    assert!(
        unsafe_command.contains(
            " projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; else "
        ),
        "{unsafe_command}"
    );
}

#[test]
fn list_lines_from_any_server_parse_as_on_ios() {
    let first = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c";
    let second = "956f13c0-6812-4ca1-92d3-7f6c2bbeb235";
    // CRLF line ends, a fractional time, runs of spaces, and a folder with a space in its name.
    let windows = AgentSessionScan::parse_list(
        &format!(
            "xf-s 1794470000.5 10 projects/a/{first}.jsonl\r\nxf-s  1794470000  11   projects/a b/{second}.jsonl \r\nxf-done\r\n"
        ),
        &home(),
    )
    .expect("a listing");
    assert_eq!(
        windows.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![first, second]
    );
    assert_eq!(windows[0].mtime, 1_794_470_000.5);
    assert_eq!(
        windows[1].path,
        format!("/home/dev/.claude/  projects/a b/{second}.jsonl")
    );
    // Paths are joined without doubled slashes, whatever the home or the listing holds.
    let slashes = AgentSessionScan::parse_list(
        &format!("xf-s 6 1 ./p//q/{first}.jsonl\nxf-done"),
        &AgentHome {
            path: "/home/dev/.claude/".into(),
            ..home()
        },
    )
    .expect("a listing");
    assert_eq!(
        slashes[0].path,
        format!("/home/dev/.claude/./p/q/{first}.jsonl")
    );
    assert_eq!(slashes[0].folder(), "/home/dev/.claude/./p/q");
    // Not numbers: the line is skipped, not read as zero.
    assert_eq!(
        AgentSessionScan::parse_list(
            &format!(
                "xf-s abc 5 p/{first}.jsonl\nxf-s 5d 1 p/{first}.jsonl\nxf-s 7 1.0 p/{first}.jsonl\nxf-s 5 5\nxf-done"
            ),
            &home()
        ),
        Some(vec![])
    );
    // The same second: the id decides, so the order does not jump between refreshes.
    let tie = AgentSessionScan::parse_list(
        &format!("xf-s 5 5 a/{second}.jsonl\nxf-s 5 6 b/{first}.jsonl\nxf-done"),
        &home(),
    )
    .expect("a listing");
    assert_eq!(
        tie.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![first, second]
    );
}

#[test]
fn only_a_uuid_with_the_right_shape_is_a_session_id() {
    let id = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c";
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("{id}.jsonl")).as_deref(),
        Some(id)
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(id).as_deref(),
        Some(id)
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("{}.jsonl", id.to_uppercase())).as_deref(),
        Some(id)
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("agent-{id}.jsonl")),
        None
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("{id}.")),
        None
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("{}.jsonl", id.replace('-', ""))),
        None
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("g{}.jsonl", &id[1..])),
        None
    );
    assert_eq!(
        AgentSessionScan::session_id_of_file(&format!("rollout-x-{id}.j s")),
        None
    );
}

#[test]
fn a_value_cut_anywhere_still_decodes_or_is_dropped() {
    fn value(text: &str) -> Option<String> {
        AgentSessionScan::json_value(&format!("\"aiTitle\":\"{text}"), "aiTitle")
    }
    // Cut inside an escape: the broken escape goes, the text before it stays.
    assert_eq!(value(r"a\").as_deref(), Some("a…"));
    assert_eq!(value(r"a\u").as_deref(), Some("a…"));
    assert_eq!(value(r"a\u20").as_deref(), Some("a…"));
    assert_eq!(value(r"a\u201").as_deref(), Some("a…"));
    assert_eq!(value(r"a\u2014").as_deref(), Some("a—…"));
    // Half of an escaped pair is not a character.
    assert_eq!(value(r"a\ud83d").as_deref(), Some("a…"));
    assert_eq!(value(r"a\ud83d\ude00").as_deref(), Some("a\u{1F600}…"));
    // The Swift gives up here too: eight steps back do not clear a pair cut in its second half.
    assert_eq!(value(r"a\ud83d\ude"), None);
    // An emoji `cut` split leaves replacement characters behind.
    assert_eq!(
        value("emoji 👩‍💻\u{FFFD}\u{FFFD}").as_deref(),
        Some("emoji 👩‍💻…")
    );
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\":\"\"", "aiTitle").as_deref(),
        Some("")
    );
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\":\"", "aiTitle"),
        None
    );
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\":abc", "aiTitle"),
        None
    );
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\":\"abc\"", "lastPrompt"),
        None
    );
    assert_eq!(
        AgentSessionScan::json_value("\"aiTitle\": \t\"abc\"  ", "aiTitle").as_deref(),
        Some("abc")
    );
}

#[test]
fn a_long_title_is_cut_between_characters_not_inside_one() {
    fn title(text: String) -> Option<String> {
        AgentSession {
            title: Some(text),
            ..AgentSession::new(
                "a",
                AgentKind::Claude,
                "/p/a.jsonl",
                AgentSession::DISTANT_PAST,
                1,
            )
        }
        .display_title()
    }
    assert_eq!(title("a".repeat(119) + "😀b"), Some("a".repeat(119) + "😀"));
    assert_eq!(
        title("a".repeat(118) + "e\u{301}🇯🇵z"),
        Some("a".repeat(118) + "e\u{301}🇯🇵")
    );
    assert_eq!(title("x".repeat(300)), Some("x".repeat(120)));
}

#[test]
fn project_names_and_folders_follow_the_path() {
    assert_eq!(
        AgentSessionScan::project_name(Some("/home/dev/code/xfiles"), "k"),
        "xfiles"
    );
    assert_eq!(AgentSessionScan::project_name(Some("/a/b/"), "k"), "b");
    assert_eq!(AgentSessionScan::project_name(Some("/"), "k"), "/");
    assert_eq!(AgentSessionScan::project_name(Some(""), "/x/-a-b/"), "a-b");
    assert_eq!(AgentSessionScan::project_name(None, "-"), "");
    fn codex(path: &str, cwd: Option<&str>) -> AgentSession {
        AgentSession {
            cwd: cwd.map(Into::into),
            ..AgentSession::new("a", AgentKind::Codex, path, AgentSession::DISTANT_PAST, 1)
        }
    }
    assert_eq!(codex("/a//b//r.jsonl", None).folder(), "/a/b");
    assert_eq!(codex("/r.jsonl", None).folder(), "/");
    assert_eq!(codex("r.jsonl", None).folder(), "");
    assert_eq!(codex("/h/r.jsonl", Some("/w")).project_key(), "/w");
    assert_eq!(
        AgentProject {
            key: "k".into(),
            cwd: None,
            name: "k".into(),
            sessions: vec![],
        }
        .latest(),
        AgentSession::DISTANT_PAST
    );
}

// Printed by the Swift tests (`XFCMD …`); both platforms send the same bytes.
const LIST_CLAUDE: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"#;
const LIST_CODEX: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"#;
const DETAIL_CODEX: &str = r#"exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; for f in '\''/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl'\''; do echo "xf-f $f"; head -n 210 "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '\''"type":"(user_message",("client_id":"[^"]*",)?"message"|UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text"): ?"(\\.|[^"\\])*"'\'' | sed -E -e '\''s/^.*"(message|text)": ?"/"firstPrompt":"/'\'' -e '\''s/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/'\'' | cut -c1-600; LC_ALL=C grep -E -o -m 1 '\''"cwd": ?"(\\.|[^"\\])*"'\'' "$f" 2>/dev/null | cut -c1-1200; done; echo xf-done'"#;
const FIND_CODEX: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; fi; echo xf-done'"#;
const FIND_UNSAFE: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; fi; echo xf-done'"#;
const CODEX_INDEX: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; find sessions -type f -name '\''rollout-*.jsonl'\'' -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '\''^==> .* <==$|"cwd": ?"(\\.|[^"\\])*"|"source": ?\{"subagent"'\'' | cut -c1-1200; echo xf-names; tail -n 4000 session_index.jsonl 2>/dev/null | cut -c1-1000; echo xf-done'"#;
const CODEX_NAME: &str = r#"exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; echo xf-names; grep -F '\''"01a0ad28-417e-7c71-a09e-5f3b2596cab6"'\'' session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000; echo xf-done'"#;

const LOGIN: &str = r#"exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; "#;

/// RexTest's `RESOLVE`: the lines that find Rex.
const REX_RESOLVE: &str = r##"rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"##;
