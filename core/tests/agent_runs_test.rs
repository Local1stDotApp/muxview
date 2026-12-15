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
        effort_at_millis: Some(1_000),
        permission_mode: Some(mode.into()),
        ..SessionTranscriptRun::default()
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
    logged = run("claude-opus-5-5", "high", "acceptEdits");
    logged.effort_at_millis = Some(2_000);
    screen.settle(&logged);
    assert_eq!(
        "Opus 5.5 · high · acceptEdits",
        line(&screen.shown(claude, &logged))
    );

    // Gone for good: the log naming the earlier mode again is newer still.
    logged = run("claude-opus-5-5", "max", "default");
    logged.effort_at_millis = Some(3_000);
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
    logged.effort_at_millis = Some(2_000);
    screen.settle(&logged);
    assert_eq!(Some("max"), screen.shown(claude, &logged).effort.as_deref());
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
