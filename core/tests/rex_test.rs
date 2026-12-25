//! Rex (`rex` 1.0.1) as the clients read it, from what it printed on the
//! agent fixture (`install.sh --mux rex`).

mod rex_lines;

use muxview_core::prelude::*;

/// The list script's reply: the stand-in `claude` started at the desk (a
/// bash script, so Rex names only its interpreter; it reports itself), and a
/// shell in a second window, whose empty record list comes back from Lua as
/// `{}`.
const LIST: &str = r#"{"blocks":[{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"}],"rex":1}"#;
const DESK: &str = r#"{"block":{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},"rex":1}"#;
const SHELL: &str = r#"{"block":{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"},"rex":1}"#;
const GONE: &str = r#"xf-rex-error 3 Error: block target "block:01a24b68-0000-7000-8000-000000000000" not found: session scope: no open block has ID "block:01a24b68-0000-7000-8000-000000000000" "#;
const NO_SERVER: &str = r#"xf-rex-error 4 Error: no Rex server is running at /tmp/nowhere.sock, and REX_AUTOSTART=0 turns autostart off "#;
const OPEN_SCRIPT: &str = r#"local a = rex.args local layout = { block = { flavor = "com.superlogical.terminal.shell", label = a.name, options = { cwd = a.cwd, initial_input = a.input } } } local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local sessions = list.sessions or {} for _, s in ipairs(sessions) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.label == a.name and b.creator_name == "com.superlogical.terminal" and (host == nil or b.host_id == nil or b.host_id == host) then return { rex = 1, session = sid, block = b.block_id, window = b.window_id, existing = true } end end rex.call("session.detach", { session_id = sid }) end end local first = sessions[1] if first == nil then local made, cerr = rex.call("session.create", { initial_windows = { { layout = layout, window_label = a.label } } }) if cerr ~= nil then error(cerr, 0) end local w = made.initial_windows[1] return { rex = 1, session = made.session_id, block = w.block_ids[1], window = w.window_id } end local sid = first.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local made, werr = rex.call("session.new_window", { session_id = sid, layout = layout, window_label = a.label, focus = false }) if werr ~= nil then error(werr, 0) end return { rex = 1, session = sid, block = made.block_ids[1], window = made.window_id }"#;

fn obj(json: &str) -> JsonObject {
    Json::parse(json)
        .ok()
        .and_then(Json::into_object)
        .expect("a JSON object")
}

/// The `HerdrError` a call failed with.
fn herdr_error<T: std::fmt::Debug>(result: Result<T>) -> HerdrError {
    match result {
        Err(AgentError::Herdr(error)) => error,
        other => panic!("expected a HerdrError, got {other:?}"),
    }
}

/// The ids of the agents a live look found; fails unless it found some.
fn running_ids(output: &str) -> Vec<String> {
    match HerdrReply::live_across_sessions(output) {
        Ok(AgentLiveState::Running { agents }) => agents.iter().map(HerdrAgent::id).collect(),
        other => panic!("expected running agents, got {other:?}"),
    }
}

