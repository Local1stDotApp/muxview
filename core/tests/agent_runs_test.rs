//! What a session runs, as every client shows it, put together from its log
//! and its screen.

use muxview_core::*;

/// Claude Code's input box: `over` it the effort, under it the footer.
fn box_of(over: &str, footer: &str) -> String {
    let rule = "─".repeat(60);
    format!("⏺ Understood.\n\n{over:>60}\n{rule}\n❯\u{a0}\n{rule}\n  {footer}\n")
}

fn run(model: &str, effort: &str, mode: &str) -> SessionTranscriptRun {
    SessionTranscriptRun {
        model: Some(model.into()),
        effort: Some(effort.into()),
        permission_mode: Some(mode.into()),
        ..answered(SessionTranscriptRun::default(), 1_000, 500)
    }
}

/// `run` once an answer at `at` named its model and effort, in the turn of the
/// message typed at `turn`.
fn answered(run: SessionTranscriptRun, at: i64, turn: i64) -> SessionTranscriptRun {
    let said = SessionTranscriptSaid {
        at_millis: Some(at),
        turn_at_millis: Some(turn),
    };
    SessionTranscriptRun {
        model_said: said,
        effort_said: said,
        prompt_at_millis: Some(turn),
        ..run
    }
}

/// "model · effort · mode", as the line under the title puts them.
fn line(runs: &AgentRuns) -> String {
    let parts = [&runs.model, &runs.effort, &runs.mode];
    let parts: Vec<&str> = parts.into_iter().flatten().map(String::as_str).collect();
    parts.join(" · ")
}

#[test]
fn claude_code_runs_what_its_log_says_last() {
    let screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-5", "max", "plan");
    let runs = screen.shown(AgentKind::Claude, &logged);
    assert_eq!("Opus 5.5 · max · plan", line(&runs));
    assert_eq!(Some("opus"), runs.alias.as_deref());

    // Picked since its last answer.
    logged.picked_model = Some("Sonnet 5.5".into());
    let runs = screen.shown(AgentKind::Claude, &logged);
    assert_eq!("Sonnet 5.5 · max · plan", line(&runs));
    assert_eq!(Some("sonnet"), runs.alias.as_deref());

    // A model Claude Code's menu doesn't list by name.
    logged.picked_model = Some("glm-4.6".into());
    let runs = screen.shown(AgentKind::Claude, &logged);
    assert_eq!("glm-4.6 · max · plan", line(&runs));
    assert_eq!(None, runs.alias);

    // Nothing is known of a session before its first answer.
    let runs = screen.shown(AgentKind::Claude, &SessionTranscriptRun::default());
    assert_eq!(AgentRuns::default(), runs);
}

/// Shift+Tab is not logged, nor the effort a session starts at.
#[test]
fn claude_codes_screen_holds_until_its_log_has_newer() {
    let claude = AgentKind::Claude;
    let mut screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-5", "max", "default");
    let shown = box_of("◉ xhigh · /effort", "⏸ plan mode on (shift+tab to cycle)");
    assert!(screen.read(claude, &shown, false, &logged));
    assert_eq!(
        "Opus 5.5 · xhigh · plan",
        line(&screen.shown(claude, &logged))
    );

    // The log read again, with nothing newer in it.
    screen.settle(&logged);
    assert_eq!(
        "Opus 5.5 · xhigh · plan",
        line(&screen.shown(claude, &logged))
    );

    // An answer names the effort it ran at, and its turn the mode.
    logged = answered(run("claude-opus-5-5", "high", "acceptEdits"), 2_000, 1_500);
    screen.settle(&logged);
    assert_eq!(
        "Opus 5.5 · high · acceptEdits",
        line(&screen.shown(claude, &logged))
    );

    // Gone for good: the log naming the earlier mode again is newer still.
    logged = answered(run("claude-opus-5-5", "max", "default"), 3_000, 2_500);
    screen.settle(&logged);
    assert_eq!(
        "Opus 5.5 · max · default",
        line(&screen.shown(claude, &logged))
    );
}

#[test]
fn an_answer_at_the_same_effort_still_replaces_the_screens() {
    let claude = AgentKind::Claude;
    let mut screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-5", "max", "default");
    screen.picked("low", &logged);
    assert_eq!(Some("low"), screen.shown(claude, &logged).effort.as_deref());
    logged = answered(logged, 2_000, 1_500);
    screen.settle(&logged);
    assert_eq!(Some("max"), screen.shown(claude, &logged).effort.as_deref());
}

