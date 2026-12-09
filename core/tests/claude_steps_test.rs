//! Port of ClaudeStepsTest.kt, itself a port of
//! `apple/Tests/ClaudeStepsTests.swift`: the steps Claude Code draws as under
//! way over its working line, read off a screen with its colours, as the
//! Feishu bridge reads them (feishu-bridge/src/screens/claude_screens.rs,
//! whose cases these are), and told from calls the log already holds with
//! their result.

use indexmap::IndexSet;
use muxview_core::*;

// Claude Code 2.1.333's colours, as `herdr agent read --source visible
// --format ansi` printed them on 2026-12-01 (its dark theme).
const GREY: &str = "\u{1B}[0m\u{1B}[38;2;153;153;153m";
const WHITE: &str = "\u{1B}[0m\u{1B}[38;2;255;255;255m";
const GREEN: &str = "\u{1B}[0m\u{1B}[38;2;78;186;101m";
const ORANGE: &str = "\u{1B}[0m\u{1B}[38;2;215;119;87m";
const RESET: &str = "\u{1B}[0m";
const BOLD: &str = "\u{1B}[1m";

fn step(title: &str, under: &[&str]) -> ClaudeScreensStep {
    ClaudeScreensStep {
        title: title.to_string(),
        under: under.iter().map(|line| line.to_string()).collect(),
    }
}

/// A turn under way: what the screen shows over the working line, then the
/// line, the box (60 columns) and the footer.
fn working(over: &[String]) -> String {
    let rule = "─".repeat(60);
    let mut lines = vec![
        format!("{WHITE}● {RESET}The shots are missing; fetching them."),
        String::new(),
    ];
    lines.extend(over.iter().cloned());
    lines.extend([
        String::new(),
        format!("{ORANGE}✽{RESET} {ORANGE}Processing… {RESET}{GREY}(2m 5s · ↓ 9.2k tokens){RESET}"),
        String::new(),
        format!("{GREY}{rule}{RESET}"),
        "❯\u{A0}".to_string(),
        format!("{GREY}{rule}{RESET}"),
        "  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt".to_string(),
    ]);
    lines.join("\r\n")
}

fn download(mark: &str) -> Vec<String> {
    vec![
        format!("{GREY}{mark}{RESET}Downloading four screenshots · 6s"),
        format!("{GREY}  ⎿  $ curl -sO https://example.com/a.png (7s){RESET}"),
        format!("{GREY}     (ctrl+b to run in background){RESET}"),
    ]
}

fn downloading() -> ClaudeScreensStep {
    step(
        "Downloading four screenshots · 6s",
        &[
            "⎿ $ curl -sO https://example.com/a.png (7s)",
            "(ctrl+b to run in background)",
        ],
    )
}

fn fetch() -> Vec<String> {
    vec![
        format!("{GREY}● {RESET}{BOLD}Fetch{RESET}(https://example.com/guide/headings)"),
        format!("{GREY}  ⎿ \u{A0}Fetching…{RESET}"),
    ]
}

fn fetching() -> ClaudeScreensStep {
    step(
        "Fetch(https://example.com/guide/headings)",
        &["⎿ Fetching…"],
    )
}

fn plus(parts: &[&[String]]) -> Vec<String> {
    parts.iter().flat_map(|part| part.iter().cloned()).collect()
}

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

#[test]
fn the_step_under_way_comes_off_the_screen() {
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::steps(&working(&download("● ")))
    );
    // The dot blinks: grey spaces stand where it was.
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::steps(&working(&download("  ")))
    );
    // On macOS the dot is `⏺` (Claude Code 2.1.340), in both blinks.
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::steps(&working(&download(&format!("⏺{RESET} "))))
    );
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::steps(&working(&download(&format!(" {RESET} "))))
    );
    // The working line the same screen has is read as before, with the
    // step over it; the plain reading's guess under the nearest call gives way.
    let activity = ClaudeScreens::activity_from_ansi(&working(&download("● "))).unwrap();
    assert_eq!("✽ Processing… (2m 5s · ↓ 9.2k tokens)", activity.line(0));
    assert_eq!(vec![downloading()], activity.steps);
    assert_eq!(Vec::<String>::new(), activity.progress);
}

