//! `AgentRemote::stop` against a scripted agent in Herdr. Grok Build's part
//! follows Grok 2.0.25, tried on 2026-12-22: Esc never stops a turn; Ctrl+C
//! clears a box that holds text, else stops the turn, else (at rest) arms
//! Grok's exit, and a second press then quits it; while subagents run it
//! asks about them.

use muxview_core::prelude::*;
use std::sync::Mutex;

const WORKING: &str = include_str!("fixtures/grok/grok-working.ansi");
const DRAFT: &str = include_str!("fixtures/grok/grok-working-draft.ansi");
const ASKING: &str = include_str!("fixtures/grok/grok-stop-subagents.txt");
const READY: &str = include_str!("fixtures/grok/grok-ready.ansi");

#[derive(Debug, Clone, Default)]
struct Pane {
    working: bool,
    draft: bool,
    subagents: bool,
    asking: bool,
    queued: bool,
    /// The working line is out of sight.
    hidden: bool,
    keys: Vec<String>,
    stopped: i32,
}

struct Desk {
    agent: &'static str,
    pane: Mutex<Pane>,
}

impl Desk {
    fn new(agent: &'static str, pane: Pane) -> Arc<Self> {
        Arc::new(Desk {
            agent,
            pane: Mutex::new(pane),
        })
    }

    fn press(pane: &mut Pane, key: &str) {
        pane.keys.push(key.to_string());
        if key != "ctrl+c" {
            return;
        }
        if pane.draft {
            pane.draft = false;
        } else if pane.working && pane.subagents && !pane.asking {
            pane.asking = true;
        } else if pane.working {
            pane.stopped += 1;
            // What waits in the queue runs next, at once.
            pane.working = std::mem::take(&mut pane.queued);
        }
    }

    fn stop(self: &Arc<Self>) -> Pane {
        let mut agent = HerdrAgent::new("w1:p1");
        agent.agent = Some(self.agent.to_string());
        agent.status = HerdrAgentStatus::Working;
        AgentRemote::new(self.clone()).stop(&agent).unwrap();
        self.pane.lock().unwrap().clone()
    }
}

impl AgentHost for Desk {
    fn id(&self) -> String {
        "scripted-stop".to_string()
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
        let mut pane = self.pane.lock().unwrap();
        let reply = if let Some((_, keys)) = command.split_once("send-keys w1:p1 ") {
            for key in keys.split(' ').take_while(|word| !word.starts_with("2>")) {
                Self::press(&mut pane, key);
            }
            r#"{"id":"cli:agent:send_keys","result":{"type":"ok"}}"#.to_string()
        } else if command.contains("agent read") {
            if pane.asking {
                ASKING
            } else if !pane.working || pane.hidden {
                READY
            } else if pane.draft {
                DRAFT
            } else {
                WORKING
            }
            .to_string()
        } else {
            format!(
                r#"{{"id":"cli:agent:get","result":{{"agent":{{"agent":"{}","agent_status":"{}","pane_id":"w1:p1"}},"type":"agent_info"}}}}"#,
                self.agent,
                if pane.working { "working" } else { "idle" }
            )
        };
        Ok(reply.into_bytes())
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

fn working() -> Pane {
    Pane {
        working: true,
        ..Pane::default()
    }
}

#[test]
fn the_other_agents_stop_with_esc() {
    for agent in ["claude", "codex", "agy"] {
        assert_eq!(vec!["esc"], Desk::new(agent, working()).stop().keys);
    }
}

#[test]
fn grok_stops_with_ctrl_c() {
    let pane = Desk::new("grok", working()).stop();
    assert_eq!(vec!["ctrl+c"], pane.keys);
    assert_eq!(1, pane.stopped);
}

/// The press that clears the box is followed by the one that stops.
#[test]
fn grok_with_text_in_its_box_takes_two_presses() {
    let pane = Desk::new(
        "grok",
        Pane {
            draft: true,
            ..working()
        },
    )
    .stop();
    assert_eq!(vec!["ctrl+c", "ctrl+c"], pane.keys);
    assert_eq!(1, pane.stopped);
}

/// The queued message runs next, as at the desk: Stop leaves it alone.
#[test]
fn stopping_grok_leaves_its_queue() {
    let pane = Desk::new(
        "grok",
        Pane {
            queued: true,
            ..working()
        },
    )
    .stop();
    assert_eq!(vec!["ctrl+c"], pane.keys);
    assert!(pane.working);
}

/// A turn that ended meanwhile: the press would arm Grok's exit.
#[test]
fn a_grok_at_rest_gets_no_key() {
    let pane = Desk::new("grok", Pane::default()).stop();
    assert!(pane.keys.is_empty(), "{:?}", pane.keys);
}

/// Herdr's word counts where the working line is out of sight.
#[test]
fn a_grok_whose_working_line_is_hidden_still_stops() {
    let pane = Desk::new(
        "grok",
        Pane {
            hidden: true,
            ..working()
        },
    )
    .stop();
    assert_eq!(vec!["ctrl+c"], pane.keys);
}

/// Grok asks about its subagents: the person answers, not Stop.
#[test]
fn grok_with_subagents_asks_and_waits() {
    let desk = Desk::new(
        "grok",
        Pane {
            subagents: true,
            ..working()
        },
    );
    let pane = desk.stop();
    assert_eq!(vec!["ctrl+c"], pane.keys);
    assert!(pane.asking);
    // Stop again, with the question up, answers nothing.
    assert_eq!(vec!["ctrl+c"], desk.stop().keys);

    let dialog = AgentScreens::dialog(AgentKind::Grok, ASKING);
    assert!(
        dialog.starts_with("Subagents are still running. Stop them?"),
        "{dialog}"
    );
    let keys: Vec<String> = AgentScreens::dialog_keys(AgentKind::Grok, &dialog)
        .into_iter()
        .map(|(_, key)| key)
        .collect();
    assert_eq!(vec!["1", "2", "3", "4", "tab", "enter", "esc"], keys);
}
