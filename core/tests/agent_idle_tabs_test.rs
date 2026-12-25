// Closing the Herdr tabs XFiles opened once their agents sit idle past the
// prompt cache, and following Claude Code's own `/new` in the same tab.

#[path = "temp_dir/mod.rs"]
mod temp_dir;

use muxview_core::prelude::*;

const ESC: &str = "\u{1B}";
const NOW: i64 = 1_800_000_000;

fn rule() -> String {
    format!("{ESC}[0m{ESC}[38;2;136;136;136m") + &"─".repeat(80) + &format!("{ESC}[0m\r")
}

fn footer() -> String {
    format!(
        "  {ESC}[0m{ESC}[38;2;255;193;7m⏵⏵ auto mode on{ESC}[0m{ESC}[38;2;153;153;153m (shift+tab to cycle){ESC}[0m"
    )
}

fn screen_with(input_box: &str, footer: &[String]) -> String {
    let mut lines = vec![
        "⏺ Done.\r".to_string(),
        "\r".to_string(),
        rule(),
        input_box.to_string(),
        rule(),
    ];
    lines.extend(footer.iter().cloned());
    lines.join("\n")
}

fn screen() -> String {
    screen_with("❯ \r", &[footer()])
}

fn home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Claude,
        path: "/home/me/.claude".to_string(),
        binary_installed: true,
    }
}

/// An agent from `(pane, name, kind, status, session, focused)` with
/// defaults: an XFiles tab named after the pane, a Claude Code at rest.
fn agent(
    pane: &str,
    name: Option<&str>,
    kind: &str,
    status: HerdrAgentStatus,
    session: Option<&str>,
    focused: bool,
) -> HerdrAgent {
    let digits: String = pane.chars().filter(|&c| c.is_ascii_digit()).collect();
    HerdrAgent {
        name: Some(name.map_or_else(|| format!("xf-{digits}"), str::to_string)),
        agent: Some(kind.to_string()),
        status,
        session_id: Some(session.map_or_else(
            || {
                format!(
                    "aaaaaaaa-0000-0000-0000-00000000000{}",
                    &digits[digits.len() - 1..]
                )
            },
            str::to_string,
        )),
        session: Some("default".to_string()),
        tab_id: Some(format!("w1:t{digits}")),
        focused,
        ..HerdrAgent::new(pane)
    }
}

fn resting(pane: &str) -> HerdrAgent {
    agent(pane, None, "claude", HerdrAgentStatus::Idle, None, false)
}

/// A Herdr agent with only the fields a test names, the rest at their
/// defaults.
fn herdr(pane: &str, kind: &str, session_id: Option<&str>) -> HerdrAgent {
    HerdrAgent {
        agent: Some(kind.to_string()),
        status: HerdrAgentStatus::Idle,
        session_id: session_id.map(str::to_string),
        session: Some("default".to_string()),
        ..HerdrAgent::new(pane)
    }
}

/// A log file from `(id, born, modified, contextTokens)`.
fn file(id: &str, born: Option<i64>, modified: i64, tokens: Option<i32>) -> AgentIdleTabsLogFile {
    AgentIdleTabsLogFile {
        born,
        ..AgentIdleTabsLogFile::new(id, modified, tokens)
    }
}

/// A log from `(file, cleared)`.
fn log(file: AgentIdleTabsLogFile, cleared: Vec<AgentIdleTabsLogFile>) -> AgentIdleTabsLog {
    AgentIdleTabsLog {
        cleared,
        ..AgentIdleTabsLog::new(file)
    }
}

fn set(ids: &[&str]) -> IndexSet<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

fn logs(pairs: Vec<(&str, AgentIdleTabsLog)>) -> IndexMap<String, AgentIdleTabsLog> {
    pairs
        .into_iter()
        .map(|(id, log)| (id.to_string(), log))
        .collect()
}

#[test]
fn only_x_files_own_resting_claude_agents_are_looked_at() {
    let mine = resting("w1:p1");
    let done = agent("w1:p2", None, "claude", HerdrAgentStatus::Done, None, false);
    let agents = vec![
        mine.clone(),
        done.clone(),
        agent(
            "w1:p3",
            Some("desk"),
            "claude",
            HerdrAgentStatus::Idle,
            None,
            false,
        ),
        herdr("w1:p4", "claude", Some("x")),
        agent("w1:p5", None, "codex", HerdrAgentStatus::Idle, None, false),
        agent(
            "w1:p6",
            None,
            "claude",
            HerdrAgentStatus::Working,
            None,
            false,
        ),
        agent(
            "w1:p7",
            None,
            "claude",
            HerdrAgentStatus::Blocked,
            None,
            false,
        ),
        agent("w1:p8", None, "claude", HerdrAgentStatus::Idle, None, true),
        HerdrAgent {
            name: Some("xf-9".to_string()),
            ..herdr("w1:p9", "claude", None)
        },
    ];
    assert_eq!(
        vec![mine.clone(), done.clone()],
        AgentIdleTabs::candidates(&agents, &IndexSet::new(), AgentKind::Claude)
    );
    assert_eq!(
        vec![done.clone()],
        AgentIdleTabs::candidates(&agents, &set(&[&mine.id()]), AgentKind::Claude)
    );
    let done_session = done.session_id.clone().expect("a session");
    assert_eq!(
        vec![mine],
        AgentIdleTabs::candidates(&agents, &set(&[&done_session]), AgentKind::Claude)
    );
}