/// Calls made together run side by side: each Claude Code doesn't fold is a
/// step of its own, read top first.
#[test]
fn steps_side_by_side_come_off_the_screen_top_first() {
    let both = plus(&[&fetch(), &lines(&[""]), &download("● ")]);
    assert_eq!(
        vec![fetching(), downloading()],
        ClaudeScreens::steps(&working(&both))
    );
    // A message waiting to be sent stands under them.
    let queued = plus(&[
        &both,
        &[
            String::new(),
            "❯ and the lists too".to_string(),
            format!("{GREY}  ⎿  Queued · ctrl+enter to send now{RESET}"),
        ],
    ]);
    assert_eq!(
        vec![fetching(), downloading()],
        ClaudeScreens::steps(&working(&queued))
    );
    // Over a call that has ended, only what runs under it is read; the
    // log holds the calls made before that one.
    let finished = vec![
        format!("{GREEN}● {RESET}{BOLD}Update{RESET}(notes.md)"),
        format!("{GREY}  ⎿  Added 3 lines{RESET}"),
    ];
    let over = plus(&[
        &fetch(),
        &lines(&[""]),
        &finished,
        &lines(&[""]),
        &download("● "),
    ]);
    assert_eq!(vec![downloading()], ClaudeScreens::steps(&working(&over)));
}