/// Claude Code keeps a turn's effort to its end, and logs nothing of one picked
/// meanwhile.
#[test]
fn an_effort_picked_during_a_turn_outlives_that_turns_answers() {
    let claude = AgentKind::Claude;
    let effort = |screen: &AgentScreenRuns, logged: &SessionTranscriptRun| {
        screen.shown(claude, logged).effort.unwrap_or_default()
    };
    let mut screen = AgentScreenRuns::default();
    // A message came in at 2000; the last answer is the turn's before.
    let mut logged = run("claude-opus-5-5", "xhigh", "default");
    logged.prompt_at_millis = Some(2_000);
    screen.picked("low", &logged);
    for at in [3_000, 4_000] {
        logged = answered(logged, at, 2_000);
        screen.settle(&logged);
        assert_eq!("low", effort(&screen, &logged));
    }
    // The next message alone says nothing of it yet; its answer does.
    logged.prompt_at_millis = Some(5_000);
    screen.settle(&logged);
    assert_eq!("low", effort(&screen, &logged));
    logged.effort = Some("medium".into());
    logged = answered(logged, 6_000, 5_000);
    screen.settle(&logged);
    assert_eq!("medium", effort(&screen, &logged));

    // A message read into the turn takes it over at once: the turn's next
    // answer names it, and what the log says later holds.
    screen.picked("max", &logged);
    logged.effort = Some("max".into());
    logged = answered(logged, 7_000, 5_000);
    screen.settle(&logged);
    logged.effort = Some("high".into());
    assert_eq!("high", effort(&screen, &logged));

    // Picked in the log's own words while it rests.
    screen.picked("low", &logged);
    logged.effort_said = SessionTranscriptSaid {
        at_millis: Some(8_000),
        turn_at_millis: Some(8_000),
    };
    screen.settle(&logged);
    assert_eq!("high", effort(&screen, &logged));
}

/// During a turn Claude Code says over its box alone what model it was
/// switched to.
#[test]
fn a_model_picked_during_a_turn_shows_until_an_answer_names_its_own() {
    let claude = AgentKind::Claude;
    let footer = "⏵⏵ bypass permissions on · esc to interrupt";
    let notice = box_of("Set model to Sonnet 5.6 for this session only", footer);
    let mut screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-6", "high", "bypassPermissions");
    logged.prompt_at_millis = Some(2_000);
    assert!(screen.read(claude, &notice, true, &logged));
    let runs = screen.shown(claude, &logged);
    assert_eq!("Sonnet 5.6 · high · bypassPermissions", line(&runs));
    assert_eq!(Some("sonnet"), runs.alias.as_deref());
    assert_eq!(
        Some("Sonnet 5.6"),
        screen.picked_model(&logged).map(String::as_str)
    );

    // The answer under way still comes from the one before.
    logged = answered(logged, 3_000, 2_000);
    screen.settle(&logged);
    assert!(screen.read(claude, &notice, true, &logged));
    assert!(screen.read(claude, &box_of("", footer), true, &logged));
    let model = |screen: &AgentScreenRuns, logged: &SessionTranscriptRun| {
        screen.shown(claude, logged).model.unwrap_or_default()
    };
    assert_eq!("Sonnet 5.6", model(&screen, &logged));
    // The turn's next one comes from the new, and the log is right again.
    logged.model = Some("claude-sonnet-5-6".into());
    logged = answered(logged, 4_000, 2_000);
    screen.settle(&logged);
    assert_eq!("Sonnet 5.6", model(&screen, &logged));
    assert_eq!(None, screen.picked_model(&logged));

    // One the next turn's answer doesn't come from is no longer in force.
    assert!(screen.read(claude, &notice.replace("Sonnet", "Fable"), true, &logged));
    assert_eq!("Fable 5.6", model(&screen, &logged));
    logged = answered(logged, 6_000, 5_000);
    screen.settle(&logged);
    assert_eq!("Sonnet 5.6", model(&screen, &logged));
}

/// What a model picked from a client runs at: only its picker said so.
#[test]
fn a_picked_models_effort_stays_through_the_line_claude_code_logs_for_it() {
    let claude = AgentKind::Claude;
    let mut screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-5", "max", "default");
    screen.picked("high", &logged);
    logged.picked_model = Some("Haiku 5.5".into());
    screen.settle(&logged);
    // Its screen shows no effort over the box after a pick.
    assert!(screen.read(claude, &box_of("", "⏸ manual mode on"), false, &logged));
    assert_eq!(
        "Haiku 5.5 · high · default",
        line(&screen.shown(claude, &logged))
    );
}