#[test]
fn logs_read_the_last_answers_context() {
    let output = [
        "banner",
        "xf-log 11111111-2222-3333-4444-555555555555 1799990000 1799996000",
        r#""input_tokens":2"#,
        r#""cache_creation_input_tokens":361"#,
        r#""cache_read_input_tokens":219483"#,
        r#""input_tokens":2"#,
        "xf-sib 22222222-2222-3333-4444-555555555555 1799996001 1799999000",
        r#""input_tokens":5"#,
        "xf-log 66666666-7777-8888-9999-000000000000 W 1799990000",
        "xf-done",
    ]
    .join("\n");
    let logs = AgentIdleTabs::parse_logs(&output, AgentKind::Claude).expect("finished");
    let big = &logs["11111111-2222-3333-4444-555555555555"];
    assert_eq!(1_799_996_000, big.file.modified);
    assert_eq!(Some(1_799_990_000), big.file.born);
    assert_eq!(Some(219_846), big.file.context_tokens);
    assert_eq!(
        vec!["22222222-2222-3333-4444-555555555555"],
        big.cleared
            .iter()
            .map(|it| it.id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(Some(5), big.cleared[0].context_tokens);
    let fresh = &logs["66666666-7777-8888-9999-000000000000"];
    assert_eq!(None, fresh.file.context_tokens, "no answer yet");
    assert_eq!(
        None, fresh.file.born,
        "BusyBox prints W for an unknown birth"
    );
    assert_eq!(
        None,
        AgentIdleTabs::parse_logs("xf-log 1111 0 1799996000\n", AgentKind::Claude),
        "cut off"
    );
}

/// A /clear Herdr was not told about.
#[test]
fn a_clear_herdr_was_not_told_about_is_followed() {
    let stopped = NOW - 2 * 3_600;
    let old = file("5a1b2c3d", Some(stopped - 9_000), stopped, Some(50_000));
    let next = file("7e5f6071", Some(stopped), NOW - 120, Some(60_000));
    let elsewhere = file("c0ffee01", Some(stopped + 1), NOW, Some(10));
    let cleared = log(old.clone(), vec![elsewhere, next.clone()]);
    assert_eq!(
        "7e5f6071",
        AgentIdleTabs::current(&cleared, &set(&["c0ffee01"]), false).id
    );
    assert!(!AgentIdleTabs::is_idle(&cleared, &set(&["c0ffee01"]), NOW));
    assert!(AgentIdleTabs::is_idle(
        &AgentIdleTabsLog::new(old.clone()),
        &IndexSet::new(),
        NOW
    ));
    let unrelated = file("9", Some(stopped + 600), NOW, Some(1));
    assert_eq!(
        "5a1b2c3d",
        AgentIdleTabs::current(&log(old.clone(), vec![unrelated]), &IndexSet::new(), false).id
    );
    let third = file("third", Some(next.modified), NOW, Some(1));
    assert_eq!(
        "third",
        AgentIdleTabs::current(
            &log(old.clone(), vec![third, next]),
            &IndexSet::new(),
            false
        )
        .id
    );
    let unknown = file("u", None, NOW, Some(1));
    assert_eq!(
        "u",
        AgentIdleTabs::current(&log(old, vec![unknown]), &IndexSet::new(), false).id
    );
}

#[test]
fn a_pane_that_moved_on_is_reported() {
    let stale = agent(
        "w1:p3",
        None,
        "claude",
        HerdrAgentStatus::Idle,
        Some("5a1b2c3d"),
        true,
    );
    let stopped = NOW - 600;
    let logs = logs(vec![(
        "5a1b2c3d",
        log(
            file("5a1b2c3d", None, stopped, Some(1)),
            vec![file("7e5f6071", Some(stopped), NOW, Some(1))],
        ),
    )]);
    let moved = AgentIdleTabs::moved(std::slice::from_ref(&stale), &logs, &set(&["5a1b2c3d"]));
    assert_eq!(
        vec!["7e5f6071"],
        moved.iter().map(|it| it.1.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(
        vec![stale.clone()],
        moved.into_iter().map(|it| it.0).collect::<Vec<_>>()
    );
    assert!(AgentIdleTabs::moved(&[stale], &logs, &set(&["5a1b2c3d", "7e5f6071"])).is_empty());
}

/// A tab started at the desk: two `/clear`s typed there without Herdr's hook
/// left Herdr naming the session before both, and the one the tab ran looked
/// as if nothing ran it.
#[test]
fn a_desk_pane_that_moved_on_is_reported_too() {
    let desk = herdr("w6:pM", "claude", Some("3abc0001"));
    let codex = herdr("w6:pX", "codex", Some("019a0000"));
    let bare = herdr("w6:pY", "claude", None);
    assert_eq!(
        vec![desk.clone()],
        AgentIdleTabs::followed(&[desk.clone(), codex, bare]),
        "every Claude Code pane with a session"
    );
    assert!(
        AgentIdleTabs::candidates(
            std::slice::from_ref(&desk),
            &IndexSet::new(),
            AgentKind::Claude
        )
        .is_empty(),
        "still never closed: not XFiles' tab"
    );

    let first = NOW - 15_000;
    let second = NOW - 1_600;
    let logs = logs(vec![(
        "3abc0001",
        log(
            file("3abc0001", Some(first - 3_600), first, Some(1)),
            vec![
                AgentIdleTabsLogFile {
                    parent: Some("cabc0002".to_string()),
                    ..file("2abc0003", Some(second), NOW, None)
                },
                AgentIdleTabsLogFile {
                    parent: Some("3abc0001".to_string()),
                    ..file("cabc0002", Some(first), second, None)
                },
            ],
        ),
    )]);
    let moved = AgentIdleTabs::moved(std::slice::from_ref(&desk), &logs, &set(&["3abc0001"]));
    assert_eq!(
        vec![desk],
        moved.iter().map(|it| it.0.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["2abc0003"],
        moved.iter().map(|it| it.1.as_str()).collect::<Vec<_>>(),
        "both steps are followed"
    );
}

#[test]
fn a_log_that_names_where_it_was_cleared_from_follows_only_that_one() {
    let old = file("old", None, NOW - 600, Some(1));
    // Another pane's /clear landed the same second: its log says where it
    // came from.
    let other = AgentIdleTabsLogFile {
        parent: Some("elsewhere".to_string()),
        ..file("other", Some(old.modified), NOW, Some(1))
    };
    let mine = AgentIdleTabsLogFile {
        parent: Some("old".to_string()),
        ..file("mine", Some(old.modified + 1), NOW, Some(1))
    };
    assert_eq!(
        "mine",
        AgentIdleTabs::current(
            &log(old.clone(), vec![other.clone(), mine]),
            &IndexSet::new(),
            true
        )
        .id
    );
    assert_eq!(
        "old",
        AgentIdleTabs::current(&log(old.clone(), vec![other]), &IndexSet::new(), true).id
    );
    // Named, it is followed even where the clocks disagree.
    let late = AgentIdleTabsLogFile {
        parent: Some("old".to_string()),
        ..file("late", Some(old.modified + 90), NOW, Some(1))
    };
    assert_eq!(
        "late",
        AgentIdleTabs::current(&log(old, vec![late]), &IndexSet::new(), true).id
    );
}

#[test]
fn a_sure_follow_takes_no_guess_from_the_change_time() {
    let old = file("old", None, NOW - 600, Some(1));
    let unknown = file("u", None, NOW, Some(1));
    let guessed = log(old, vec![unknown]);
    assert_eq!(
        "u",
        AgentIdleTabs::current(&guessed, &IndexSet::new(), false).id,
        "it only keeps a tab open"
    );
    assert_eq!(
        "old",
        AgentIdleTabs::current(&guessed, &IndexSet::new(), true).id,
        "Herdr is not told a guess"
    );
    let pane = agent(
        "w1:p1",
        None,
        "claude",
        HerdrAgentStatus::Idle,
        Some("old"),
        false,
    );
    assert!(
        AgentIdleTabs::moved(&[pane], &logs(vec![("old", guessed)]), &set(&["old"])).is_empty()
    );
}

#[test]
fn the_log_command_says_where_each_cleared_log_came_from() {
    let command = AgentIdleTabs::log_command(
        &home(),
        &["3abc0001-ab12-4cde-8f01-23456789abcd".to_string()],
        false,
    );
    assert!(
        !command.contains("tail -c 1000000"),
        "following reads no token counts"
    );
    assert!(command.contains(r#""type":"derived-from""#));
    assert!(
        AgentIdleTabs::log_command(&home(), &["a".to_string()], true).contains("tail -c 1000000")
    );

    let output = [
        "xf-log 3abc0001-ab12-4cde-8f01-23456789abcd 1799990000 1799996000",
        "xf-sib cabc0002-cd34-4ef0-9a12-3456789abcde 1799996000 1799999000 3ABC0001-AB12-4CDE-8F01-23456789ABCD",
        "xf-sib 7a7a7a7a-0000-0000-0000-000000000000 1799996000 1799999500",
        "xf-done",
    ]
    .join("\n");
    let logs = AgentIdleTabs::parse_logs(&output, AgentKind::Claude);
    let log = logs
        .as_ref()
        .and_then(|logs| logs.get("3abc0001-ab12-4cde-8f01-23456789abcd"))
        .expect("the log");
    assert_eq!(
        vec![Some("3abc0001-ab12-4cde-8f01-23456789abcd"), None],
        log.cleared
            .iter()
            .map(|it| it.parent.as_deref())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![
            "cabc0002-cd34-4ef0-9a12-3456789abcde",
            "7a7a7a7a-0000-0000-0000-000000000000"
        ],
        log.cleared
            .iter()
            .map(|it| it.id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_big_conversation_waits_longer() {
    let file = |tokens: Option<i32>| file("a", None, NOW, tokens);
    assert_eq!(
        AgentIdleTabs::IDLE_AFTER_SECONDS,
        AgentIdleTabs::idle_limit(&file(Some(40_000)))
    );
    assert_eq!(
        AgentIdleTabs::IDLE_AFTER_SECONDS,
        AgentIdleTabs::idle_limit(&file(None))
    );
    assert_eq!(
        AgentIdleTabs::BIG_IDLE_AFTER_SECONDS,
        AgentIdleTabs::idle_limit(&file(Some(120_000)))
    );
}

// Left logs and /resume

/// A `/clear` typed at the desk, then a `/resume` seven seconds later,
/// without Herdr's hook, and a process record that no longer changes. The
/// `/clear` was followed to its new log, which Claude Code left at once, and
/// the pane went on in the session it resumed: the app showed that running
/// session as a lone `/clear`.
#[test]
fn a_clear_then_a_resume_finds_the_session_by_its_title() {
    let cleared = NOW - 3_600;
    let old = AgentIdleTabsLogFile {
        left: true,
        ..file("5a1b2c3d", Some(cleared - 9_000), cleared, None)
    };
    let brief = AgentIdleTabsLogFile {
        parent: Some("5a1b2c3d".to_string()),
        left: true,
        ..file("7e5f6071", Some(cleared), cleared + 7, None)
    };
    let pane = HerdrAgent {
        title: Some("Garden plan".to_string()),
        ..herdr("w2:p5", "claude", Some("5a1b2c3d"))
    };
    let logs = logs(vec![("5a1b2c3d", log(old, vec![brief.clone()]))]);
    assert!(
        AgentIdleTabs::moved(std::slice::from_ref(&pane), &logs, &set(&["5a1b2c3d"])).is_empty(),
        "a log Claude Code left is no pane's"
    );
    let stranded = AgentIdleTabs::stranded(std::slice::from_ref(&pane), &logs, &set(&["5a1b2c3d"]));
    assert_eq!(
        vec![pane.clone()],
        stranded.iter().map(|it| it.0.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["7e5f6071"],
        stranded
            .iter()
            .map(|it| it.1.id.as_str())
            .collect::<Vec<_>>(),
        "the /clear is still followed as far as it goes"
    );

    let candidate = |id: &str, title: Option<&str>, left: bool| AgentIdleTabsResumable {
        file: AgentIdleTabsLogFile {
            left,
            ..file(id, None, NOW, None)
        },
        title: title.map(str::to_string),
    };
    let candidates = |pairs: Vec<(&str, Vec<AgentIdleTabsResumable>)>| {
        pairs
            .into_iter()
            .map(|(id, list)| (id.to_string(), list))
            .collect::<IndexMap<_, _>>()
    };
    let resumed = candidate("c0ffee01", Some("Garden plan"), false);
    let other = candidate("d00d0002", Some("Kitchen list"), false);
    assert_eq!(
        IndexMap::from([(pane.id(), "c0ffee01".to_string())]),
        AgentIdleTabs::resumed(
            &stranded,
            &candidates(vec![("7e5f6071", vec![other, resumed.clone()])]),
            &IndexSet::new()
        )
    );
    assert!(
        AgentIdleTabs::resumed(
            &stranded,
            &candidates(vec![("7e5f6071", vec![resumed.clone()])]),
            &set(&["c0ffee01"])
        )
        .is_empty(),
        "another pane runs it"
    );
    assert!(
        AgentIdleTabs::resumed(
            &stranded,
            &candidates(vec![(
                "7e5f6071",
                vec![
                    resumed.clone(),
                    candidate("e0e0e003", Some("Garden plan"), false)
                ]
            )]),
            &IndexSet::new()
        )
        .is_empty(),
        "two logs with the title: a guess"
    );
    assert!(
        AgentIdleTabs::resumed(
            &stranded,
            &candidates(vec![(
                "7e5f6071",
                vec![candidate("c0ffee01", Some("Garden plan"), true)]
            )]),
            &IndexSet::new()
        )
        .is_empty(),
        "left too"
    );
    let bare = HerdrAgent {
        title: Some("Claude Code".to_string()),
        ..pane.clone()
    };
    assert!(
        AgentIdleTabs::resumed(
            &[(bare, brief.clone())],
            &candidates(vec![("7e5f6071", vec![resumed.clone()])]),
            &IndexSet::new()
        )
        .is_empty(),
        "the title says nothing yet"
    );
    // Two panes with one title would take the same log: neither does.
    let twin = HerdrAgent {
        pane_id: "w2:p6".to_string(),
        session_id: Some("9a9a9a9a".to_string()),
        ..pane.clone()
    };
    let twin_end = AgentIdleTabsLogFile {
        left: true,
        ..file("9a9a9a9a", None, cleared, None)
    };
    let mut both = stranded.clone();
    both.push((twin, twin_end));
    assert!(
        AgentIdleTabs::resumed(
            &both,
            &candidates(vec![
                ("7e5f6071", vec![resumed.clone()]),
                ("9a9a9a9a", vec![resumed])
            ]),
            &IndexSet::new()
        )
        .is_empty()
    );

    // Herdr was told the brief log once: it is left, and nothing follows it.
    let told = HerdrAgent {
        session_id: Some("7e5f6071".to_string()),
        ..pane.clone()
    };
    let tells_brief = logs_of("7e5f6071", AgentIdleTabsLog::new(brief));
    assert!(
        AgentIdleTabs::moved(
            std::slice::from_ref(&told),
            &tells_brief,
            &set(&["7e5f6071"])
        )
        .is_empty()
    );
    assert_eq!(
        vec!["7e5f6071"],
        AgentIdleTabs::stranded(&[told], &tells_brief, &set(&["7e5f6071"]))
            .iter()
            .map(|it| it.1.id.clone())
            .collect::<Vec<_>>()
    );
    // A log the pane writes is not stranded.
    let live = file("c0ffee01", None, NOW, None);
    let running = HerdrAgent {
        title: None,
        session_id: Some("c0ffee01".to_string()),
        ..pane
    };
    assert!(
        AgentIdleTabs::stranded(
            &[running],
            &logs_of("c0ffee01", AgentIdleTabsLog::new(live)),
            &set(&["c0ffee01"])
        )
        .is_empty()
    );
}

fn logs_of(id: &str, log: AgentIdleTabsLog) -> IndexMap<String, AgentIdleTabsLog> {
    logs(vec![(id, log)])
}

#[test]
fn the_log_command_says_which_logs_claude_code_left() {
    let command = AgentIdleTabs::log_command(
        &home(),
        &["5a1b2c3d-0000-4000-8000-000000000000".to_string()],
        false,
    );
    assert!(command.contains(r#"'^{"type":"cost-state"'"#), "{command}");
    assert!(
        command.contains("tail -c 65536"),
        "only the end of a log is read"
    );
    let output = [
        "xf-log 5a1b2c3d-0000-4000-8000-000000000000 1799990000 1799996000",
        "xf-left",
        "xf-sib 7e5f6071-0000-4000-8000-000000000000 1799996000 1799996007 5a1b2c3d-0000-4000-8000-000000000000",
        "xf-left",
        "xf-sib 9b9b9b9b-0000-4000-8000-000000000000 1799996100 1799999000",
        "xf-done",
    ]
    .join("\n");
    let logs = AgentIdleTabs::parse_logs(&output, AgentKind::Claude).expect("finished");
    let log = &logs["5a1b2c3d-0000-4000-8000-000000000000"];
    assert!(log.file.left);
    assert_eq!(
        vec![true, false],
        log.cleared.iter().map(|it| it.left).collect::<Vec<_>>()
    );
    assert_eq!(
        Some("5a1b2c3d-0000-4000-8000-000000000000"),
        log.cleared[0].parent.as_deref()
    );
}

#[test]
fn resumed_logs_come_with_the_title_claude_code_shows() {
    let command = AgentIdleTabs::resume_command(
        &home(),
        &[
            "7E5F6071-0000-4000-8000-000000000000".to_string(),
            "../../etc".to_string(),
        ],
    );
    assert!(
        command.contains("projects/*/7e5f6071-0000-4000-8000-000000000000.jsonl"),
        "{command}"
    );
    assert!(command.contains(r#" -newer "$f""#));
    assert!(command.contains(&format!("tail -c {}", AgentIdleTabs::TITLE_BYTES)));
    assert!(
        !command.contains("etc"),
        "only hex digits and dashes reach the shell"
    );

    let output = [
        "xf-res 7e5f6071-0000-4000-8000-000000000000 c0ffee01-0000-4000-8000-000000000000 0 1799999000",
        r#""aiTitle":"Garden \"plan\" 花园""#,
        "xf-res 7e5f6071-0000-4000-8000-000000000000 d00d0002-0000-4000-8000-000000000000 W 1799999100",
        r#""customTitle":"Named by hand""#,
        r#""aiTitle":"Garden \"plan\" 花园""#,
        "xf-res 7e5f6071-0000-4000-8000-000000000000 e0e0e003-0000-4000-8000-000000000000 1799990000 1799999200",
        "xf-done",
    ]
    .join("\n");
    let found = AgentIdleTabs::parse_resumable(&output).expect("finished");
    let found = &found["7e5f6071-0000-4000-8000-000000000000"];
    assert_eq!(
        vec!["c0ffee01", "d00d0002", "e0e0e003"],
        found.iter().map(|it| &it.file.id[..8]).collect::<Vec<_>>()
    );
    assert_eq!(
        vec![Some("Garden \"plan\" 花园"), Some("Named by hand"), None],
        found
            .iter()
            .map(|it| it.title.as_deref())
            .collect::<Vec<_>>(),
        "a name given with /rename comes first"
    );
    assert_eq!(
        vec![true, true, false],
        found
            .iter()
            .map(|it| it.file.born.is_none())
            .collect::<Vec<_>>(),
        "BusyBox's stat keeps no birth time"
    );
    assert_eq!(
        None,
        AgentIdleTabs::parse_resumable("xf-res a b 0 1\n"),
        "cut off"
    );
}

#[test]
fn a_log_claude_code_left_never_looks_idle() {
    let left = AgentIdleTabsLogFile {
        left: true,
        ..file("a", None, NOW - 7 * 3_600, Some(1))
    };
    assert!(
        !AgentIdleTabs::is_idle(&AgentIdleTabsLog::new(left), &IndexSet::new(), NOW),
        "the pane runs something else now"
    );
    let stale = file("a", None, NOW - 7 * 3_600, Some(1));
    assert!(AgentIdleTabs::is_idle(
        &AgentIdleTabsLog::new(stale),
        &IndexSet::new(),
        NOW
    ));
}

#[test]
fn an_idle_tab_with_an_empty_box_closes() {
    let a = resting("w1:p1");
    let id = a.session_id.clone().expect("a session");
    let log =
        |ago: i64, tokens: i32| AgentIdleTabsLog::new(file(&id, None, NOW - ago, Some(tokens)));
    let closes = |log: Option<AgentIdleTabsLog>, screen: Option<String>| {
        let logs: IndexMap<String, AgentIdleTabsLog> =
            log.map(|log| (id.clone(), log)).into_iter().collect();
        let screens: IndexMap<String, String> =
            screen.map(|screen| (a.id(), screen)).into_iter().collect();
        !AgentIdleTabs::closable(
            std::slice::from_ref(&a),
            &logs,
            &screens,
            &IndexSet::new(),
            NOW,
        )
        .is_empty()
    };
    let hour_ago = || Some(log(3_700, 30_000));
    assert!(closes(hour_ago(), Some(screen())));
    assert!(
        closes(
            hour_ago(),
            Some(screen_with(
                &format!("❯ {ESC}[0m{ESC}[2mTry \"fix lint errors\"{ESC}[0m\r"),
                &[footer()]
            ))
        ),
        "a dim suggestion is no draft"
    );
    assert!(
        !closes(
            hour_ago(),
            Some(screen_with("❯ half a message\r", &[footer()]))
        ),
        "a draft keeps it"
    );
    assert!(
        !closes(
            hour_ago(),
            Some(screen_with("❯ \r", &[format!("{} · 2 shells", footer())]))
        ),
        "background shells keep it"
    );
    let workflow = |mark: &str| {
        let row = format!("  {mark}◯ {ESC}[0mrelease-notes  ▰▰▰▱▱  3/5 · 1m02s");
        screen_with("❯ \r", &[footer(), "\r".to_string(), row])
    };
    for mark in ["38;2;168;168;168", "38;2;255;107;128", "38;2;78;186;101"] {
        assert!(
            !closes(hour_ago(), Some(workflow(&format!("{ESC}[{mark}m")))),
            "a workflow keeps it, one that ended a moment ago too"
        );
    }
    // A low window has no room for the rows; the last words tell.
    let waits = screen().replace("⏺ Done.", "✻ Waiting for 1 dynamic workflow to finish");
    assert!(!closes(hour_ago(), Some(waits.clone())));
    // In a higher one the rows do, and the words stay when it was stopped.
    let high = format!("{}{waits}", "⏺ Noted.\r\n".repeat(12));
    assert!(closes(hour_ago(), Some(high)));
    // Nor for the footer.
    let lower = screen_with("❯ \r", &["\r".to_string()]);
    assert!(!closes(hour_ago(), Some(lower)));
    // Ultracode, or the session's name, in the box's edge.
    let labelled = screen().replacen(
        &"─".repeat(80),
        &format!("{} ultracode ─", "─".repeat(68)),
        1,
    );
    assert!(closes(hour_ago(), Some(labelled)));
    assert!(
        !closes(
            hour_ago(),
            Some("Select model\n❯ 1. Opus 5.5 ✔".to_string())
        ),
        "a menu keeps it"
    );
    assert!(!closes(hour_ago(), None));
    assert!(!closes(None, Some(screen())));
    assert!(
        !closes(Some(log(1_800, 30_000)), Some(screen())),
        "written half an hour ago"
    );
    assert!(
        !closes(Some(log(3_700, 150_000)), Some(screen())),
        "may hold an idle-compaction summary"
    );
    assert!(closes(Some(log(7 * 3_600, 150_000)), Some(screen())));
}

/// Claude Code's lines on its scheduled tasks, as 2.1.358 wrote them.
#[test]
fn a_task_to_come_keeps_the_tab() {
    const NOW: i64 = 1_800_000_000_000;
    let (hour, month) = (3_600_000, 2_592_000_000_i64);
    let result = |told: String| {
        format!(
            r#"{{"type":"user","message":{{"role":"user"}},"toolUseResult":{told},"cwd":"/g"}}"#
        )
    };
    let once = |id: &str, at: i64| {
        let when = r#""humanSchedule":"7 3 1 1 *","recurring":false,"durable":false"#;
        result(format!(r#"{{"id":"{id}",{when},"nextFireAt":{at}}}"#))
    };
    let hourly = |at: i64| {
        let when = r#""humanSchedule":"Every hour","recurring":true,"durable":false"#;
        result(format!(
            r#"{{"id":"b2",{when},"nextFireAt":{at}.92,"maxAgeMs":{month}}}"#
        ))
    };
    let deleted = |id: &str| result(format!(r#"{{"id":"{id}"}}"#));
    let ran = |id: &str| {
        format!(
            r#"{{"type":"system","subtype":"scheduled_task_fire","taskId":"{id}","prompt":"Dig"}}"#
        )
    };
    let all = |armed: &str| {
        format!(
            r#"{{"attachment":{{"type":"session_cron_carry","tasks":[],"otherArmed":[{armed}]}},"type":"attachment"}}"#
        )
    };
    let listed = |rows: &str| result(format!(r#"{{"jobs":[{rows}]}}"#));
    let armed = r#"{"id":"a1","cron":"7 3 1 1 *","prompt":"Dig","createdAt":1,"recurring":false}"#;
    let row = format!(
        r#"{{"id":"a1","prompt":"Dig","nextFireAt":{}}}"#,
        NOW + hour
    );
    let later = |lines: &[String]| AgentIdleTabs::runs_later(lines, NOW);

    assert!(!later(&[]));
    assert!(later(&[once("a1", NOW + hour)]));
    assert!(!later(&[once("a1", NOW - hour)]), "its time went by");
    assert!(!later(&[once("a1", NOW + hour), ran("a1")]));
    assert!(!later(&[once("a1", NOW + hour), deleted("a1")]));
    assert!(later(&[
        once("a1", NOW + hour),
        once("a2", NOW + hour),
        deleted("a1")
    ]));
    // A repeated one goes on, for a month.
    assert!(later(&[hourly(NOW - hour), ran("b2")]));
    assert!(!later(&[hourly(NOW - month - hour)]));
    // The whole list: after a `/clear`, or once one was stopped at the desk.
    assert!(later(&[all(armed)]));
    assert!(!later(&[hourly(NOW), all("")]));
    assert!(later(&[listed(&row)]));
    assert!(!later(&[hourly(NOW), listed("")]));
    // The words of an answer, or of another tool.
    let quoted = r#"{"type":"assistant","message":{"content":"\"toolUseResult\":{\"id\":\"a1\",\"recurring\":true}"}}"#;
    assert!(!later(&[
        quoted.to_string(),
        result(r#"{"id":"a1","name":"beds"}"#.into())
    ]));

    // Read on the server, by a shell.
    let dir = temp_dir::TempDir::new("muxview-scheduled");
    let projects = dir.path().join("projects/-g");
    std::fs::create_dir_all(&projects).unwrap();
    let (id, other) = (
        "abcdef12-3456-7890-abcd-ef1234567890",
        "0b8f7f1e-0000-4000-8000-000000000000",
    );
    let write = |id: &str, lines: &[String]| {
        std::fs::write(
            projects.join(format!("{id}.jsonl")),
            lines.join("\n") + "\n",
        )
        .unwrap();
    };
    write(
        id,
        &[quoted.to_string(), once("a1", NOW + hour), deleted("a3")],
    );
    write(
        other,
        &[once("a1", NOW + hour), quoted.to_string(), all("")],
    );
    let home = AgentHome {
        path: dir.path().to_str().unwrap().to_string(),
        ..home()
    };
    let command = AgentIdleTabs::scheduled_command(&home, &[id.to_uppercase(), other.into()]);
    let mut shell = std::process::Command::new("/bin/sh");
    let ran = shell.args(["-c", &command]).output().unwrap();
    let told = String::from_utf8(ran.stdout).unwrap();
    assert!(!told.contains("assistant"), "{told}");
    assert_eq!(7, told.lines().count(), "{told}");
    assert_eq!(Some(set(&[id])), AgentIdleTabs::parse_scheduled(&told, NOW));
    let cut = told.replace(AgentIdleTabs::DONE_MARKER, "");
    assert_eq!(None, AgentIdleTabs::parse_scheduled(&cut, NOW));
}

/// Every client sends the same bytes: the commands are shared.
#[test]
fn commands_match_ios() {
    let log = AgentIdleTabs::log_command(
        &home(),
        &[
            "ABCDEF12-3456-7890-abcd-ef1234567890".to_string(),
            "../../etc".to_string(),
        ],
        true,
    );
    assert!(log.contains("projects/*/abcdef12-3456-7890-abcd-ef1234567890.jsonl"));
    assert!(log.contains("tail -c 1000000"));
    assert!(!log.contains("etc"));
    let close = HerdrCLI::close_panes(&[resting("w1:p1")]);
    assert!(close.contains("xf-closed"));
    let report = HerdrCLI::new(HerdrCLI::HERDR_DEFAULT_SESSION).report_session(
        "w1:p1",
        AgentKind::Claude,
        "9d126a5c",
        Some("clear"),
    );
    assert!(
        report.contains(r"'\''--session-start-source'\'' '\''clear'\''"),
        "{report}"
    );
    assert!(
        report.contains(r#"--seq "$(date +%s)999999999""#),
        "{report}"
    );
    assert!(HerdrCLI::screen_bottoms(&[resting("w1:p1")], 24, true).contains("2>&1; echo; echo"));
    assert!(!HerdrCLI::screen_bottoms(&[resting("w1:p1")], 24, false).contains("2>&1; echo; echo"));
    let output = format!(
        "xf-screen {}\n{}\nxf-done\n",
        resting("w1:p1").id(),
        screen()
    );
    assert!(
        HerdrReply::screen_bottoms(&output)
            .get(&resting("w1:p1").id())
            .is_some()
    );
}

#[test]
fn herdr_reports_tab_and_focus() {
    let output = r#"{"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_status":"idle","focused":true,"name":"xf-1","pane_id":"w6:p2","tab_id":"w6:t2","workspace_id":"w6"}]}}"#;
    let agents = HerdrReply::agents(output).expect("agents");
    let a = agents.first().expect("an agent");
    assert_eq!(Some("w6:t2"), a.tab_id.as_deref());
    assert!(a.focused);
    assert_eq!(Some("new".to_string()), a.running("new").session_id);
}

#[test]
fn new_clear_and_reset_start_a_new_conversation() {
    for text in [
        "/new",
        "/clear",
        "/reset",
        "  /new  ",
        "/new refactor auth",
        "/clear\n",
    ] {
        assert!(ClaudeNewSession::starts(text), "{text}");
    }
    for text in ["/newer", "new", "please /new", "/compact", "/New", ""] {
        assert!(!ClaudeNewSession::starts(text), "{text}");
    }
}

#[test]
fn the_new_log_is_the_one_begun_after_the_command() {
    let old = "7f836650-9909-4dee-a65b-1b774343e714";
    let fresh = "897a2c32-779b-4327-988a-72353b198ac6";
    let earlier = "11111111-2222-3333-4444-555555555555";
    let output = [
        "xf-now 1800000100".to_string(),
        format!("xf-new 1800000098 1800000099 {fresh}.jsonl"),
        format!("xf-new 1799999000 1800000050 {earlier}.jsonl"),
        format!("xf-new 1799990000 1800000090 {old}.jsonl"),
        "xf-done".to_string(),
    ]
    .join("\n");
    assert_eq!(
        Some(fresh.to_string()),
        ClaudeNewSession::parse(&output, &set(&[old]), 3.0)
    );
    assert_eq!(
        None,
        ClaudeNewSession::parse(&output, &set(&[old, fresh]), 3.0)
    );
    assert_eq!(
        None,
        ClaudeNewSession::parse(
            &format!("xf-now 1800000100\nxf-new 1800000098 1800000099 {fresh}.jsonl\n"),
            &IndexSet::new(),
            3.0
        )
    );
    assert_eq!(
        Some(fresh.to_string()),
        ClaudeNewSession::parse(
            &format!("xf-now 1800000100\nxf-new W 1800000099 {fresh}.jsonl\nxf-done\n"),
            &IndexSet::new(),
            3.0
        )
    );
    let find =
        ClaudeNewSession::find_command("/home/me/.claude/projects/-home-me-app/7f83.jsonl", 2);
    assert!(find.contains("-home-me-app"));
    assert!(find.contains("-mmin -2"));
    assert!(find.contains("<command-name>/clear</command-name>"));
}
