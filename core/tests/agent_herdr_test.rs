//! Replies captured
//! from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).

mod rex_lines;
mod temp_dir;

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use muxview_core::prelude::*;
use temp_dir::TempDir;

const LIST_WITH_HOOK: &str = r#"{"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"blocked","cwd":"/home/dev/code/xfiles","focused":true,"foreground_cwd":"/home/dev/code/xfiles","interactive_ready":true,"name":"cc2","pane_id":"w1:p1","revision":8,"state_change_seq":8,"tab_id":"w1:t1","terminal_id":"term_660109987c5811","terminal_title":"✳ Hello.txt file creation","terminal_title_stripped":"Hello.txt file creation","workspace_id":"w1"},{"agent":"claude","agent_status":"working","cwd":"/home/dev/notes","focused":false,"pane_id":"w1:p2","revision":2,"tab_id":"w1:t2","terminal_id":"term_2","terminal_title_stripped":"Claude Code","workspace_id":"w1"}],"type":"agent_list"}}"#;

const NOT_RUNNING: &str = r#"{"id":"cli:agent:list","error":{"code":"server_not_running","message":"no herdr server is running at /home/dev/.config/herdr/sessions/xfiles/herdr.sock; run `herdr session attach xfiles` to start or attach it"}}"#;

const LOGIN: &str = r#"exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; "#;
const NEEDS_HERDR: &str = r#"command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }; "#;

/// The script after the PATH, before quoting: Herdr's sessions, then
/// herdr-core's terminals (the Herdr app's), each where it is installed. The
/// same literals pin the exact text.
const LIVE_HERDR: &str = r#"if command -v herdr >/dev/null 2>&1; then { echo default; herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'; } | awk '!seen[$0]++' | while IFS= read -r n; do echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo xf-no-herdr; fi"#;

const LIVE_CORE: &str = r#"hc=$(command -v herdr-core 2>/dev/null); hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi; if [ -z "$hc" ]; then echo xf-no-hc; elif [ -S "$hs" ]; then echo xf-core; l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo xf-core-stopped; fi"#;

/// Then Rex's terminals; `rex_lines::list_lines` pins those lines.
fn live_body() -> String {
    format!(
        "{LIVE_HERDR}; {LIVE_CORE}; {}; echo xf-done",
        rex_lines::list_lines().join("; ")
    )
}