/// Claude Code logs Ultracode with the next message only, and it ends with
/// the process while the log's last word stays that it is on.
#[test]
fn ultracode_is_what_the_screen_says_until_the_log_has_newer() {
    let claude = AgentKind::Claude;
    let manual = "⏸ manual mode on";
    let mut screen = AgentScreenRuns::default();
    let mut logged = run("claude-opus-5-5", "max", "default");
    let on = |screen: &AgentScreenRuns, logged: &SessionTranscriptRun| {
        screen.shown(claude, logged).ultracode
    };
    assert!(!on(&screen, &logged));
    logged.ultracode = Some(true);
    logged.ultracode_at_millis = Some(1_000);
    assert!(on(&screen, &logged));
    // Continued in a new process.
    assert!(screen.read(claude, &box_of("◈ max · /effort", manual), false, &logged));
    screen.settle(&logged);
    assert!(!on(&screen, &logged));
    // A screen that doesn't say changes nothing: the session's name is in the
    // edge, and no hint is over it.
    let named = box_of("", manual).replacen(
        &"─".repeat(60),
        &format!("{} red-kite ─", "─".repeat(49)),
        1,
    );
    screen.picked_ultracode(true, &logged);
    assert!(screen.read(claude, &named, false, &logged));
    assert!(on(&screen, &logged));
    // The effort is its own.
    let hint = box_of("◈ max · ultracode · /effort", manual);
    assert!(screen.read(claude, &hint, false, &logged));
    let runs = screen.shown(claude, &logged);
    assert_eq!(
        (Some("max"), true),
        (runs.effort.as_deref(), runs.ultracode)
    );
    // The log's newer word takes over.
    logged.ultracode = Some(false);
    logged.ultracode_at_millis = Some(2_000);
    screen.settle(&logged);
    assert!(!on(&screen, &logged));
}

/// A long log is read from its end, and further back as a client scrolls up:
/// what it names there is older than what the screen said before.
#[test]
fn earlier_text_of_the_log_takes_nothing_from_the_screen() {
    let claude = AgentKind::Claude;
    let mut screen = AgentScreenRuns::default();
    let end = SessionTranscriptRun {
        prompt_at_millis: Some(5_000),
        ..SessionTranscriptRun::default()
    };
    let shown = box_of("◉ high · /effort", "⏸ plan mode on");
    assert!(screen.read(claude, &shown, false, &end));
    assert!(screen.knows_ultracode());
    let runs = |screen: &AgentScreenRuns, run: &SessionTranscriptRun| {
        let runs = screen.shown(claude, run);
        (line(&runs), runs.ultracode)
    };
    let whole = SessionTranscriptRun {
        ultracode: Some(true),
        ultracode_at_millis: Some(1_000),
        prompt_at_millis: Some(5_000),
        ..run("claude-opus-5-5", "max", "auto")
    };
    let mut scrolled = screen.clone();
    scrolled.read_earlier(&end, &whole);
    scrolled.settle(&whole);
    assert_eq!(
        ("Opus 5.5 · high · plan".into(), false),
        runs(&scrolled, &whole)
    );
    // The same words at its end are news.
    screen.settle(&whole);
    assert_eq!(
        ("Opus 5.5 · max · auto".into(), true),
        runs(&screen, &whole)
    );
    // And so is what it says next.
    let next = SessionTranscriptRun {
        ultracode_at_millis: Some(9_000),
        ..answered(whole, 9_000, 8_000)
    };
    let next = SessionTranscriptRun {
        permission_mode: Some("default".into()),
        ..next
    };
    scrolled.settle(&next);
    assert_eq!(
        ("Opus 5.5 · max · default".into(), true),
        runs(&scrolled, &next)
    );
}

#[test]
fn a_footer_that_names_no_mode_is_manual_only_at_rest() {
    let claude = AgentKind::Claude;
    let logged = run("claude-opus-5-5", "max", "plan");
    let mut screen = AgentScreenRuns::default();
    let shown = box_of("", "? for shortcuts");
    assert!(screen.read(claude, &shown, false, &logged));
    assert_eq!(
        Some("default"),
        screen.shown(claude, &logged).mode.as_deref()
    );
    // At work a command being typed covers the footer: the mode stays.
    let mut screen = AgentScreenRuns::default();
    let typing = box_of("", "/model    Set the AI model for Claude Code");
    assert!(!screen.read(claude, &typing, true, &logged));
    assert_eq!(Some("plan"), screen.shown(claude, &logged).mode.as_deref());
    // One switched at the desk shows while the turn runs.
    let named = box_of(
        "",
        "⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
    );
    assert!(screen.read(claude, &named, true, &logged));
    assert_eq!(Some("auto"), screen.shown(claude, &logged).mode.as_deref());
    // A menu in the box's place says nothing.
    assert!(!screen.read(claude, "  Select model\n  ❯ 1. Opus", false, &logged));
    assert_eq!(Some("auto"), screen.shown(claude, &logged).mode.as_deref());
}

