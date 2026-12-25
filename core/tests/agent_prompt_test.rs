//! `AgentRemote::prompt` against a scripted agent in Herdr that it calls
//! idle: what the agent asks before its box shows keeps the message back, and
//! a suggestion in its empty box does not.

use muxview_core::prelude::*;
use std::sync::Mutex;

const AUTO_MODE: &str = include_str!("fixtures/claude/claude-auto-mode-default.txt");
const TRUST: &str = include_str!("fixtures/grok/grok-trust.txt");
const SUGGESTION: &str = include_str!("fixtures/grok/grok-suggestion.ansi");
const TYPED: &str = include_str!("fixtures/grok/grok-typed.ansi");
const READY: &str = include_str!("fixtures/grok/grok-ready.ansi");

struct Desk {
    agent: &'static str,
    screen: Mutex<&'static str>,
    /// The keys pressed and the messages typed.
    done: Mutex<Vec<String>>,
}

impl AgentHost for Desk {
    fn id(&self) -> String {
        "scripted-prompt".to_string()
    }

    fn name(&self) -> String {
        "studio".to_string()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        let command: String = command
            .chars()
            .filter(|c| *c != '\'' && *c != '\\')
            .collect();
        let ok = r#"{"id":"cli","result":{"type":"ok"}}"#.to_string();
        let reply = if command.contains("agent read") {
            self.screen.lock().unwrap().to_string()
        } else if command.contains("send-keys w1:p1 ") {
            self.done.lock().unwrap().push("keys".to_string());
            *self.screen.lock().unwrap() = READY;
            ok
        } else if command.contains("agent prompt") {
            self.done.lock().unwrap().push("message".to_string());
            ok
        } else {
            format!(
                r#"{{"id":"cli:agent:get","result":{{"agent":{{"agent":"{}","agent_status":"idle","pane_id":"w1:p1"}},"type":"agent_info"}}}}"#,
                self.agent
            )
        };
        Ok(reply.into_bytes())
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

/// A window too low for Claude Code's box ends under the first line of what
/// it holds: that may go on out of sight.
#[test]
fn a_message_cut_off_by_a_low_window_is_not_taken_for_all_of_it() {
    let edge = "─".repeat(40);
    let named = format!("{edge} garden ─");
    let long = format!("─── ↑ 7 more {edge}");
    let held = |top: &str, under: &str, colours: bool| {
        let screen = format!("● Sown.\n\n{top}\n{under}");
        let desk = Arc::new(Desk {
            agent: "claude",
            screen: Mutex::new(screen.leak()),
            done: Mutex::default(),
        });
        let mut agent = HerdrAgent::new("w1:p1");
        agent.agent = Some("claude".to_string());
        let shown = AgentRemote::new(desk).screen(&agent).unwrap();
        AgentScreens::input_box(AgentKind::Claude, &shown, !colours)
    };
    let cut = held(&named, "❯\u{A0}Water the beans and then the", true).unwrap();
    assert!(cut.has_stand_ins() && !cut.is_empty());
    assert!(cut.shows("Water the beans and then the peas"));
    assert!(cut.shows("Water the beans and then the"));
    assert!(!cut.shows("Water the beans"));
    let empty = |under: &str, colours: bool| held(&edge, under, colours).unwrap();
    assert!(empty("❯", true).is_empty());
    assert!(empty("❯\u{A0}\n", true).is_empty());
    assert!(empty("❯\u{A0}Try \"tidy up <filepath>\"", false).is_empty());
    let two = empty("❯\u{A0}Water the beans\n  and the peas", true);
    assert!(two.shows("Water the beans and the peas and the corn"));
    let end = held(&long, "  and the corn", true).unwrap();
    assert!(end.shows("Water the beans and the corn"));
    // Neither a row of a list nor a choice is a box.
    assert_eq!(None, held(&edge, "❯ ● main", true));
    assert_eq!(None, held(&edge, "❯ 1. Yes", true));
}

fn send(kind: &'static str, screen: &'static str) -> (Result<()>, Vec<String>) {
    let desk = Arc::new(Desk {
        agent: kind,
        screen: Mutex::new(screen),
        done: Mutex::default(),
    });
    let mut agent = HerdrAgent::new("w1:p1");
    agent.agent = Some(kind.to_string());
    agent.status = HerdrAgentStatus::Idle;
    let sent = AgentRemote::new(desk.clone()).prompt(&agent, "Water the beans");
    let done = desk.done.lock().unwrap().clone();
    (sent, done)
}

/// Typed into the question, the message was lost, and showed as sent.
#[test]
fn a_question_keeps_the_message_back() {
    for (kind, screen) in [("claude", AUTO_MODE), ("grok", TRUST)] {
        let (sent, done) = send(kind, screen);
        assert_eq!(
            Some(HerdrError::AGENT_BLOCKED),
            sent.unwrap_err().herdr_code(),
            "{kind}"
        );
        assert!(done.is_empty(), "{kind}: {done:?}");
    }
}

#[test]
fn a_suggestion_does_not_and_a_draft_is_cleared_first() {
    let (sent, done) = send("grok", SUGGESTION);
    assert_eq!((Ok(()), vec!["message".to_string()]), (sent, done));
    let (sent, done) = send("grok", TYPED);
    assert_eq!(
        (Ok(()), vec!["keys".to_string(), "message".to_string()]),
        (sent, done)
    );
}