/// The bridge caps a step's lines and the steps for its card; the apps show
/// all the screen has.
#[test]
fn every_step_and_line_the_screen_shows_comes_off() {
    let mut suite = vec![
        format!("{GREY}● {RESET}Running the suite"),
        format!("{GREY}  ⎿  test 1 passed{RESET}"),
    ];
    suite.extend((2..=14).map(|it| format!("{GREY}     test {it} passed{RESET}")));
    assert_eq!(14, ClaudeScreens::steps(&working(&suite))[0].under.len());
    let mut agents: Vec<String> = (1..=10)
        .flat_map(|it| {
            [
                format!("{GREY}● {RESET}Agent(Check part {it})"),
                format!("{GREY}  ⎿  Reading{RESET}"),
                String::new(),
            ]
        })
        .collect();
    agents.pop();
    assert_eq!(
        (1..=10)
            .map(|it| format!("Agent(Check part {it})"))
            .collect::<Vec<_>>(),
        ClaudeScreens::steps(&working(&agents))
            .into_iter()
            .map(|it| it.title)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_message_waiting_to_be_sent_stands_under_the_step() {
    let over = plus(&[
        &download("● "),
        &[
            String::new(),
            "❯ and the fifth one too".to_string(),
            format!("{GREY}  ⎿  Queued · ctrl+enter to send now{RESET}"),
        ],
    ]);
    assert_eq!(vec![downloading()], ClaudeScreens::steps(&working(&over)));
}

#[test]
fn a_step_with_nothing_under_it_is_its_line() {
    // A run of calls under way, and the advisor.
    let run = format!(
        "{GREY}●{RESET} Running {RESET}{BOLD}1{RESET} shell command, writing {RESET}{BOLD}1{RESET} memory…"
    );
    assert_eq!(
        vec![step("Running 1 shell command, writing 1 memory…", &[])],
        ClaudeScreens::steps(&working(&[run]))
    );
    let advisor =
        format!("{GREY}●{RESET} {RESET}{BOLD}Advising{RESET}{GREY} using Fable 5.2{RESET}");
    assert_eq!(
        vec!["Advising using Fable 5.2"],
        ClaudeScreens::steps(&working(&[advisor]))
            .into_iter()
            .map(|it| it.title)
            .collect::<Vec<_>>()
    );
}

#[test]
fn lines_the_terminal_broke_run_on() {
    // Broken between words: the words keep their space.
    let command = vec![
        format!("{GREY}● {RESET}Copying the shots"),
        format!("{GREY}  ⎿  $ for shot in menu boost-tap boost-press settings; do{RESET}"),
        format!("{GREY}     cp shots/$shot.png out/; done; ls out | wc -l; echo{RESET}"),
        format!("{GREY}     copied…{RESET}"),
    ];
    assert_eq!(
        vec![
            "⎿ $ for shot in menu boost-tap boost-press settings; do cp shots/$shot.png out/; done; ls out | wc -l; echo copied…"
        ],
        ClaudeScreens::steps(&working(&command))
            .last()
            .unwrap()
            .under
    );
    // A path cut at the screen's edge goes on with no space; a command
    // with line breaks of its own keeps them.
    let path = vec![
        format!("{GREY}● {RESET}Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-b"),
        "  ubble.png".to_string(),
        format!("{GREY}  ⎿  $ python3 - <<'EOF'{RESET}"),
        format!("{GREY}     print(1){RESET}"),
    ];
    assert_eq!(
        vec![step(
            "Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-bubble.png",
            &["⎿ $ python3 - <<'EOF'", "print(1)"]
        )],
        ClaudeScreens::steps(&working(&path)),
    );
}

#[test]
fn what_has_ended_is_not_a_step_under_way() {
    // The model's words, a finished call, a folded run of finished calls:
    // the log holds all of them.
    let words = format!("{WHITE}● {RESET}All four are there now.");
    let finished = vec![
        format!("{GREEN}● {RESET}{BOLD}Update{RESET}(notes.md)"),
        format!("{GREY}  ⎿  Added 3 lines{RESET}"),
    ];
    let folded = format!(
        "  {GREY}Read {RESET}{BOLD}{GREY}3{RESET}{GREY} files, ran {RESET}{BOLD}{GREY}2{RESET}{GREY} shell commands{RESET}"
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(&working(&[words]))
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(&working(&finished))
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(&working(&[folded]))
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(&working(&[]))
    );
    // At its prompt Claude Code draws no working line, and no step.
    let rule = "─".repeat(60);
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(
            &plus(&[&download("● "), &lines(&["", &rule, "❯ ", &rule])]).join("\n")
        )
    );
    // A screen read without its colours can't tell; herdr-core keeps
    // none, and there the plain reading under the nearest call stays.
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::steps(&ClaudeInputBox::plain_text(&working(&download("● "))))
    );
    let agent = [
        "● Agent(Check the docs)",
        "  ⎿  Bash(ls docs)",
        "     +12 more tool uses (ctrl+o to expand)",
        "",
        "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
        &rule,
        "❯ ",
        &rule,
    ]
    .join("\n");
    let core = ClaudeScreens::activity_from_ansi(&agent).unwrap();
    assert_eq!(
        vec!["⎿  Bash(ls docs)", "+12 more tool uses (ctrl+o to expand)"],
        core.progress
    );
    assert_eq!(Vec::<ClaudeScreensStep>::new(), core.steps);
}

// ---- Beside the log ----

fn log(lines: &[&str]) -> SessionTranscript {
    SessionTranscript::parse(&lines.join("\n")).unwrap()
}

const ASKED: &str = r#"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Fetch the guide and the shots."}}"#;
const FETCH_CALL: &str = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"wf1","name":"Agent","input":{"description":"Read the heading guide","subagent_type":"web-fetch","prompt":"Read https://example.com/guide/headings and list the heading rules."}}]}}"#;
const DOWNLOAD_CALL: &str = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"curl -sO https://example.com/a.png","description":"Downloading four screenshots"}}]}}"#;
const FETCHED: &str = r#"{"type":"user","toolUseResult":{"status":"completed","agentId":"a1","agentType":"web-fetch","content":[{"type":"text","text":"Headings use sentence case."}],"totalDurationMs":4100,"totalTokens":9100,"totalToolUseCount":1},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"wf1","content":[{"type":"text","text":"Headings use sentence case."}]}]}}"#;
const DOWNLOADED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":""}]}}"#;