#[test]
fn codex_runs_its_logs_settings_under_the_name_its_footer_gives() {
    let codex = AgentKind::Codex;
    let mut logged = SessionTranscriptRun {
        plan: true,
        ..run("gpt-6.1-terra", "medium", AgentStartOptions::CODEX_ASK)
    };
    let mut screen = AgentScreenRuns::default();
    let runs = screen.shown(codex, &logged);
    assert_eq!(
        format!("GPT-6.1-Terra · medium · {}", AgentStartOptions::CODEX_ASK),
        line(&runs)
    );
    assert!(runs.plan);
    assert_eq!(None, runs.alias);

    // Codex's own name for it has a space.
    let shown = "• Understood.\n\n\n› Ask Codex to do anything\n\n  GPT-6.1 Terra medium · ~/garden · Beans\n  ← for agents · ? for shortcuts\n";
    assert!(screen.read(codex, shown, false, &logged));
    assert_eq!(
        Some("GPT-6.1 Terra"),
        screen.shown(codex, &logged).model.as_deref()
    );

    // A footer read before the model changed names the one before.
    logged.model = Some("gpt-6-luna".into());
    assert_eq!(
        Some("GPT-6-Luna"),
        screen.shown(codex, &logged).model.as_deref()
    );
}

/// Codex begins its log with the first message.
#[test]
fn a_codex_without_a_log_runs_what_its_footer_says() {
    let codex = AgentKind::Codex;
    let mut screen = AgentScreenRuns::default();
    let shown = "  >_ OpenAI Codex\n\n› Ask Codex to do anything\n\n  GPT-6.1 Terra high fast · ~/garden\n  ← for agents · ? for shortcuts                  Plan mode (⇧tab to cycle)\n";
    assert!(screen.read(codex, shown, false, &SessionTranscriptRun::default()));
    let runs = screen.shown(codex, &SessionTranscriptRun::default());
    assert_eq!("GPT-6.1 Terra · high", line(&runs));
    assert!(runs.plan);
    // From then on its log says it.
    let runs = screen.shown(codex, &run("gpt-6.1-terra", "low", "ask"));
    assert_eq!("GPT-6.1 Terra · low · ask", line(&runs));
    assert!(!runs.plan);
}

/// For about a second after a turn the Antigravity CLI's footer names no
/// mode, as in its default one.
#[test]
fn an_antigravity_clis_default_mode_counts_once_it_is_read_twice() {
    let agy = AgentKind::Agy;
    let logged = SessionTranscriptRun::default();
    let rule = "─".repeat(60);
    let shown = |right: &str| format!("{rule}\n>\n{rule}\n? for shortcuts          {right}\n");
    let mode = |screen: &AgentScreenRuns| screen.shown(agy, &logged).mode.unwrap_or_default();

    let mut screen = AgentScreenRuns::default();
    assert!(screen.read(agy, &shown("auto · Gemini 4 Neon · high"), false, &logged));
    assert!(!screen.read(agy, &shown("Gemini 4 Neon · high"), false, &logged));
    assert_eq!("auto", mode(&screen));
    assert!(screen.read(agy, &shown("auto · Gemini 4 Neon · high"), false, &logged));
    assert_eq!("auto", mode(&screen));

    // Switched to the default mode: the second read agrees.
    assert!(!screen.read(agy, &shown("Gemini 4 Neon · high"), false, &logged));
    assert!(screen.read(agy, &shown("Gemini 4 Neon · high"), false, &logged));
    assert_eq!("default", mode(&screen));

    // With nothing read before, the first word shows, and is checked.
    let mut screen = AgentScreenRuns::default();
    assert!(!screen.read(agy, &shown("Gemini 4 Neon · high"), false, &logged));
    assert_eq!("default", mode(&screen));
    assert!(screen.read(agy, &shown("plan · Gemini 4 Neon · high"), false, &logged));
    assert_eq!("plan", mode(&screen));
}

#[test]
fn models_are_named_as_their_agents_screens_name_them() {
    for (kind, id, name) in [
        (AgentKind::Claude, "claude-opus-5-5", "Opus 5.5"),
        (AgentKind::Claude, "Opus 5.5", "Opus 5.5"),
        (AgentKind::Codex, "gpt-6-luna", "GPT-6-Luna"),
        (AgentKind::Grok, "grok-4.7-build", "Grok 4.7"),
        (AgentKind::Agy, "gemini-4-neon", "Gemini 4 Neon"),
        (AgentKind::Agy, "gpt-oss-120b", "gpt-oss-120b"),
    ] {
        assert_eq!(name, AgentModelName::on_screen(kind, id));
    }
}