#[test]
fn agents_from_the_list() {
    let agents = Rex::agents(LIST).unwrap();
    assert_eq!(1, agents.len(), "a bare shell runs no agent");
    let desk = &agents[0];
    assert_eq!("block:01a24b68-75cb-7185-9300-966b1d10554c", desk.pane_id);
    assert_eq!("@rex/block:01a24b68-75cb-7185-9300-966b1d10554c", desk.id());
    assert!(desk.is_rex());
    assert!(!desk.is_core());
    assert!(desk.known_by_process());
    assert!(desk.screen_has_colours(), "Rex keeps colours for a reader");
    assert_eq!(Some(AgentKind::Claude), desk.kind());
    assert_eq!(HerdrAgentStatus::Idle, desk.status);
    assert_eq!(Some(576), desk.process_id);
    assert_eq!(Some("/home/xfiles/code"), desk.cwd.as_deref());
    assert_eq!(Some("shell"), desk.name.as_deref());
    assert_eq!(
        Some("window:01a24b68-75ce-75a9-be12-e47a03782a4f"),
        desk.tab_id.as_deref()
    );
    assert_eq!(None, desk.title, "an empty title says nothing");
    assert_eq!(
        None, desk.session_id,
        "Rex keeps no sessions; the process says (AgentProcessSession)"
    );

    assert!(
        Rex::agents(r#"{"blocks":{},"rex":1}"#).unwrap().is_empty(),
        "no terminals at all"
    );
    // Another `rex` is not Rex.
    herdr_error(Rex::agents("Usage: rex [-h|--help] [-v|--version]"));
    assert_eq!(
        HerdrError::SERVER_NOT_RUNNING,
        herdr_error(Rex::agents(NO_SERVER)).code
    );
}

/// The part of reading agents from the list that needs `AgentIdleTabs`.
#[test]
fn agents_from_the_list_are_no_tabs_of_ours() {
    let agents = Rex::agents(LIST).unwrap();
    assert!(!AgentIdleTabs::is_own(&agents[0]));
}

#[test]
fn which_agent_a_terminal_runs() {
    // A Claude Code is a file named for its version, started as `claude`.
    let native = obj(
        r#"{"name":"2.1.337","argv0":"claude","path":"/home/x/.local/share/claude/versions/2.1.337","pid":9}"#,
    );
    assert_eq!(Some(AgentKind::Claude), Rex::kind(None, Some(&native)));
    assert_eq!(
        Some(AgentKind::Codex),
        Rex::kind(
            None,
            Some(&obj(
                r#"{"name":"node","argv0":"node","script":"/usr/lib/node_modules/@openai/codex/bin/codex.js","pid":9}"#
            ))
        )
    );
    assert_eq!(
        Some(AgentKind::Agy),
        Rex::kind(None, Some(&obj(r#"{"name":"agy","argv0":"agy","pid":9}"#)))
    );
    assert_eq!(
        None,
        Rex::kind(None, Some(&obj(r#"{"name":"zsh","argv0":"-zsh","pid":9}"#)))
    );
    // By its own record, where Rex names only an interpreter.
    let script = obj(r#"{"name":"bash","argv0":"/bin/bash","pid":41}"#);
    assert_eq!(
        Some(AgentKind::Grok),
        Rex::kind(
            Some(&obj(
                r#"{"app":"grok","state":"working","owner":{"pid":41,"name":"bash"}}"#
            )),
            Some(&script)
        )
    );
    // A record left by an agent that quit says nothing of the shell after it.
    assert_eq!(
        None,
        Rex::kind(
            Some(&obj(
                r#"{"app":"claude-code","state":"done","owner":{"pid":40,"name":"2.1.337"}}"#
            )),
            Some(&script)
        )
    );
    assert_eq!(
        None,
        Rex::kind(
            Some(&obj(
                r#"{"app":"cargo","state":"working","owner":{"pid":41}}"#
            )),
            Some(&script)
        )
    );
    // Its state from its own record; another program's says nothing.
    assert_eq!(
        HerdrAgentStatus::Blocked,
        Rex::status(
            Some(&obj(r#"{"app":"claude-code","state":"blocked"}"#)),
            AgentKind::Claude
        )
    );
    assert_eq!(
        HerdrAgentStatus::Working,
        Rex::status(Some(&obj(r#"{"state":"working"}"#)), AgentKind::Codex),
        "a record without app is the program's own"
    );
    assert_eq!(
        HerdrAgentStatus::Unknown,
        Rex::status(
            Some(&obj(r#"{"app":"codex","state":"done"}"#)),
            AgentKind::Claude
        )
    );
    assert_eq!(
        HerdrAgentStatus::Idle,
        Rex::status(
            Some(&obj(r#"{"app":"claude-code","state":"error"}"#)),
            AgentKind::Claude
        )
    );
    assert_eq!(
        HerdrAgentStatus::Unknown,
        Rex::status(None, AgentKind::Claude)
    );
    // A worker's record is not the program's own.
    let records =
        Json::parse(r#"{"records":[{"id":"build","state":"blocked"},{"state":"idle"}]}"#).unwrap();
    assert_eq!(
        Some(&Json::String("idle".to_string())),
        Rex::root_record(Some(&records)).and_then(|record| record.get("state"))
    );
    let none = Json::parse(r#"{"records":{}}"#).unwrap();
    assert_eq!(None, Rex::root_record(Some(&none)));
}

/// As herdr-core does, by the program's own record.
#[test]
fn a_blocked_agent_may_name_its_question() {
    let names = |records: &str| {
        let reply =
            format!(r#"{{"rex":1,"block":{{"block":"b1","status":{{"records":[{records}]}}}}}}"#);
        TerminalRuntime::Rex.names_question(&reply)
    };
    let asked = r#""state":"blocked","kind":"permission","msg":"approve Bash: rm -rf build""#;
    assert!(names(&format!(r#"{{"app":"claude-code",{asked}}}"#)));
    assert!(!names(
        r#"{"app":"claude-code","state":"blocked","msg":"dialog open"}"#
    ));
    // A worker's.
    assert!(!names(&format!(
        r#"{{"id":"build",{asked}}},{{"state":"working"}}"#
    )));
    assert!(!TerminalRuntime::Rex.names_question(DESK));
    assert!(!TerminalRuntime::Rex.names_question(GONE));
}

#[test]
fn terminal_states() {
    let shell = Rex::terminal_state(SHELL).unwrap();
    assert!(shell.shell_only);
    assert!(!shell.finished);
    assert!(!Rex::terminal_state(DESK).unwrap().shell_only);
    assert!(Rex::agent(DESK).unwrap().is_some());
    assert!(Rex::agent(SHELL).unwrap().is_none());
    let gone = Rex::terminal_state(GONE);
    assert!(
        gone.is_some(),
        "its program ended and took the terminal along"
    );
    assert!(gone.unwrap().finished);
    let error = herdr_error(Rex::agent(GONE));
    assert_eq!(HerdrError::AGENT_GONE, error.code);
    assert!(
        error.message.starts_with("block target"),
        "the CLI's own words, without its prefix"
    );
    assert_eq!(None, Rex::terminal_state("garbage"));
}

#[test]
fn replies() {
    let blocked = herdr_error(Rex::check(
        r#"{"error":{"kind":"blocked","message":"The agent is waiting at a dialog"}}"#,
    ));
    assert_eq!(HerdrError::AGENT_BLOCKED, blocked.code);
    let missing = herdr_error(Rex::check("xf-no-rex"));
    assert_eq!(HerdrError::NO_REPLY, missing.code);
    assert_eq!("Rex is not installed", missing.message);
    // A paste that went in, then an Enter that did not.
    let enter = herdr_error(Rex::check(&format!(
        "{}\nxf-rex-error 1 Error: boom ",
        r#"{"ok":true,"rex":1}"#
    )));
    assert_eq!("boom", enter.message);
    Rex::check(r#"{"ok":true,"rex":1}"#).unwrap();
    let opened = Rex::json_object(
        r#"{"block":"block:1","existing":true,"rex":1,"session":"session:1","window":"window:1"}"#,
    )
    .unwrap();
    assert_eq!(Some(&Json::Bool(true)), opened.get("existing"));
}

/// One look at the server: Herdr's sessions, core's terminals and Rex's; not
/// installed only where none of them is.
#[test]
fn live_state_with_rex() {
    let tui = r#"{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w1:p1","agent":"codex","agent_status":"working","cwd":"/home/xfiles/code"}]}}"#;
    let all = [
        "xf-session default",
        tui,
        "",
        "xf-no-hc",
        "xf-rex",
        LIST,
        "xf-done",
    ]
    .join("\n");
    assert_eq!(
        vec![
            "default/w1:p1",
            "@rex/block:01a24b68-75cb-7185-9300-966b1d10554c"
        ],
        running_ids(&all)
    );

    let rex_only = ["xf-no-herdr", "xf-no-hc", "xf-rex", LIST, "xf-done"].join("\n");
    assert_eq!(
        vec!["@rex/block:01a24b68-75cb-7185-9300-966b1d10554c"],
        running_ids(&rex_only)
    );
    assert_eq!(
        AgentLiveState::NotRunning,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-no-hc\nxf-rex-stopped\nxf-done").unwrap()
    );
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-no-hc\nxf-no-rex\nxf-done").unwrap()
    );
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-no-hc\nxf-done").unwrap(),
        "a script that asked no Rex"
    );
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions(
            "xf-no-herdr\nxf-no-hc\nxf-rex\nxf-rex-error 1 Error: boom \nxf-done"
        )
        .unwrap(),
        "a reply that is not Rex's counts as no Rex"
    );
    assert_eq!(
        AgentLiveState::NotRunning,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-core-stopped\nxf-no-rex\nxf-done")
            .unwrap()
    );
}

const VT: &str = "\u{1B}[0m\u{1B}[2mTry it\u{1B}[0m\r\n\u{1B}[7m \u{1B}[0m\r\n";

#[test]
fn screens() {
    assert_eq!(
        "\u{1B}[0m\u{1B}[2mTry it\u{1B}[0m\n\u{1B}[7m \u{1B}[0m\n",
        Rex::screen(VT, true).unwrap(),
        "Rex's CR LF lines, as Herdr's"
    );
    assert_eq!(
        HerdrError::AGENT_GONE,
        herdr_error(Rex::screen(&format!("{GONE}\n"), true)).code
    );
    herdr_error(Rex::screen("xf-no-rex\n", true));
    assert_eq!("$ \n", Rex::screen("$ \n", true).unwrap());
}

/// The part of reading screens that needs `ClaudeInputBox::plain_text`.
#[test]
fn screens_as_plain_text() {
    assert_eq!("Try it\n\n", Rex::screen(VT, false).unwrap());
}

/// Claude Code 2.1.358 leaves the cells between its words as they are, and
/// Rex moves the cursor over those.
#[test]
fn skipped_cells_read_as_spaces() {
    let rule = "─".repeat(40);
    let vt = [
        "\u{1B}[0m\u{1B}[38;2;255;255;255m●\u{1B}[1C\u{1B}[0mWater\u{1B}[1Cthe\u{1B}[Cbeans",
        "",
        &format!(
            "\u{1B}[0m\u{1B}[38;2;136;136;136m{rule}\u{1B}[0m \u{1B}[38;2;175;135;255multracode\u{1B}[1C\u{1B}[38;2;136;136;136m─"
        ),
        "❯ dig\u{1B}[1Ca\u{1B}[1Cbed",
        &format!("\u{1B}[38;2;136;136;136m{rule}{}", "─".repeat(13)),
        "\u{1B}[2C\u{1B}[0m\u{1B}[38;2;255;107;128m⏵⏵ bypass permissions on",
        "",
        "\u{1B}[2C◯\u{1B}[1Cbeans\u{1B}[2C▰▰▱▱\u{1B}[2C1/2",
    ]
    .join("\r\n");
    let shown = Rex::screen(&vt, false).unwrap();
    assert!(shown.starts_with("● Water the beans\n"), "{shown}");
    assert!(shown.contains(" ultracode ─\n"), "{shown}");
    let drawn = Rex::screen(&vt, true).unwrap();
    assert_eq!(shown, ClaudeInputBox::plain_text(&drawn));
    let input = ClaudeInputBox::parse(&drawn).expect("the box");
    assert_eq!("dig a bed", input.text);
    assert_eq!(Some(true), ClaudeScreens::ultracode(&drawn));
    let work = ClaudeScreens::background(&drawn).expect("the box");
    assert_eq!("beans", work.workflows[0].name);
}

#[test]
fn commands() {
    let block = "block:01a24b68-75cb-7185-9300-966b1d10554c";
    let quoted = r"'\''block:01a24b68-75cb-7185-9300-966b1d10554c'\''";
    let get = Rex::get(block);
    assert!(
        get.contains(&format!("xf_rex do -s {quoted} -b {quoted} -e ")),
        "{get}"
    );
    assert!(
        get.contains(r#"[ -n "$rx" ] || { echo xf-no-rex; exit 0; }"#),
        "{get}"
    );

    let read = Rex::read(block, None);
    assert!(
        read.contains(&format!("block call -b {quoted} size")),
        "{read}"
    );
    assert!(
        read.contains(&format!(
            r#"capture -b {quoted} --format vt </dev/null 2>/dev/null | tail -n "${{n:-40}}""#
        )),
        "{read}"
    );
    let recent = Rex::read(block, Some(400));
    assert!(
        recent.contains("--unwrap") && recent.contains("+ 400"),
        "{recent}"
    );

    let send = Rex::send(block, "it's \"done\"\nnext");
    assert!(
        send.contains(r#"--args '\''{"text":"it'\''\'\'''\''s \"done\"\nnext"}'\''"#),
        "{send}"
    );
    assert!(
        send.contains(&format!("sleep 0.3; xf_rex send-key -b {quoted} enter")),
        "{send}"
    );
    assert!(
        send.contains(r#"case $xp in *'\''"error"'\''*) ;;"#),
        "no Enter after a refused paste: {send}"
    );

    let keys = Rex::keys(
        block,
        &["esc".to_string(), "shift+tab".to_string(), "1".to_string()],
    );
    assert!(
        keys.contains(&format!(
            r"xf_rex send-key -b {quoted} '\''esc'\'' '\''shift+tab'\'' '\''1'\''"
        )),
        "{keys}"
    );

    let open = Rex::open(
        "xf-abc",
        "code",
        "/home/xfiles/code",
        "claude '--resume' 'abc'\r",
    );
    assert!(
        open.contains("\"name\":\"xf-abc\"") && open.contains("\"label\":\"code\""),
        "{open}"
    );
    assert!(
        !open.contains("\"session\":"),
        "no session of its own: the person's first one: {open}"
    );
    assert!(
        open.contains("local first = sessions[1]")
            && open.contains("rex.call(\"session.create\", { initial_windows"),
        "{open}"
    );
    assert!(
        open.contains("window_label = a.label, focus = false"),
        "the desk keeps its window: {open}"
    );
    assert_eq!(OPEN_SCRIPT, Rex::OPEN_SCRIPT, "the same script as Swift's");
    let input = concat!(
        "\"input\":\"",
        r"claude '\''\'\'''\''--resume'\''\'\'''\'' '\''\'\'''\''abc'\''\'\'''\''\r",
        "\""
    );
    assert!(open.contains(input), "{open}");
    assert!(
        !open.contains(r#"REX_AUTOSTART=0 "$rx" do"#),
        "a start may start Rex's server, where `rex` would"
    );

    let agent = HerdrAgent {
        agent: Some("claude".to_string()),
        session: Some(Rex::SESSION.to_string()),
        ..HerdrAgent::new(block)
    };
    let pane = HerdrAgent {
        agent: Some("claude".to_string()),
        session: Some("default".to_string()),
        ..HerdrAgent::new("w1:p1")
    };
    let closing = HerdrCLI::close_panes(std::slice::from_ref(&agent));
    let close_line = format!(
        r#"[ -n "$rx" ] && xf_rex block close {quoted} >/dev/null && echo '\''xf-closed @rex/block:01a24b68-75cb-7185-9300-966b1d10554c'\''"#
    );
    assert!(closing.contains(&close_line), "{closing}");
    assert!(
        !closing.contains("command -v herdr >"),
        "no Herdr needed: {closing}"
    );
    let bottoms = HerdrCLI::screen_bottoms(&[agent.clone(), pane], 24, true);
    assert!(
        bottoms.contains(&format!(
            r"capture -b {quoted} --format vt </dev/null 2>/dev/null | tail -n 24 | tr -d '\''\r'\''"
        )),
        "{bottoms}"
    );
    assert!(bottoms.contains("w1:p1"), "{bottoms}");
    assert!(
        HerdrReply::screen_bottoms(&format!("xf-screen {}\n❯ \nxf-done", agent.id()))
            .contains_key(&agent.id())
    );
}

/// The lines of the live command that ask Rex, byte for byte as the clients
/// build them.
#[test]
fn list_lines() {
    assert_eq!(rex_lines::list_lines(), Rex::list_lines());
    assert!(
        !rex_lines::RESOLVE.contains('\''),
        "XFiles' terminal check is one single-quoted argument"
    );
}

#[test]
fn the_probe_finds_rex() {
    let found =
        AgentProbe::parse_server("xf-agent claude /home/x/.claude\nxf-rex\nxf-done").unwrap();
    assert!(found.rex);
    assert_eq!(
        vec![AgentKind::Claude],
        found.homes.iter().map(|home| home.kind).collect::<Vec<_>>()
    );
    assert_eq!(
        Some(false),
        AgentProbe::parse_server("xf-agent claude /home/x/.claude\nxf-done")
            .map(|server| server.rex)
    );
    assert_eq!(
        None,
        AgentProbe::parse_server("xf-rex"),
        "a cut-off check says nothing"
    );
    assert!(AgentProbe::command().contains("echo xf-rex"));
}