/// The log names each call, and holds which have not come back yet.
#[test]
fn the_log_keeps_which_calls_have_not_come_back() {
    let running = log(&[ASKED, FETCH_CALL, DOWNLOAD_CALL, FETCHED]);
    assert_eq!(
        vec!["wf1", "b1"],
        running
            .entries
            .iter()
            .filter_map(|it| it.call.as_deref())
            .collect::<Vec<_>>()
    );
    assert_eq!(IndexSet::from(["b1".to_string()]), running.open_calls);
    // A call whose output was empty has come back too, though nothing shows of it.
    assert_eq!(
        IndexSet::<String>::new(),
        log(&[ASKED, FETCH_CALL, DOWNLOAD_CALL, FETCHED, DOWNLOADED]).open_calls
    );
}

/// Claude Code 2.1.333 writes a call when it ends: while it runs, only the
/// screen has it, and every step shows.
#[test]
fn steps_the_log_does_not_hold_show() {
    let steps = vec![fetching(), downloading()];
    assert_eq!(steps, ClaudeScreens::unlogged(&steps, Some(&log(&[ASKED]))));
    assert_eq!(steps, ClaudeScreens::unlogged(&steps, None));
}

/// 2.1.334 and later write some calls as they start: one the log holds
/// without its result still runs, and shows.
#[test]
fn a_call_still_under_way_shows_though_the_log_holds_it() {
    let steps = vec![fetching(), downloading()];
    assert_eq!(
        steps,
        ClaudeScreens::unlogged(&steps, Some(&log(&[ASKED, FETCH_CALL, DOWNLOAD_CALL])))
    );
    // The fetch came back: its step goes, the shell command's stays.
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::unlogged(
            &steps,
            Some(&log(&[ASKED, FETCH_CALL, DOWNLOAD_CALL, FETCHED]))
        )
    );
}

/// The terminal keeps a call that has ended drawn as its step, its dot still
/// grey, until something follows; the conversation shows it from the log by
/// then, so it shows once.
#[test]
fn a_step_whose_call_has_come_back_shows_only_in_the_conversation() {
    let done = log(&[ASKED, FETCH_CALL, DOWNLOAD_CALL, FETCHED, DOWNLOADED]);
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::unlogged(&[downloading()], Some(&done))
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::unlogged(&[fetching()], Some(&done))
    );
    // A step that shows nothing of the call is another one, and shows.
    let other = step("Listing the shots", &["⎿ $ ls out"]);
    assert_eq!(
        vec![other.clone()],
        ClaudeScreens::unlogged(&[other], Some(&done))
    );
    // A call that only starts like the log's last one is a later one, still
    // running: Claude Code writes it to the log once it has ended, and
    // commands often start with a `cd` into the same folder.
    let listed = log(&[
        ASKED,
        r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"tool_use","id":"b2","name":"Bash","input":{"command":"cd /home/sam/projects/lighthouse-site/web && grep -rn steps src | head -30","description":"Finding where the page draws the steps"}}]}}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b2","content":"src/a.tsx:3: steps"}]}}"#,
    ]);
    let reading = step(
        "Reading the page's working line",
        &["⎿ $ cd /home/sam/projects/lighthouse-site/web && sed -n 540,640p src/composer.tsx"],
    );
    assert_eq!(
        vec![reading.clone()],
        ClaudeScreens::unlogged(&[reading], Some(&listed))
    );
    // The screen cutting the call short still shows it.
    let cut = step(
        "Finding where the page draws the steps",
        &["⎿ $ cd /home/sam/projects/lighthouse-site/web && grep -rn st…"],
    );
    assert_eq!(
        Vec::<ClaudeScreensStep>::new(),
        ClaudeScreens::unlogged(&[cut], Some(&listed))
    );
    // Words after the call: a step under them is a later one.
    let answered = log(&[
        ASKED,
        FETCH_CALL,
        DOWNLOAD_CALL,
        FETCHED,
        DOWNLOADED,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Got them; checking the sizes."}]}}"#,
    ]);
    assert_eq!(
        vec![downloading()],
        ClaudeScreens::unlogged(&[downloading()], Some(&answered))
    );
}