/// The `HerdrError` a call failed with.
fn herdr_error<T: std::fmt::Debug>(result: Result<T>) -> HerdrError {
    match result {
        Err(AgentError::Herdr(error)) => error,
        other => panic!("expected a HerdrError, got {other:?}"),
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// `AgentStartOptions` with the three choices given.
fn start_options(
    mode: Option<&str>,
    effort: Option<&str>,
    model: Option<&str>,
) -> AgentStartOptions {
    AgentStartOptions {
        mode: mode.map(str::to_string),
        effort: effort.map(str::to_string),
        model: model.map(str::to_string),
        ultracode: false,
    }
}

#[test]
fn agent_list_reads_status_name_and_session() {
    let agents = HerdrReply::agents(&format!("Welcome to studio\n{LIST_WITH_HOOK}")).unwrap();
    assert_eq!(2, agents.len());
    assert_eq!("w1:p1", agents[0].pane_id);
    assert_eq!(Some("cc2"), agents[0].name.as_deref());
    assert_eq!("cc2", agents[0].target());
    assert_eq!(Some(AgentKind::Claude), agents[0].kind());
    assert_eq!(HerdrAgentStatus::Blocked, agents[0].status);
    assert_eq!(Some("/home/dev/code/xfiles"), agents[0].cwd.as_deref());
    assert_eq!(Some("Hello.txt file creation"), agents[0].title.as_deref());
    assert_eq!(
        Some("f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"),
        agents[0].session_id.as_deref()
    );
    // No integration hook: Herdr still reports the state, but no session.
    assert_eq!(None, agents[1].session_id);
    assert_eq!(None, agents[1].name);
    assert_eq!("w1:p2", agents[1].target());
    assert_eq!(HerdrAgentStatus::Working, agents[1].status);
}

/// `HerdrCLI.liveAcrossSessions` as it ran on macOS (zsh) and BusyBox sh on
/// 2026-11-13: the location's session first, even when it is not running.
#[test]
fn agents_of_every_session_are_collected_and_tagged() {
    let output = format!(
        "xf-session xfiles\n{NOT_RUNNING}\n\nxf-session default\n{LIST_WITH_HOOK}\n\nxf-session side\n{}\n\nxf-done\n",
        r#"{"id":"cli:agent:list","result":{"agents":[],"type":"agent_list"}}"#
    );
    let agents = match HerdrReply::live_across_sessions(&output) {
        Ok(AgentLiveState::Running { agents }) => agents,
        other => panic!("expected running agents, got {other:?}"),
    };
    assert_eq!(
        vec!["w1:p1", "w1:p2"],
        agents
            .iter()
            .map(|agent| agent.pane_id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![Some("default"), Some("default")],
        agents
            .iter()
            .map(|agent| agent.session.as_deref())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        "default/w1:p1",
        agents[0].id(),
        "Pane ids repeat across sessions"
    );
    assert_eq!(
        Some("xfiles"),
        agents[0].in_session("xfiles").session.as_deref()
    );
}

#[test]
fn no_session_running_and_no_herdr() {
    assert_eq!(
        AgentLiveState::NotRunning,
        HerdrReply::live_across_sessions(&format!("xf-session xfiles\n{NOT_RUNNING}\n\nxf-done\n"))
            .unwrap()
    );
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr\n").unwrap()
    );
    let cut = herdr_error(HerdrReply::live_across_sessions("xf-session xfiles\n"));
    assert_eq!(HerdrError::NO_REPLY, cut.code);
    let broken = format!(
        "xf-session xfiles\n{}\nxf-done\n",
        r#"{"id":"cli:agent:list","error":{"code":"protocol_mismatch","message":"x"}}"#
    );
    assert_eq!(
        "protocol_mismatch",
        herdr_error(HerdrReply::live_across_sessions(&broken)).code
    );
}

/// Byte for byte the command `HerdrCLI::live_across_sessions` builds.
#[test]
fn the_live_command_asks_the_locations_session_first() {
    let body = live_body().replace('\'', r"'\''");
    assert_eq!(
        format!("{LOGIN}{body}'"),
        HerdrCLI::live_across_sessions(true, true)
    );
    // A host that keeps no Herdr asks Rex alone, and one that turns Rex off
    // asks no Rex.
    let rex_only = HerdrCLI::live_across_sessions(false, true);
    assert!(
        !(rex_only.contains("herdr agent list") || rex_only.contains("herdr-core")),
        "{rex_only}"
    );
    assert!(
        rex_only.contains("echo xf-no-herdr; echo xf-no-hc; "),
        "{rex_only}"
    );
    let no_rex = HerdrCLI::live_across_sessions(true, false);
    assert!(!no_rex.contains("$rx"), "no Rex asked: {no_rex}");
    assert!(no_rex.contains("echo xf-no-rex; echo xf-done"), "{no_rex}");
}

#[test]
fn error_reply_throws_its_code() {
    let not_running_error = herdr_error(HerdrReply::agents(NOT_RUNNING));
    assert_eq!(HerdrError::SERVER_NOT_RUNNING, not_running_error.code);
    let blocked = r#"{"error":{"code":"agent_blocked","message":"agent cc2 is blocked and requires interactive input"},"id":"cli:agent:prompt"}"#;
    let blocked_error = herdr_error(HerdrReply::check(blocked));
    assert_eq!(HerdrError::AGENT_BLOCKED, blocked_error.code);
    assert_eq!(
        "agent cc2 is blocked and requires interactive input",
        blocked_error.message
    );
}

/// Code with the word "error" in it, on the screen of an agent at work, was
/// taken for Herdr's own error: the title's menu showed nothing, and no
/// dialog could be read.
#[test]
fn a_screen_that_shows_an_error_is_still_a_screen() {
    let screen = "● Read(api/replies.json)\n  {\"error\": \"no such garden\"}\n  {\"error\":{\"code\":\"x\"}}\n\n❯ \n  ? for shortcuts\n";
    assert_eq!(Ok(screen.to_string()), HerdrReply::screen(screen.into()));
    let top = "{\n  \"error\": \"no such garden\"\n}\n\n❯ \n";
    assert_eq!(Ok(top.to_string()), HerdrReply::screen(top.into()));
    assert_eq!(Ok(top.to_string()), HerdrCore::screen(top));
    // Codex's last line is its footer, whatever it says.
    let last = "› Ask Codex\n\n  gpt-5.6 high · \"error\"";
    assert_eq!(Ok(last.to_string()), HerdrReply::screen(last.into()));

    let gone = r#"{"error":{"code":"agent_not_found","message":"agent target w9:p9 not found"},"id":"cli:agent:read"}"#;
    for failed in [
        format!("{gone}\n"),
        format!("Welcome to studio\n\n{gone}\n"),
    ] {
        let error = herdr_error(HerdrReply::screen(failed));
        assert_eq!("agent_not_found", error.code);
        assert_eq!("agent target w9:p9 not found", error.message);
    }
    let missing = herdr_error(HerdrReply::screen("xf-no-herdr\n".into()));
    assert_eq!(HerdrError::NO_REPLY, missing.code);
    assert!(HerdrCore::screen(r#"{"error":{"kind":"not_found","message":"no t9"}}"#).is_err());
}

#[test]
fn missing_herdr_and_empty_output_are_no_reply() {
    for output in ["xf-no-herdr\n", "", "zsh: command not found: herdr"] {
        let error = herdr_error(HerdrReply::agents(output));
        assert_eq!(HerdrError::NO_REPLY, error.code);
    }
}

#[test]
fn create_pane_and_workspace_replies() {
    let created = r#"{"id":"cli:workspace:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/dev","focused":true,"pane_id":"w1:p1","revision":0,"tab_id":"w1:t1","terminal_id":"term_1","workspace_id":"w1"},"tab":{"agent_status":"unknown","focused":true,"label":"1","number":1,"pane_count":1,"tab_id":"w1:t1","workspace_id":"w1"},"type":"workspace_created","workspace":{"active_tab_id":"w1:t1","agent_status":"unknown","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}}}"#;
    assert_eq!("w1:p1", HerdrReply::root_pane_id(created).unwrap());
    let list = r#"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"#;
    assert_eq!(vec!["w1"], HerdrReply::workspace_ids(list).unwrap());
}

#[test]
fn start_reply_carries_the_agent() {
    let started = r#"{"id":"cli:agent:start","result":{"agent":{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"idle","cwd":"/home/dev","focused":true,"interactive_ready":true,"name":"cc3","pane_id":"w1:p2","revision":8,"tab_id":"w1:t2","terminal_id":"t","workspace_id":"w1"},"argv":["claude","--resume","f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"],"type":"agent_started"}}"#;
    let agent = HerdrReply::agent(started).unwrap();
    assert_eq!(Some("cc3"), agent.name.as_deref());
    assert_eq!(HerdrAgentStatus::Idle, agent.status);
    assert!(agent.status.accepts_prompt());
}

#[test]
fn integration_status_lines() {
    let output = [
        "pi: not installed (/home/dev/.pi/agent/extensions/herdr-agent-state.ts)",
        "claude: current (v11) (/home/dev/.claude/hooks/herdr-agent-state.sh)",
        "codex: not installed (/home/dev/.codex/herdr-agent-state.sh)",
        "grok: outdated (v1 < v3) (/home/dev/.grok/hooks/herdr-agent-state.sh)",
    ]
    .join("\n");
    assert_eq!(
        Some(HerdrIntegrationState::Current),
        HerdrReply::integration_state(&output, AgentKind::Claude)
    );
    assert_eq!(
        Some(HerdrIntegrationState::NotInstalled),
        HerdrReply::integration_state(&output, AgentKind::Codex)
    );
    assert_eq!(
        None,
        HerdrReply::integration_state("xf-no-herdr", AgentKind::Claude)
    );
}

// Commands

#[test]
fn commands_quote_what_the_person_typed() {
    let cli = HerdrCLI::new("xfiles");
    let prompt = cli.prompt("cc2", r#"Don't touch `main`; echo $HOME "ok""#);
    // The whole script is one argument of the login shell.
    assert!(prompt.starts_with("exec ${SHELL:-/bin/sh} -lc '"));
    assert!(prompt.ends_with('\''));
    assert!(prompt.contains("herdr"));
    assert!(prompt.contains("echo $HOME"));
    // A message that starts with a dash must not be read as an option.
    assert!(
        cli.prompt("cc2", "--wait for me")
            .contains(" --wait for me")
    );
}

/// Commands are held to exact text, which was also checked against real
/// servers.
#[test]
fn commands_are_the_same_text_as_on_ios() {
    let cli = HerdrCLI::new("xfiles");
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''prompt'\'' '\''cc2'\'' '\'' --wait for me'\'' 2>&1'"#].concat(),
        cli.prompt("cc2", "--wait for me")
    );
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''prompt'\'' '\''cc2'\'' '\''Don'\''\'\'''\''t touch `main`; echo $HOME "ok"'\'' 2>&1'"#].concat(),
        cli.prompt("cc2", r#"Don't touch `main`; echo $HOME "ok""#)
    );
    assert_eq!(
        [
            LOGIN,
            NEEDS_HERDR,
            r#"'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''list'\'' 2>&1'"#
        ]
        .concat(),
        cli.agent_list()
    );
    assert_eq!(
        [
            LOGIN,
            NEEDS_HERDR,
            r#"herdr --session xfiles agent list >/dev/null 2>&1 || { (trap "" HUP; exec herdr --session xfiles server </dev/null >/dev/null 2>&1) & }; "#,
            r#"i=0; while [ $i -lt 20 ]; do herdr --session xfiles agent list >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done; "#,
            r#"herdr --session xfiles agent list 2>&1'"#,
        ]
        .concat(),
        cli.start_server()
    );
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''read'\'' '\''cc2'\'' '\''--source'\'' '\''recent-unwrapped'\'' '\''--lines'\'' '\''200'\'' 2>&1'"#].concat(),
        cli.read("cc2", HerdrReadSource::RecentUnwrapped, Some(200), false)
    );
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''start'\'' '\''cc3'\'' '\''--kind'\'' '\''codex'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''--resume'\'' '\''f52dbfce-0ad1-4d3e-8917-3f2ca95a152c'\'' 2>&1'"#].concat(),
        cli.start_agent(
            "cc3",
            AgentKind::Codex,
            "w1:p2",
            &strings(&["--resume", "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"]),
            45_000
        )
    );
    assert_eq!(
        [
            LOGIN,
            NEEDS_HERDR,
            "herdr integration install claude 2>&1 && echo xf-ok'"
        ]
        .concat(),
        HerdrCLI::integration_install(AgentKind::Claude)
    );
}

/// With the pane scrolled back at the desk, `visible` is the history: the box,
/// the footer and any menu are out of it.
#[test]
fn a_pane_scrolled_back_at_the_desk_is_read_at_its_bottom() {
    let home = TempDir::new("muxview-herdr");
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a folder for herdr");
    let herdr = bin.join("herdr");
    std::fs::write(
        &herdr,
        "#!/bin/sh\ncase \"$*\" in *\"pane get w1:p1\"*) cat \"$HOME/pane\";; *) echo \"$@\";; esac\n",
    )
    .expect("herdr");
    std::fs::set_permissions(&herdr, std::fs::Permissions::from_mode(0o755)).expect("its mode");
    let mut agent = HerdrAgent::new("w1:p1");
    agent.name = Some("xf-63c7b81c19ce".to_string());
    agent.session = Some("work".to_string());
    let screen = |shell: &str, pane: &str, command: &str| {
        std::fs::write(home.path().join("pane"), pane).expect("the pane");
        let output = Command::new("/bin/sh")
            .args(["-c", command])
            .env("HOME", home.path())
            .env("SHELL", shell)
            .output()
            .expect("a shell");
        String::from_utf8(output.stdout).expect("text")
    };
    let pane = |back: i32, first: bool| {
        // Herdr writes the fields in any order.
        let offset = format!(r#""offset_from_bottom":{back}"#);
        let most = r#""max_offset_from_bottom":67"#;
        let scroll = if first {
            format!(r#"{offset},{most},"viewport_rows":40"#)
        } else {
            format!(r#""viewport_rows":40,{most},{offset}"#)
        };
        format!(
            r#"{{"id":"cli:pane:get","result":{{"pane":{{"scroll":{{{scroll}}},"revision":2}}}}}}"#
        )
    };
    let whole = HerdrCLI::new("work").read_screen(&agent, true);
    let bottoms = HerdrCLI::screen_bottoms(std::slice::from_ref(&agent), 24, false);
    let read = "--session work agent read xf-63c7b81c19ce --source";
    let shells = ["/bin/sh", "/bin/bash", "/bin/dash", "/bin/zsh"];
    for shell in shells
        .into_iter()
        .filter(|it| std::path::Path::new(it).exists())
    {
        for first in [true, false] {
            assert_eq!(
                format!("{read} visible --format ansi\n"),
                screen(shell, &pane(0, first), &whole),
                "{shell}"
            );
            assert_eq!(
                format!("{read} recent --lines 40 --format ansi\n"),
                screen(shell, &pane(30, first), &whole),
                "{shell}"
            );
        }
        // An older Herdr doesn't say.
        let silent = r#"{"id":"cli:pane:get","result":{"pane":{"revision":2}}}"#;
        assert_eq!(
            format!("{read} visible --format ansi\n"),
            screen(shell, silent, &whole),
            "{shell}"
        );
        assert_eq!(
            format!("xf-screen work/w1:p1\n{read} recent --lines 24\nxf-done\n"),
            screen(shell, &pane(1, true), &bottoms),
            "{shell}"
        );
    }
}

#[test]
fn start_options_are_claude_codes_own_flags() {
    assert_eq!(
        Vec::<String>::new(),
        AgentStartOptions::default().arguments(AgentKind::Claude, None)
    );
    assert_eq!(
        strings(&["--dangerously-skip-permissions", "--effort", "max"]),
        start_options(Some("bypassPermissions"), Some("max"), None)
            .arguments(AgentKind::Claude, None),
        "what the desk types"
    );
    assert_eq!(
        strings(&["--permission-mode", "plan", "--effort", "low"]),
        start_options(Some("plan"), Some("low"), None).arguments(AgentKind::Claude, None)
    );
    // Manual is "default" on the command line; older Claude Code knows no
    // "manual".
    assert_eq!(
        strings(&["--permission-mode", "default"]),
        start_options(Some("default"), None, None).arguments(AgentKind::Claude, None)
    );
    assert_eq!(
        strings(&["--effort", "xhigh"]),
        start_options(None, Some("xhigh"), None).arguments(AgentKind::Claude, None)
    );
    // Claude Code's modes mean nothing to Codex.
    assert_eq!(
        Vec::<String>::new(),
        start_options(Some("bypassPermissions"), None, None).arguments(AgentKind::Codex, None)
    );
    // Ultracode goes with any effort: `--effort ultracode` would set it too.
    let ultracode = |effort| AgentStartOptions {
        ultracode: true,
        ..start_options(None, effort, None)
    };
    let settings = r#"{"ultracode":true}"#;
    assert_eq!(
        strings(&["--effort", "high", "--settings", settings]),
        ultracode(Some("high")).arguments(AgentKind::Claude, None)
    );
    assert!(!ultracode(None).is_empty(AgentKind::Claude));
    let sid = "0b8f7f1e-5b1a-4a53-9f59-6a1f0d2c7e11";
    assert_eq!(
        strings(&["--settings", settings, "--resume", sid]),
        HerdrCLI::agent_arguments(AgentKind::Claude, Some(sid), &ultracode(None), None),
        "a session continued in a new process has it off"
    );
    for kind in [AgentKind::Codex, AgentKind::Grok, AgentKind::Agy] {
        assert!(ultracode(None).is_empty(kind));
        assert_eq!(Vec::<String>::new(), ultracode(None).arguments(kind, None));
    }
    // A value a newer version stored is left out, not passed on.
    let newer = start_options(Some("dontAsk"), Some("ludicrous"), None);
    assert_eq!(
        Vec::<String>::new(),
        newer.arguments(AgentKind::Claude, None)
    );
    assert!(newer.is_empty(AgentKind::Claude));
    assert!(!start_options(None, Some("max"), None).is_empty(AgentKind::Claude));
}

/// Codex CLI 0.169's own flags for its `/permissions` presets and `/model`
/// reasoning levels.
#[test]
fn codex_start_options_are_codexs_own_flags() {
    assert_eq!(
        Vec::<String>::new(),
        AgentStartOptions::default().arguments(AgentKind::Codex, None)
    );
    assert_eq!(
        strings(&[
            "--sandbox",
            "workspace-write",
            "--ask-for-approval",
            "on-request"
        ]),
        start_options(Some(AgentStartOptions::CODEX_ASK), None, None)
            .arguments(AgentKind::Codex, None)
    );
    assert_eq!(
        strings(&["--approve-for-me"]),
        start_options(Some(AgentStartOptions::CODEX_APPROVE_FOR_ME), None, None)
            .arguments(AgentKind::Codex, None)
    );
    assert_eq!(
        strings(&[
            "--sandbox",
            "danger-full-access",
            "--ask-for-approval",
            "never",
            "-c",
            "model_reasoning_effort=\"xhigh\""
        ]),
        start_options(
            Some(AgentStartOptions::CODEX_FULL_ACCESS),
            Some("xhigh"),
            None
        )
        .arguments(AgentKind::Codex, None),
        "what the desk types"
    );
    assert_eq!(
        strings(&["--sandbox", "read-only", "--ask-for-approval", "on-request"]),
        start_options(Some(AgentStartOptions::CODEX_READ_ONLY), None, None)
            .arguments(AgentKind::Codex, None)
    );
    // Codex's presets mean nothing to Claude Code.
    assert_eq!(
        Vec::<String>::new(),
        start_options(Some(AgentStartOptions::CODEX_APPROVE_FOR_ME), None, None)
            .arguments(AgentKind::Claude, None)
    );
    let sid = "01a1dc33-ad59-7902-acc6-0c75e0e56f09";
    assert_eq!(
        strings(&["resume", sid, "--approve-for-me"]),
        HerdrCLI::agent_arguments(
            AgentKind::Codex,
            Some(sid),
            &start_options(Some(AgentStartOptions::CODEX_APPROVE_FOR_ME), None, None),
            None
        )
    );
    // The command, byte for byte.
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''agent'\'' '\''start'\'' '\''xf-01a1dc33ad59'\'' '\''--kind'\'' '\''codex'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''-c'\'' '\''model_reasoning_effort="high"'\'' 2>&1'"#].concat(),
        HerdrCLI::default().start_agent(
            "xf-01a1dc33ad59",
            AgentKind::Codex,
            "w1:p2",
            &HerdrCLI::agent_arguments(
                AgentKind::Codex,
                None,
                &start_options(None, Some("high"), None),
                None
            ),
            45_000
        )
    );
}

/// The preset a Codex turn ran under, as its log's turn_context says.
#[test]
fn codex_preset_from_turn_context() {
    assert_eq!(
        Some(AgentStartOptions::CODEX_ASK),
        AgentStartOptions::codex_preset(Some("on-request"), Some("user"), Some("workspace-write"))
            .as_deref()
    );
    assert_eq!(
        Some(AgentStartOptions::CODEX_APPROVE_FOR_ME),
        AgentStartOptions::codex_preset(
            Some("on-request"),
            Some("auto_review"),
            Some("workspace-write")
        )
        .as_deref()
    );
    assert_eq!(
        Some(AgentStartOptions::CODEX_FULL_ACCESS),
        AgentStartOptions::codex_preset(Some("never"), Some("user"), Some("danger-full-access"))
            .as_deref()
    );
    assert_eq!(
        Some(AgentStartOptions::CODEX_READ_ONLY),
        AgentStartOptions::codex_preset(Some("on-request"), None, Some("read-only")).as_deref()
    );
    assert_eq!(
        None,
        AgentStartOptions::codex_preset(Some("untrusted"), Some("user"), Some("workspace-write"))
    );
    assert_eq!(None, AgentStartOptions::codex_preset(None, None, None));
}

/// Options go ahead of resume and prompt.
#[test]
fn options_go_ahead_of_resume_and_prompt() {
    let options = start_options(Some("bypassPermissions"), Some("max"), None);
    let sid = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c";
    assert_eq!(
        strings(&[
            "--dangerously-skip-permissions",
            "--effort",
            "max",
            "--resume",
            sid
        ]),
        HerdrCLI::agent_arguments(AgentKind::Claude, Some(sid), &options, None)
    );
    assert_eq!(
        strings(&["--dangerously-skip-permissions", "--effort", "max"]),
        HerdrCLI::agent_arguments(AgentKind::Claude, None, &options, None)
    );
    assert_eq!(
        strings(&["--resume", sid]),
        HerdrCLI::agent_arguments(
            AgentKind::Claude,
            Some(sid),
            &AgentStartOptions::default(),
            None
        )
    );
    assert_eq!(
        strings(&["resume", sid, "-c", "model_reasoning_effort=\"max\""]),
        HerdrCLI::agent_arguments(AgentKind::Codex, Some(sid), &options, None),
        "Claude Code's mode left out, the effort is Codex's too"
    );
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''agent'\'' '\''start'\'' '\''xf-f52dbfce0ad1'\'' '\''--kind'\'' '\''claude'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''--dangerously-skip-permissions'\'' '\''--effort'\'' '\''max'\'' '\''--resume'\'' '\''f52dbfce-0ad1-4d3e-8917-3f2ca95a152c'\'' 2>&1'"#].concat(),
        HerdrCLI::default().start_agent(
            "xf-f52dbfce0ad1",
            AgentKind::Claude,
            "w1:p2",
            &HerdrCLI::agent_arguments(AgentKind::Claude, Some(sid), &options, None),
            45_000
        )
    );
}

/// A model is a start option for that session only.
#[test]
fn model_is_a_start_option_for_that_session_only() {
    assert_eq!(
        strings(&["--model", "sonnet"]),
        start_options(None, None, Some("sonnet")).arguments(AgentKind::Claude, None)
    );
    assert_eq!(
        strings(&[
            "--dangerously-skip-permissions",
            "--model",
            "opus",
            "--effort",
            "max"
        ]),
        start_options(Some("bypassPermissions"), Some("max"), Some("opus"))
            .arguments(AgentKind::Claude, None)
    );
    assert!(!start_options(None, None, Some("haiku")).is_empty(AgentKind::Claude));
    assert_eq!(
        Vec::<String>::new(),
        start_options(None, None, Some("gpt-9")).arguments(AgentKind::Claude, None)
    );
    // Codex's models come from its list: one it lacks is left out; without
    // the list nothing can be checked.
    let codex = CodexModelCatalog {
        models: vec![CodexModel::new("gpt-6-luna", "GPT-6-Luna")],
    };
    assert_eq!(
        Vec::<String>::new(),
        start_options(None, None, Some("opus")).arguments(AgentKind::Codex, Some(&codex))
    );
    assert_eq!(
        strings(&["--model", "gpt-6-luna"]),
        start_options(None, None, Some("gpt-6-luna")).arguments(AgentKind::Codex, Some(&codex))
    );
    assert_eq!(
        strings(&["--model", "gpt-6-luna"]),
        start_options(None, None, Some("gpt-6-luna")).arguments(AgentKind::Codex, None)
    );
}

/// A new Claude session gets its id from XFiles: the report half.
#[test]
fn a_new_claude_session_gets_its_id_from_xfiles() {
    let sid = "0e32faf7-19d9-428f-9d14-75288539a16e";
    assert_eq!(
        [LOGIN, NEEDS_HERDR, r#"'\''herdr'\'' '\''pane'\'' '\''report-agent-session'\'' '\''w1:p2'\'' '\''--source'\'' '\''herdr:claude'\'' '\''--agent'\'' '\''claude'\'' '\''--agent-session-id'\'' '\''0e32faf7-19d9-428f-9d14-75288539a16e'\'' --seq "$(date +%s)999999999" 2>&1'"#].concat(),
        HerdrCLI::default().report_session("w1:p2", AgentKind::Claude, sid, None)
    );
}

/// A new Claude session gets its id from XFiles: the arguments half.
#[test]
fn a_new_claude_session_gets_its_id_as_an_argument() {
    let sid = "0e32faf7-19d9-428f-9d14-75288539a16e";
    let options = start_options(None, Some("max"), None);
    assert_eq!(
        strings(&["--effort", "max", "--session-id", sid]),
        HerdrCLI::agent_arguments(AgentKind::Claude, None, &options, Some(sid))
    );
    assert_eq!(
        strings(&["--resume", "abc"]),
        HerdrCLI::agent_arguments(
            AgentKind::Claude,
            Some("abc"),
            &AgentStartOptions::default(),
            Some(sid)
        )
    );
    assert_eq!(
        strings(&["-c", "model_reasoning_effort=\"max\""]),
        HerdrCLI::agent_arguments(AgentKind::Codex, None, &options, Some(sid))
    );
}

#[test]
fn model_ids_read_as_people_say_them() {
    assert_eq!("Opus 5.5", AgentModelName::display("claude-opus-5-5"));
    assert_eq!(
        "Sonnet 4.5",
        AgentModelName::display("claude-sonnet-4-5-20250929")
    );
    assert_eq!(
        "Sonnet 3.5",
        AgentModelName::display("claude-3-5-sonnet-20241022")
    );
    assert_eq!("Opus 4", AgentModelName::display("claude-opus-4"));
    assert_eq!(
        "Fable 5.2 (1M)",
        AgentModelName::display("claude-fable-5-2[1m]")
    );
    assert_eq!(
        "claude-mythos-preview",
        AgentModelName::display("claude-mythos-preview")
    );
    assert_eq!("gpt-5-codex", AgentModelName::display("gpt-5-codex"));
}

/// A question with a rule inside its choices keeps them all, from a real
/// Claude Code 2.1.323 screen.
#[test]
fn a_question_with_a_rule_inside_its_choices_keeps_them_all() {
    let rule = "─".repeat(73);
    let screen = [
        "⏺ Neither logo is shown in the app today, so I'm checking the other sources",
        "  for Claude Code's logo next. · summary",
        rule.as_str(),
        " ☐ Logo source",
        "",
        "│ There's no logo in ~/.claude or ~/.codex. Where should the Claude Code",
        "│ and Codex rows get their logos? (Every option keeps today's generic",
        "│ icons as the fallback.)",
        "",
        "❯ 1. Server first, then web (Recommended)",
        "     Read from the server (Codex from ChatGPT.app, Claude from",
        "     Claude.app); if missing, download and cache claude.ai's icon for",
        "     Claude. Nothing bundled. Claude Code shows its logo on any server;",
        "     Codex only on Macs with the ChatGPT app.",
        "  2. Only from the server",
        "     Use a logo only if that server has one, never go online. On this Mac",
        "     only Codex would change (via ChatGPT.app); Claude Code stays",
        "     generic, and CLI-only Linux servers likely show neither.",
        "  3. Bundle both logos",
        "     Always correct and works offline, but puts their trademarked artwork",
        "     in the app (on Android, in GPL :app-common), which you wanted to",
        "     avoid.",
        "  4. Keep generic icons",
        "     Don't change anything.",
        "  5. Type something.",
        rule.as_str(),
        "  6. Chat about this",
        "",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ]
    .join("\n");
    let dialog = AgentScreenText::dialog(&screen, 40);
    assert!(dialog.starts_with(" ☐ Logo source"), "{dialog}");
    assert!(dialog.contains("Where should the Claude Code"));
    assert!(dialog.contains("❯ 1. Server first, then web (Recommended)"));
    assert!(dialog.contains("  6. Chat about this"));
    assert!(
        !dialog.contains('─'),
        "the rule inside the list is left out"
    );
    assert!(!dialog.contains("checking the other sources"));
    assert_eq!(
        strings(&["1", "2", "3", "4", "5", "6"]),
        AgentScreenText::choice_keys(&dialog)
    );

    let cut = screen.split('\n').skip(4).collect::<Vec<_>>().join("\n");
    let partial = AgentScreenText::dialog(&cut, 40);
    assert!(partial.contains("❯ 1. Server first"), "{partial}");
    assert!(partial.ends_with("Esc to cancel"));
}

#[test]
fn session_name_is_sanitized() {
    assert!(!HerdrCLI::new("x; rm -rf ~").session.contains(';'));
    assert_eq!("default", HerdrCLI::new("").session);
    assert_eq!("default", HerdrCLI::default().session);
    // Names are cleaned the same way everywhere.
    assert_eq!("xrm-rf", HerdrCLI::new("x; rm -rf ~").session);
    assert_eq!("my-session", HerdrCLI::new("My--Session__").session);
    assert_eq!(
        format!("{}-", "a".repeat(31)),
        HerdrCLI::new(&format!("{}--b", "a".repeat(31))).session
    );
    assert_eq!(
        "日本語セッション",
        HerdrCLI::new("日本語 セッション").session
    );
    assert_eq!(HerdrCLI::new("XFiles"), HerdrCLI::new("xfiles"));
}

#[test]
fn a_failed_start_says_why_and_closes_only_an_idle_pane() {
    let idle = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p4","shell_pid":15784},"type":"pane_process_info"}}"#;
    let busy = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":12843,"foreground_processes":[{"argv":["codex"],"name":"codex","pid":12843}],"pane_id":"w1:p3","shell_pid":12826},"type":"pane_process_info"}}"#;
    assert_eq!(Some(true), HerdrReply::shell_idle(idle));
    assert_eq!(Some(false), HerdrReply::shell_idle(busy));
    assert_eq!(
        None,
        HerdrReply::shell_idle("zsh: command not found: herdr")
    );
    let screen = "sam@mac ~ % codex\nError loading configuration: approval_policy = \"untrusted\" is no longer supported; remove this setting\nsam@mac ~ %\n\n";
    assert_eq!(
        "sam@mac ~ % codex\nError loading configuration: approval_policy = \"untrusted\" is no longer supported; remove this setting",
        AgentScreenText::failure_lines(screen, 3)
    );
}

#[test]
fn a_new_codex_session_is_the_newest_log_in_its_folder() {
    let output = [
        "==> sessions/2026/11/15/rollout-2026-11-15T02-01-00-01a1db20-0000-7000-8000-00000000abcd.jsonl <==",
        "\"cwd\":\"/Users/sam/code/harbor\"",
        "==> sessions/2026/11/15/rollout-2026-11-15T02-09-07-01a1db3f-b2dd-7401-aca2-38434c37170d.jsonl <==",
        "\"cwd\":\"/Users/sam\"",
        "==> sessions/2026/11/15/rollout-2026-11-15T02-09-30-01a1db40-0000-7401-aca2-38434c37170d.jsonl <==",
        "\"cwd\":\"/Users/sam\"",
        "\"source\":{\"subagent\"",
        "==> sessions/2026/11/15/rollout-2026-11-15T02-08-00-01a1db3e-0000-7401-aca2-38434c37170d.jsonl <==",
        "\"cwd\":\"/Users/sam/\"",
        "xf-done",
    ]
    .join("\n");
    let index = AgentSessionScan::parse_codex_index(&output).unwrap();
    assert_eq!(
        Some("01a1db3f-b2dd-7401-aca2-38434c37170d"),
        AgentSessionScan::new_codex_session(&index, "/Users/sam", &IndexSet::new(), None)
            .as_deref()
    );
    assert_eq!(
        Some("01a1db3e-0000-7401-aca2-38434c37170d"),
        AgentSessionScan::new_codex_session(
            &index,
            "/Users/sam",
            &IndexSet::from(["01a1db3f-b2dd-7401-aca2-38434c37170d".to_string()]),
            None
        )
        .as_deref()
    );
    assert_eq!(
        None,
        AgentSessionScan::new_codex_session(&index, "/Users/sam/notes", &IndexSet::new(), None)
    );
}

/// Codex 0.169's approval: no rule above it, and › marks the choice.
#[test]
fn codex_approval_shows_from_its_last_line_with_its_keys() {
    let screen = [
        "  >_ OpenAI Codex (v0.169.0)",
        "     ~",
        "",
        "  To get started, describe a task or try one of these commands:",
        "",
        "  /init - create an AGENTS.md file with instructions for Codex",
        "",
        "› Run curl -sI https://example.com and tell me only the HTTP status line.",
        "",
        "• I’ll run the requested HEAD request and return only its status line.",
        "",
        "• Running curl -sI https://example.com",
        "",
        "  Would you like to run the following command?",
        "",
        "  Environment: local",
        "",
        "  Reason: May I run the requested curl HEAD request outside the sandbox to access example.com?",
        "",
        "  $ curl -sI https://example.com",
        "",
        "› 1. Yes, proceed (y)",
        "  2. Yes, and don't ask again for commands that start with `curl -sI https://example.com` (p)",
        "  3. No, and tell Codex what to do differently (esc)",
        "",
        "  Press enter to confirm or esc to cancel",
    ]
    .join("\n");
    let dialog = AgentScreenText::dialog(&screen, 40);
    assert!(
        dialog.starts_with("• Running curl -sI https://example.com"),
        "{dialog}"
    );
    assert!(!dialog.contains("OpenAI Codex"), "{dialog}");
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
}

#[test]
fn a_long_dialog_opens_at_its_question() {
    // Claude Code's overwrite question under its diff; the dashed
    // separator above the question became a blank line.
    let mut edit = strings(&["Overwrite file", "src/theme/tokens.ts"]);
    edit.extend((29..=50).map(|n| format!("{n} +  line {n}")));
    edit.extend(strings(&[
        "",
        "Do you want to overwrite tokens.ts?",
        "❯ 1. Yes",
        "  2. Yes, and switch to accept edits for this session (shift+tab)",
        "  3. No",
        "",
        "Esc to cancel · Tab to amend",
    ]));
    assert_eq!(Some(25), AgentScreenText::question_line(&edit.join("\n")));
    // AskUserQuestion: a question over two lines, a header above it.
    let ask = [
        "☐ Logo source",
        "",
        "│ Where should the rows get their logos? (Every option keeps",
        "│ today's generic icons as the fallback.)",
        "",
        "❯ 1. Server first, then web (Recommended)",
        "  2. Only from the server",
    ]
    .join("\n");
    assert_eq!(Some(2), AgentScreenText::question_line(&ask));
    // No blank line above the question: at most four lines of it.
    let tight = [
        "Edit file",
        "Sources/Map/TileCache.swift",
        "12 -  let capacity = 200 * MB",
        "12 +  let capacity = 500 * MB",
        "Do you want to make this edit to TileCache.swift?",
        "❯ 1. Yes",
    ]
    .join("\n");
    assert_eq!(Some(1), AgentScreenText::question_line(&tight));
    assert_eq!(None, AgentScreenText::question_line("Esc to interrupt"));

    // Choices without numbers: the same line, whichever is marked.
    let offer = "  Make auto mode your default?\n\n  It checks each tool call.\n\n  ❯ Yes, set it\n    No, keep manual mode\n\n  enter to confirm · esc to decline";
    assert_eq!(Some(2), AgentScreenText::question_line(offer));
    let moved = offer.replace("❯ Yes", "  Yes").replace("    No", "  ❯ No");
    assert_eq!(Some(2), AgentScreenText::question_line(&moved));
}

#[test]
fn agent_name_matches_herdr_rule() {
    let name = HerdrCLI::agent_name("F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c");
    assert_eq!("xf-f52dbfce0ad1e89173f2ca95a152c", name);
    assert!(
        Regex::new("^[a-z][a-z0-9_-]{0,31}$")
            .unwrap()
            .is_match(&name)
    );
    // Ids that differ only at the end (the demo fixture's) name different
    // agents.
    assert_ne!(
        HerdrCLI::agent_name("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"),
        HerdrCLI::agent_name("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c04")
    );
    assert_eq!("xf-abc", HerdrCLI::agent_name("abc"));
}

// Screen

/// `herdr agent read --source visible` while Claude Code asked to write a
/// file.
fn write_dialog() -> String {
    let rule = "─".repeat(71);
    let dashes = "╌".repeat(71);
    [
        " ▐▛███▛█   Claude Code v2.1.322",
        "▝▜██████▀  Haiku 5.5 · Claude Ultra",
        "",
        "❯ Create a file named hello.txt containing the word hi. Use the Write tool.",
        "",
        "⏺ Write(hello.txt)",
        "",
        rule.as_str(),
        " Create file",
        " hello.txt",
        dashes.as_str(),
        "  1 hi",
        dashes.as_str(),
        " Do you want to create hello.txt?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend",
        "",
        "",
    ]
    .join("\n")
}

#[test]
fn dialog_is_what_follows_the_last_rule() {
    let dialog = AgentScreenText::dialog(&write_dialog(), 40);
    assert!(dialog.starts_with(" Create file"));
    assert!(dialog.contains("Do you want to create hello.txt?"));
    assert!(dialog.ends_with("Esc to cancel · Tab to amend"));
    assert!(!dialog.contains("Claude Code v2.1.322"));
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
}

#[test]
fn dialog_without_numbers_offers_no_digit_keys() {
    let rule = "─".repeat(71);
    let trust = [
        rule.as_str(),
        " Accessing workspace:",
        "",
        " /home/dev/code/xfiles",
        "",
        " ❯ No, exit",
        "   Yes, I trust this folder",
        "",
        " Enter to confirm · Esc to cancel",
    ]
    .join("\n");
    let dialog = AgentScreenText::dialog(&trust, 40);
    assert!(dialog.contains("Yes, I trust this folder"));
    assert_eq!(Vec::<String>::new(), AgentScreenText::choice_keys(&dialog));
}

#[test]
fn long_dialog_keeps_its_end() {
    let lines = (1..=60)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let dialog = AgentScreenText::dialog(&lines, 10);
    assert_eq!(10, dialog.split('\n').count());
    assert!(dialog.ends_with("line 60"));
}

#[test]
fn a_pane_title_that_is_only_the_command_is_not_a_session_title() {
    fn titled(agent: &str, title: Option<&str>) -> HerdrAgent {
        HerdrAgent {
            agent: Some(agent.to_string()),
            title: title.map(str::to_string),
            ..HerdrAgent::new("w1:p1")
        }
    }
    assert_eq!(None, titled("claude", Some("claude")).session_title());
    assert_eq!(None, titled("claude", Some("Claude Code")).session_title());
    assert_eq!(None, titled("codex", Some(" Codex ")).session_title());
    assert_eq!(None, titled("claude", Some("")).session_title());
    assert_eq!(None, titled("claude", None).session_title());
    assert_eq!(
        Some("Hello.txt file creation".to_string()),
        titled("claude", Some("Hello.txt file creation")).session_title()
    );
}

/// The file-creation question as Claude Code 2.1 draws it: a dashed box
/// around the new file's text.
#[test]
fn dashed_separators_inside_a_dialog_are_left_out() {
    let dashes = "╌".repeat(119);
    let rule = "─".repeat(119);
    let screen = [
        "❯ Create a file named hello.txt",
        rule.as_str(),
        " Create file",
        " hello.txt",
        dashes.as_str(),
        "  1 hi",
        dashes.as_str(),
        " Do you want to create hello.txt?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend",
    ]
    .join("\n");
    let dialog = AgentScreenText::dialog(&screen, 40);
    assert!(!dialog.contains('╌'));
    assert!(dialog.contains("  1 hi"));
    assert!(
        dialog
            .starts_with(" Create file\n hello.txt\n\n  1 hi\n\n Do you want to create hello.txt?"),
        "{dialog}"
    );
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
}

// Text handling the core does itself, such as line ends and no-break spaces

#[test]
fn a_screen_with_windows_line_ends_and_no_break_spaces_reads_the_same() {
    // CRLF is one line break, and a terminal's no-break space is trailing
    // space too.
    assert_eq!(
        "a\nb\n\nc",
        AgentScreenText::dialog("a\r\nb\r\n\r\n\r\nc  \u{A0}\t\r\n", 40)
    );
    // A rule shorter than 20 marks is text, not the start of a dialog.
    let short = format!("{}\nshort rule above", "─".repeat(19));
    assert_eq!(short, AgentScreenText::dialog(&short, 40));
}

#[test]
fn a_question_stays_through_a_short_unknown() {
    use HerdrAgentStatus::{Blocked, Idle, Unknown};
    let memory = BlockedMemory::new();
    let looked = |connection: &str, status: HerdrAgentStatus, now: i64| {
        let agent = HerdrAgent {
            agent: Some("claude".to_string()),
            status,
            ..HerdrAgent::new("w1:p1")
        };
        memory.hold(connection, vec![agent], now)[0].status
    };
    // It was not at a question before, as far as anyone here saw.
    assert_eq!(Unknown, looked("studio", Unknown, 0));
    // The time runs from the first look that reads unknown.
    assert_eq!(Blocked, looked("studio", Blocked, 1_000));
    assert_eq!(Blocked, looked("studio", Unknown, 9_000));
    assert_eq!(Unknown, looked("annex", Unknown, 9_000), "another server");
    assert_eq!(Blocked, looked("studio", Unknown, 13_999));
    // Back at the question: the next time starts over.
    assert_eq!(Blocked, looked("studio", Blocked, 14_000));
    assert_eq!(Blocked, looked("studio", Unknown, 20_000));
    assert_eq!(Unknown, looked("studio", Unknown, 25_000));
    assert_eq!(Unknown, looked("studio", Unknown, 25_100), "for good");
    // Answered in between.
    assert_eq!(Blocked, looked("studio", Blocked, 30_000));
    assert_eq!(Idle, looked("studio", Idle, 31_000));
    assert_eq!(Unknown, looked("studio", Unknown, 32_000));
    // Its agent has left the pane.
    assert_eq!(Blocked, looked("studio", Blocked, 40_000));
    let left = memory.hold("studio", vec![HerdrAgent::new("w1:p1")], 41_000);
    assert_eq!(Unknown, left[0].status);
}
