//! The bridge against a pretend Herdr (it keeps agents and panes the way the
//! real one reports them) and a pretend Feishu (it keeps what was sent).

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde_json::{Value, json};

use super::*;
use crate::lark::api::{Fetched, Sent};

const OWNER: &str = "ou_me";
const BOT: &str = "ou_bot";

// ---- A pretend Herdr ------------------------------------------------------

#[derive(Clone)]
struct FakeAgent {
    session: String,
    name: String,
    pane: String,
    status: &'static str,
    session_id: Option<String>,
}

#[derive(Default)]
struct Herd {
    agents: Vec<FakeAgent>,
    workspaces: Vec<(String, String)>,
    panes: usize,
    calls: Vec<Vec<String>>,
    screens: HashMap<String, String>,
    /// What the desk looks at in a pane it scrolled back.
    scrolled: HashMap<String, String>,
    /// What each press of keys brings to an agent's screen, the next one
    /// first, and whether Herdr calls the agent idle from then on.
    after_keys: HashMap<String, Vec<String>>,
    rests_after_keys: bool,
    start_status: Option<&'static str>,
    /// `agent start` fails, as when the pane's shell never came up.
    failing_start: bool,
    /// `agent start` gives up waiting for Claude Code to be ready, which is
    /// already at work on the first message.
    timing_out_start: bool,
    /// `pane report-agent-session` is refused.
    refusing_reports: bool,
    closed: Vec<String>,
    /// `agent start` waits here: it says it was reached, then waits to be
    /// let go, as a real start takes seconds while sweeps go on.
    start_gate: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
    /// Returns Claude Code drops, leaving a typed message in its box.
    dropped_returns: usize,
    /// The agent whose box holds a typed message after a dropped Return.
    holding: Option<String>,
    /// Herdr calls the agent blocked once a message is typed in.
    blocks_on_prompt: bool,
    /// The process group in front in a pane, as `pane process-info` says.
    foreground: HashMap<String, u32>,
    /// The host's id (see `connection`).
    connection: String,
}

#[derive(Clone, Default)]
struct FakeHerdr(Arc<Mutex<Herd>>);

/// Each world's host is a place of its own: what the core remembers about a
/// pane (`PaneSessionMemory`) is kept for the whole process, by host.
fn connection(herd: &Arc<Mutex<Herd>>) -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let mut herd = herd.lock().unwrap();
    if herd.connection.is_empty() {
        herd.connection = format!("pretend-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    }
    herd.connection.clone()
}

impl FakeHerdr {
    fn calls(&self, first: &str, second: &str) -> Vec<Vec<String>> {
        self.0
            .lock()
            .unwrap()
            .calls
            .iter()
            .map(|c| strip_session(c).1.to_vec())
            .filter(|c| c.len() > 1 && c[0] == first && c[1] == second)
            .collect()
    }

    fn add_agent(&self, session: &str, name: &str, status: &'static str, session_id: &str) {
        let mut herd = self.0.lock().unwrap();
        herd.panes += 1;
        let pane = format!("w9:p{}", herd.panes);
        herd.agents.push(FakeAgent {
            session: session.into(),
            name: name.into(),
            pane,
            status,
            session_id: Some(session_id.into()),
        });
    }

    /// A Claude Code someone started at the desk, with no hook to tell
    /// Herdr its session: no name and no session, only its pane.
    fn add_desk_agent(&self, session: &str, status: &'static str) -> String {
        let mut herd = self.0.lock().unwrap();
        herd.panes += 1;
        let pane = format!("w9:p{}", herd.panes);
        herd.agents.push(FakeAgent {
            session: session.into(),
            name: String::new(),
            pane: pane.clone(),
            status,
            session_id: None,
        });
        pane
    }

    fn set_foreground(&self, pane: &str, pid: u32) {
        self.0.lock().unwrap().foreground.insert(pane.into(), pid);
    }

    fn set_status(&self, name: &str, status: &'static str) {
        let mut herd = self.0.lock().unwrap();
        for agent in herd.agents.iter_mut().filter(|a| a.name == name) {
            agent.status = status;
        }
    }

    fn set_screen(&self, name: &str, screen: &str) {
        self.0
            .lock()
            .unwrap()
            .screens
            .insert(name.into(), screen.into());
    }

    /// What the agent's screen shows after each time keys are pressed.
    fn set_after_keys(&self, name: &str, screens: &[String]) {
        let mut herd = self.0.lock().unwrap();
        herd.after_keys.insert(name.into(), screens.to_vec());
    }

    /// The keys pressed and the messages typed, in order.
    fn typed(&self) -> Vec<String> {
        let herd = self.0.lock().unwrap();
        let calls = herd.calls.iter().map(|call| strip_session(call).1);
        calls
            .filter(|call| call.len() > 3 && call[0] == "agent")
            .filter(|call| call[1] == "send-keys" || call[1] == "prompt")
            .map(|call| call[3..].join(" "))
            .collect()
    }

    /// The desk scrolled the agent's pane back to `history`.
    fn scroll_back(&self, name: &str, history: &str) {
        self.0
            .lock()
            .unwrap()
            .scrolled
            .insert(name.into(), history.into());
    }
}

fn strip_session(args: &[String]) -> (String, &[String]) {
    if args.first().map(String::as_str) == Some("--session") {
        (args[1].clone(), &args[2..])
    } else {
        ("default".into(), args)
    }
}

fn agent_json(a: &FakeAgent) -> Value {
    // Herdr leaves a tab without a name at times.
    let name = (!a.name.is_empty()).then_some(a.name.as_str());
    let mut value = json!({
        "pane_id": a.pane, "tab_id": a.pane.replace(":p", ":t"), "name": name,
        "agent": "claude", "agent_status": a.status, "focused": false,
    });
    if let Some(id) = &a.session_id {
        value["agent_session"] = json!({ "kind": "id", "value": id });
    }
    value
}

fn ok(result: Value) -> String {
    json!({ "id": "cli", "result": result }).to_string()
}

fn error(code: &str) -> String {
    json!({ "id": "cli", "error": { "code": code, "message": code } }).to_string()
}

impl Herd {
    fn handle(&mut self, args: Vec<String>) -> String {
        self.calls.push(args.clone());
        let (session, rest) = strip_session(&args);
        let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
        let find = |agents: &[FakeAgent], target: &str| {
            agents
                .iter()
                .position(|a| a.session == session && (a.name == target || a.pane == target))
        };
        match rest.as_slice() {
            ["session", "list", "--json"] => json!({ "sessions": [
                { "name": "default", "running": true }, { "name": "flow", "running": true }
            ] })
            .to_string(),
            ["agent", "list"] => {
                let agents: Vec<Value> = self
                    .agents
                    .iter()
                    .filter(|a| a.session == session)
                    .map(agent_json)
                    .collect();
                ok(json!({ "agents": agents }))
            }
            ["agent", "get", target] => match find(&self.agents, target) {
                Some(i) => ok(json!({ "agent": agent_json(&self.agents[i]) })),
                None => error("agent_not_found"),
            },
            ["workspace", "list"] => {
                let list: Vec<Value> = self
                    .workspaces
                    .iter()
                    .map(|(id, label)| json!({ "workspace_id": id, "label": label }))
                    .collect();
                ok(json!({ "workspaces": list }))
            }
            [
                "workspace",
                "create",
                "--cwd",
                _,
                "--label",
                label,
                "--no-focus",
            ] => {
                let id = format!("w{}", self.workspaces.len() + 1);
                self.workspaces.push((id.clone(), label.to_string()));
                self.panes += 1;
                ok(
                    json!({ "workspace": { "workspace_id": id }, "root_pane": { "pane_id": format!("{id}:p{}", self.panes) } }),
                )
            }
            ["tab", "create", "--workspace", w, ..] => {
                self.panes += 1;
                ok(
                    json!({ "tab": { "tab_id": format!("{w}:t{}", self.panes) }, "root_pane": { "pane_id": format!("{w}:p{}", self.panes) } }),
                )
            }
            [
                "agent",
                "start",
                name,
                "--kind",
                "claude",
                "--pane",
                pane,
                ..,
            ] if self.failing_start => error("agent_start_failed"),
            // As Herdr 0.9.5 answers an argument with a line break.
            ["agent", "start", ..] if rest.iter().any(|a| a.contains('\n')) => {
                error("invalid_agent_argument")
            }
            [
                "agent",
                "start",
                name,
                "--kind",
                "claude",
                "--pane",
                pane,
                ..,
            ] => {
                if self.agents.iter().any(|a| a.pane == *pane) {
                    return error("pane_busy");
                }
                // As Herdr 0.9.5 answers a name a live agent holds.
                if self
                    .agents
                    .iter()
                    .any(|a| a.session == session && a.name == *name)
                {
                    return error("agent_name_taken");
                }
                let agent = FakeAgent {
                    session: session.clone(),
                    name: name.to_string(),
                    pane: pane.to_string(),
                    status: self.start_status.unwrap_or("idle"),
                    session_id: None,
                };
                self.agents.push(agent.clone());
                if self.timing_out_start {
                    // Herdr forgets the name it was asked to give.
                    self.agents.last_mut().unwrap().name = String::new();
                    return error("timeout");
                }
                ok(json!({ "agent": agent_json(&agent) }))
            }
            ["pane", "report-agent-session", ..] if self.refusing_reports => {
                error("pane_not_found")
            }
            ["pane", "report-agent-session", pane, rest @ ..] => {
                let id = rest
                    .iter()
                    .position(|a| *a == "--agent-session-id")
                    .map(|i| rest[i + 1].to_string());
                for agent in self.agents.iter_mut().filter(|a| a.pane == *pane) {
                    agent.session_id = id.clone();
                }
                // Herdr 0.9.5 prints nothing when this works.
                String::new()
            }
            ["agent", "prompt", target, text] => match find(&self.agents, target) {
                Some(i) if self.agents[i].status == "blocked" => error("agent_blocked"),
                Some(i) => {
                    if self.dropped_returns > 0 {
                        self.dropped_returns -= 1;
                        self.screens.insert(target.to_string(), box_screen(text));
                        self.holding = Some(target.to_string());
                    }
                    if self.blocks_on_prompt {
                        self.agents[i].status = "blocked";
                    }
                    ok(json!({ "type": "agent_prompted" }))
                }
                None => error("agent_not_found"),
            },
            ["agent", "send-keys", target, keys @ ..] => match find(&self.agents, target) {
                Some(_) => {
                    if keys.contains(&"enter") && self.holding.as_deref() == Some(*target) {
                        if self.dropped_returns > 0 {
                            self.dropped_returns -= 1;
                        } else {
                            self.screens.insert(target.to_string(), box_screen(""));
                            self.holding = None;
                        }
                    }
                    let behind = self.after_keys.get_mut(*target).filter(|b| !b.is_empty());
                    if self.rests_after_keys {
                        self.agents.iter_mut().for_each(|a| a.status = "idle");
                    }
                    if let Some(behind) = behind {
                        self.screens.insert(target.to_string(), behind.remove(0));
                    }
                    ok(json!({ "type": "ok" }))
                }
                None => error("agent_not_found"),
            },
            // `visible` is what the desk looks at, and colours come only when
            // asked for, as from the real one.
            ["agent", "read", target, "--source", source, format @ ..] => {
                let scrolled = self.scrolled.get(*target).filter(|_| *source == "visible");
                let shown = scrolled.or_else(|| self.screens.get(*target));
                let screen = shown.cloned().unwrap_or_default();
                if format.contains(&"ansi") {
                    screen
                } else {
                    ClaudeInputBox::plain_text(&screen)
                }
            }
            ["pane", "get", pane] => match self.agents.iter().find(|a| a.pane == *pane) {
                Some(agent) => {
                    let back = [&agent.name, &agent.pane]
                        .iter()
                        .any(|target| self.scrolled.contains_key(*target));
                    ok(json!({ "pane": { "pane_id": pane, "scroll": {
                        "max_offset_from_bottom": 80,
                        "offset_from_bottom": if back { 30 } else { 0 },
                        "viewport_rows": 40,
                    } } }))
                }
                None => error("pane_not_found"),
            },
            ["pane", "read", ..] => String::new(),
            ["pane", "process-info", "--pane", pane] => match self.foreground.get(*pane) {
                Some(pid) => ok(json!({ "process_info": {
                    "foreground_process_group_id": pid, "pane_id": pane,
                } })),
                None => error("pane_not_found"),
            },
            ["pane", "close", pane] => {
                self.agents.retain(|a| a.pane != *pane);
                self.closed.push(pane.to_string());
                ok(json!({ "type": "ok" }))
            }
            other => error(&format!("unknown {other:?}")),
        }
    }
}

impl Herd {
    /// What `HerdrCLI::live_across_sessions` prints: the agents of both
    /// running sessions, and no herdr-core or Rex.
    fn live_across_sessions(&mut self) -> String {
        self.calls.push(words(&["session", "list", "--json"]));
        let mut output = String::new();
        for session in ["default", "flow"] {
            let list = if session == "default" {
                self.handle(words(&["agent", "list"]))
            } else {
                self.handle(words(&["--session", session, "agent", "list"]))
            };
            output.push_str(&format!("xf-session {session}\n{list}\n\n"));
        }
        output + "xf-no-hc\nxf-no-rex\nxf-done\n"
    }
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| word.to_string()).collect()
}

/// A line split into words as `sh` does: quotes and backslashes taken off.
/// Each word says whether any of it was quoted.
fn shell_words(line: &str) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return found;
        }
        let (mut word, mut quoted) = (String::new(), false);
        while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
            match c {
                '\'' | '"' => {
                    quoted = true;
                    word.extend(chars.by_ref().take_while(|&d| d != c));
                }
                '\\' => {
                    quoted = true;
                    word.extend(chars.next());
                }
                _ => word.push(c),
            }
        }
        found.push((word, quoted));
    }
}

/// The first `herdr` words in a command the core built: its login shell's
/// script, from the quoted `herdr` up to an unquoted redirection.
fn herdr_words(script: &str) -> Vec<String> {
    let start = script.find("'herdr'").expect("a herdr command");
    shell_words(&script[start..])
        .into_iter()
        .skip(1)
        .take_while(|(word, quoted)| *quoted || !(word == "2>&1" || word.starts_with('<')))
        .map(|(word, _)| word)
        .collect()
}

/// The words of the `herdr` read a screen comes to. The core's script asks
/// about the pane first and picks its read by the answer (`pane`), so a
/// shell runs it, with a `herdr` that gives the answer and prints the words
/// it is called with next.
fn picked_read(script: &str, pane: &str) -> Vec<String> {
    let herdr = r#"herdr() { case "$*" in
        *"pane get"*) printf '%s\n' "$PANE" ;;
        *) printf '%s\n' "$@" ;;
    esac; }"#;
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("{herdr}\n{script}")])
        .env("PANE", pane)
        .output()
        .expect("a shell");
    let words = String::from_utf8(output.stdout).expect("words");
    words.lines().map(str::to_string).collect()
}

/// The script a command runs in the login shell (`AgentShell::login`).
fn login_script(command: &str) -> String {
    let parts = shell_words(command);
    assert_eq!(
        parts[..3]
            .iter()
            .map(|(w, _)| w.as_str())
            .collect::<Vec<_>>(),
        ["exec", "${SHELL:-/bin/sh}", "-lc"],
        "{command}"
    );
    parts[3].0.clone()
}

impl AgentHost for FakeHerdr {
    fn id(&self) -> String {
        connection(&self.0)
    }

    fn name(&self) -> String {
        "pretend".into()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
        // The core's own reads of the logs (`AgentShell::posix`) run as they
        // do on the host, over the scenario's files.
        if command.starts_with("exec /bin/sh -c ") {
            let output = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(command)
                .output()
                .expect("a shell");
            return Ok(output.stdout);
        }
        let script = login_script(command);
        if script.contains("xf-session") {
            return Ok(self.0.lock().unwrap().live_across_sessions().into_bytes());
        }
        let mut args = herdr_words(&script);
        if strip_session(&args).1.get(..2) == Some(&["pane".into(), "get".into()]) {
            let pane = self.0.lock().unwrap().handle(args);
            args = picked_read(&script, &pane);
        }
        let gate = {
            let herd = self.0.lock().unwrap();
            let starting =
                strip_session(&args).1.get(..2) == Some(&["agent".into(), "start".into()]);
            if starting {
                herd.start_gate.clone()
            } else {
                None
            }
        };
        if let Some((reached, release)) = gate {
            reached.notify_one();
            // An `AgentHost` blocks: this runs on a thread of its own.
            tokio::runtime::Handle::current().block_on(release.notified());
        }
        Ok(self.0.lock().unwrap().handle(args).into_bytes())
    }

    fn with_files(
        &self,
        _block: &mut dyn FnMut(&dyn muxview_core::AgentHostFiles) -> muxview_core::Result<()>,
    ) -> muxview_core::Result<()> {
        Err(muxview_core::AgentError::other(
            "the pretend Herdr has no files",
        ))
    }
}

// ---- A pretend Feishu -----------------------------------------------------

#[derive(Default)]
struct FakeFeishu {
    sent: Mutex<Vec<(String, String, Value)>>,
    /// The id each reply went with; Feishu takes a repeated one, within an
    /// hour, for the post it already made.
    uuids: Mutex<Vec<String>>,
    marks: Mutex<Vec<(String, String)>>,
    unmarked: Mutex<Vec<String>>,
    /// Cards put in place of earlier ones: (message id, card).
    patched: Mutex<Vec<(String, Value)>>,
    recalled: Mutex<Vec<String>>,
    /// Updates are refused, as when the app may not change its cards.
    refusing_patches: std::sync::atomic::AtomicBool,
    /// The app may make card entities (`cardkit:card:write`); off, as
    /// before the owner granted it.
    entities: std::sync::atomic::AtomicBool,
    /// Card entities made, and each change to one: (card id, card, sequence).
    created: Mutex<Vec<Value>>,
    entity_updates: Mutex<Vec<(String, Value, u64)>>,
    entity_settings: Mutex<Vec<(String, Value, u64)>>,
    /// Messages in the chat the bridge can read back, by id.
    messages: Mutex<HashMap<String, Fetched>>,
    /// The ids it read back.
    fetched: Mutex<Vec<String>>,
    /// Topics' messages, oldest first, by thread id.
    threads: Mutex<HashMap<String, Vec<Fetched>>>,
    /// The member list is refused, as before `im:chat.members:read`.
    refusing_members: std::sync::atomic::AtomicBool,
}

/// The people in the pretend chat.
const MEMBERS: [(&str, &str); 3] = [("ou_ann", "Ann"), ("ou_bob", "Bob"), (OWNER, "Kim")];
const APP_ID: &str = "cli_bridge";

/// A message as Feishu lists it: `from` a person's `open_id`, or an app id.
fn said(id: &str, from: &str, at: u64, text: &str) -> Fetched {
    Fetched {
        message_id: id.into(),
        sender_id: from.into(),
        sender_type: if from.starts_with("cli_") {
            "app"
        } else {
            "user"
        }
        .into(),
        create_time: at,
        msg_type: "text".into(),
        content: json!({ "text": text }).to_string(),
        mentions: Vec::new(),
        deleted: false,
    }
}

impl FakeFeishu {
    fn texts(&self) -> Vec<String> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .map(|(_, _, content)| content.to_string())
            .collect()
    }

    /// Every mark put under a message, taken off since or not.
    fn marks_on(&self, message_id: &str) -> Vec<String> {
        self.marks
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| m == message_id)
            .map(|(_, e)| e.clone())
            .collect()
    }

    /// The marks under a message now: those put and not taken off.
    fn marks_left(&self, message_id: &str) -> Vec<String> {
        let unmarked = self.unmarked.lock().unwrap();
        self.marks
            .lock()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(n, (m, _))| m == message_id && !unmarked.contains(&format!("r{}", n + 1)))
            .map(|(_, (_, e))| e.clone())
            .collect()
    }
}

impl FakeFeishu {
    /// Someone's text message in the chat, for a message to quote.
    fn keep_text(&self, message_id: &str, text: &str) {
        self.keep(
            message_id,
            "text",
            &json!({ "text": text }).to_string(),
            false,
        );
    }

    fn keep(&self, message_id: &str, msg_type: &str, content: &str, deleted: bool) {
        self.messages.lock().unwrap().insert(
            message_id.into(),
            Fetched {
                msg_type: msg_type.into(),
                content: content.into(),
                deleted,
                ..said(message_id, "ou_ann", 0, "")
            },
        );
    }

    fn keep_thread(&self, thread_id: &str, messages: Vec<Fetched>) {
        self.threads
            .lock()
            .unwrap()
            .insert(thread_id.into(), messages);
    }
}

impl Feishu for FakeFeishu {
    async fn thread(&self, thread_id: &str) -> Result<Vec<Fetched>> {
        Ok(self
            .threads
            .lock()
            .unwrap()
            .get(thread_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn members(&self, _chat_id: &str) -> Result<Vec<(String, String)>> {
        if self
            .refusing_members
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            anyhow::bail!("99991672: Access denied, im:chat.members:read is required");
        }
        Ok(MEMBERS
            .iter()
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .collect())
    }

    async fn message(&self, message_id: &str) -> Result<Fetched> {
        self.fetched.lock().unwrap().push(message_id.into());
        self.messages
            .lock()
            .unwrap()
            .get(message_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("230110: message {message_id} not found"))
    }

    async fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        uuid: &str,
    ) -> Result<Sent> {
        self.uuids.lock().unwrap().push(uuid.into());
        let mut sent = self.sent.lock().unwrap();
        sent.push((message_id.into(), msg_type.into(), content.clone()));
        Ok(Sent {
            message_id: format!("om_reply_{}", sent.len()),
            thread_id: Some(format!("omt_{message_id}")),
            root_id: Some(message_id.into()),
        })
    }

    async fn react(&self, message_id: &str, emoji: &str) -> Result<String> {
        let mut marks = self.marks.lock().unwrap();
        marks.push((message_id.into(), emoji.into()));
        Ok(format!("r{}", marks.len()))
    }

    async fn unreact(&self, _message_id: &str, reaction_id: &str) -> Result<()> {
        self.unmarked.lock().unwrap().push(reaction_id.into());
        Ok(())
    }

    async fn patch(&self, message_id: &str, card: &Value) -> Result<()> {
        if self
            .refusing_patches
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            anyhow::bail!("230027: no permission to update this card");
        }
        self.patched
            .lock()
            .unwrap()
            .push((message_id.into(), card.clone()));
        Ok(())
    }

    async fn recall(&self, message_id: &str) -> Result<()> {
        self.recalled.lock().unwrap().push(message_id.into());
        Ok(())
    }

    async fn create_card(&self, card: &Value) -> Result<String> {
        if !self.entities.load(std::sync::atomic::Ordering::Relaxed) {
            anyhow::bail!("99991672: Access denied, cardkit:card:write is required");
        }
        let mut created = self.created.lock().unwrap();
        created.push(card.clone());
        Ok(format!("card_{}", created.len()))
    }

    async fn update_card(&self, card_id: &str, card: &Value, sequence: u64) -> Result<()> {
        let mut updates = self.entity_updates.lock().unwrap();
        let last = updates
            .iter()
            .filter(|(id, ..)| id == card_id)
            .map(|(.., s)| *s)
            .max()
            .unwrap_or(0);
        assert!(sequence > last, "a card's sequence only rises");
        updates.push((card_id.into(), card.clone(), sequence));
        Ok(())
    }

    async fn card_settings(&self, card_id: &str, config: &Value, sequence: u64) -> Result<()> {
        self.entity_settings
            .lock()
            .unwrap()
            .push((card_id.into(), config.clone(), sequence));
        Ok(())
    }
}

// ---- Set-up ---------------------------------------------------------------

struct World {
    dir: PathBuf,
    default_dir: Option<String>,
    /// The config's model, effort and Ultracode, from the next restart on.
    start: AgentStartOptions,
    herdr: FakeHerdr,
    feishu: Arc<FakeFeishu>,
    bridge: Arc<Bridge<Arc<FakeFeishu>, FakeHerdr>>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> World {
    world_with(|_| None)
}

/// A world whose config names a default folder (`work`).
fn world_with_default() -> World {
    world_with(|dir| Some(dir.join("work").to_string_lossy().into_owned()))
}

fn world_with(default_dir: impl FnOnce(&std::path::Path) -> Option<String>) -> World {
    let dir = std::env::temp_dir().join(format!(
        "feishu-bridge-scenario-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(dir.join("claude/projects")).unwrap();
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let herdr = FakeHerdr::default();
    let feishu = Arc::new(FakeFeishu::default());
    let default_dir = default_dir(&dir);
    let bridge = Bridge::new(
        feishu.clone(),
        herdr.clone(),
        settings(&dir, default_dir.clone(), AgentStartOptions::default()),
    )
    .unwrap();
    World {
        dir,
        default_dir,
        start: AgentStartOptions::default(),
        herdr,
        feishu,
        bridge,
    }
}

fn settings(
    dir: &std::path::Path,
    default_dir: Option<String>,
    start: AgentStartOptions,
) -> Settings {
    Settings {
        session: "flow".into(),
        owner: OWNER.into(),
        bot: BOT.into(),
        app_id: APP_ID.into(),
        claude: ClaudeHome::new(dir.join("claude")),
        store: Store::new(&dir.join("state")),
        systemd: false,
        default_dir,
        start,
    }
}

impl World {
    /// The bridge stops and starts again on its saved state, with the same
    /// Herdr and Feishu.
    fn restart(&mut self) {
        let settings = settings(&self.dir, self.default_dir.clone(), self.start.clone());
        self.bridge = Bridge::new(self.feishu.clone(), self.herdr.clone(), settings).unwrap();
    }

    fn work_dir(&self) -> String {
        self.dir
            .join("work")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn with_folder(&self, chat: &str) {
        let cwd = self.work_dir();
        self.bridge
            .update(|s| s.groups.insert(chat.into(), Group { cwd }));
    }

    /// A topic in the `work` folder, for a session.
    fn with_topic(&self, root: &str, session_id: &str) {
        let cwd = self.work_dir();
        self.bridge.update(|s| {
            s.topics.insert(
                root.into(),
                Topic::new("oc_1", None, session_id, Some(&cwd)),
            )
        });
    }

    fn other_dir(&self) -> String {
        let other = self.dir.join("other");
        std::fs::create_dir_all(&other).unwrap();
        other.canonicalize().unwrap().to_string_lossy().into_owned()
    }

    async fn mention(&self, id: &str, text: &str) {
        let job = Job::Mention {
            message_id: id.into(),
            chat_id: "oc_1".into(),
            text: plain(text),
            quoted: None,
        };
        self.bridge.work(id, job).await.unwrap();
    }

    async fn say_in(&self, root: &str, id: &str, text: &str) {
        let job = Job::Message {
            message_id: id.into(),
            text: plain(text),
            quoted: None,
        };
        self.bridge.work(root, job).await.unwrap();
    }

    fn log(&self, session_id: &str, lines: &[Value]) -> PathBuf {
        let path = self
            .dir
            .join("claude/projects/-work")
            .join(format!("{session_id}.jsonl"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// The log was last written `ago`.
    fn still_for(&self, session_id: &str, ago: std::time::Duration) {
        let path = self
            .dir
            .join("claude/projects/-work")
            .join(format!("{session_id}.jsonl"));
        let file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.set_modified(std::time::SystemTime::now() - ago)
            .unwrap();
    }

    /// Logs only grow: Claude Code appends.
    fn append(&self, session_id: &str, lines: &[Value]) {
        use std::io::Write;
        let path = self
            .dir
            .join("claude/projects/-work")
            .join(format!("{session_id}.jsonl"));
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }
}

fn plain(text: &str) -> Text {
    Text::Plain(text.into())
}

fn user_line(text: &str) -> Value {
    json!({ "type": "user", "origin": { "kind": "human" }, "promptSource": "typed",
            "message": { "role": "user", "content": text } })
}

fn answer_line(text: &str) -> Value {
    json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "text", "text": text }] } })
}

fn push_message(
    sender: &str,
    id: &str,
    root: Option<&str>,
    text: &str,
    mentions_bot: bool,
) -> Vec<u8> {
    let (content, mentions) = if mentions_bot {
        (
            format!("@_user_1 {text}"),
            json!([{ "key": "@_user_1", "id": { "open_id": BOT }, "name": "Bridge" }]),
        )
    } else {
        (text.to_string(), json!([]))
    };
    json!({
        "schema": "2.0",
        "header": { "event_type": "im.message.receive_v1" },
        "event": {
            "sender": { "sender_id": { "open_id": sender }, "sender_type": "user" },
            "message": {
                "message_id": id, "root_id": root.unwrap_or(""), "parent_id": root.unwrap_or(""),
                "thread_id": root.map(|r| format!("omt_{r}")).unwrap_or_default(),
                "chat_id": "oc_1", "chat_type": "group", "message_type": "text",
                "content": json!({ "text": content }).to_string(), "mentions": mentions
            }
        }
    })
    .to_string()
    .into_bytes()
}

/// A push as Feishu sends a reply: `root` and `parent` name the messages
/// it answers, `thread` the topic it sits in (none for a quote in the chat).
fn push_reply(
    id: &str,
    root: &str,
    parent: &str,
    thread: &str,
    text: &str,
    mentions_bot: bool,
) -> Vec<u8> {
    let mut push: Value =
        serde_json::from_slice(&push_message(OWNER, id, Some(root), text, mentions_bot)).unwrap();
    push["event"]["message"]["parent_id"] = json!(parent);
    push["event"]["message"]["thread_id"] = json!(thread);
    push.to_string().into_bytes()
}

fn push_click(operator: &str, value: Value) -> Vec<u8> {
    json!({
        "schema": "2.0",
        "header": { "event_type": "card.action.trigger" },
        "event": { "operator": { "open_id": operator }, "action": { "value": value, "tag": "button" } }
    })
    .to_string()
    .into_bytes()
}

// ---- Pushes ---------------------------------------------------------------

#[tokio::test]
async fn only_the_owners_messages_and_clicks_count() {
    let w = world();
    let (job, _) = w
        .bridge
        .accept(&push_message("ou_other", "om_1", None, "rm -rf ~", true));
    assert!(job.is_none(), "someone else's message is dropped");
    let (job, toast) = w.bridge.accept(&push_click(
        "ou_other",
        json!({ "topic": "om_r", "keys": "1", "dialog": "x" }),
    ));
    assert!(job.is_none());
    assert_eq!(toast.unwrap()["toast"]["type"], "warning");

    let (job, _) = w
        .bridge
        .accept(&push_message(OWNER, "om_2", None, "fix the build", true));
    let (root, job) = job.expect("the owner's @-mention starts something");
    assert_eq!(root, "om_2");
    assert!(matches!(job, Job::Mention { text: Text::Plain(ref t), .. } if t == "fix the build"));

    let (again, _) = w
        .bridge
        .accept(&push_message(OWNER, "om_2", None, "fix the build", true));
    assert!(again.is_none(), "a repeated push is handled once");

    let (unaddressed, _) = w
        .bridge
        .accept(&push_message(OWNER, "om_3", None, "lunch?", false));
    assert!(
        unaddressed.is_none(),
        "chatter outside topics is left alone"
    );
    let (foreign, _) = w.bridge.accept(&push_message(
        OWNER,
        "om_4",
        Some("om_unknown"),
        "hi",
        false,
    ));
    assert!(
        foreign.is_none(),
        "a topic the bridge did not open is left alone"
    );

    w.with_topic("om_root", "s-1");
    let (reply, _) = w.bridge.accept(&push_message(
        OWNER,
        "om_5",
        Some("om_root"),
        "and the tests",
        false,
    ));
    assert!(matches!(reply, Some((ref r, Job::Message { .. })) if r == "om_root"));

    let (click, toast) = w.bridge.accept(&push_click(
        OWNER,
        json!({ "topic": "om_root", "keys": "1", "dialog": "ab" }),
    ));
    assert!(matches!(click, Some((_, Job::Answer { .. }))));
    assert_eq!(toast.unwrap()["toast"]["type"], "info");
}

// ---- New sessions ---------------------------------------------------------

#[tokio::test]
async fn a_group_without_a_folder_is_asked_once_then_the_session_starts() {
    let w = world();
    let mention = Job::Mention {
        message_id: "om_root".into(),
        chat_id: "oc_1".into(),
        text: plain("fix the build"),
        quoted: None,
    };
    w.bridge.work("om_root", mention).await.unwrap();
    assert!(w.herdr.calls("agent", "start").is_empty());
    assert!(w.feishu.texts().last().unwrap().contains("//dir"));

    let dir = format!("//dir {}", w.work_dir());
    let reply = Job::Message {
        message_id: "om_dir".into(),
        text: plain(&dir),
        quoted: None,
    };
    w.bridge.work("om_root", reply).await.unwrap();

    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1);
    let start = &starts[0];
    let id_at = start
        .iter()
        .position(|a| a == "--session-id")
        .expect("a new session id");
    assert_eq!(
        start.last().unwrap(),
        "fix the build",
        "the person's words, as they wrote them"
    );
    let session_id = start[id_at + 1].clone();
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!(topic.session_id, session_id);
    assert_eq!(topic.cwd, Some(w.work_dir()));
    assert_eq!(w.herdr.calls("pane", "report-agent-session").len(), 1);
    assert_eq!(w.feishu.marks_on("om_root"), [mark::ON_ITS_WAY]);
    // The command is answered by the session starting: it gets no mark.
    assert!(w.feishu.marks_on("om_dir").is_empty());
}

#[tokio::test]
async fn a_group_with_a_folder_starts_at_once() {
    let w = world();
    w.with_folder("oc_1");
    let mention = Job::Mention {
        message_id: "om_root".into(),
        chat_id: "oc_1".into(),
        text: plain("-v explain"),
        quoted: None,
    };
    w.bridge.work("om_root", mention).await.unwrap();
    let start = &w.herdr.calls("agent", "start")[0];
    assert_eq!(
        start.last().unwrap(),
        " -v explain",
        "a leading dash is not an option"
    );
    assert_eq!(w.herdr.calls("workspace", "create").len(), 1);
}

// ---- Every @-mention opens a topic ----------------------------------------

#[tokio::test]
async fn a_topic_opened_by_a_command_takes_the_next_message() {
    // As the owner tried it: `@bot //dir …`, then the request in its topic.
    let w = world();
    let (job, _) = w.bridge.accept(&push_message(
        OWNER,
        "om_root",
        None,
        &format!("//dir {}", w.work_dir()),
        true,
    ));
    let (root, job) = job.unwrap();
    w.bridge.work(&root, job).await.unwrap();
    assert!(
        w.feishu
            .texts()
            .last()
            .unwrap()
            .contains("This topic and new ones run in")
    );
    // The line it says is the answer: no mark beside it.
    assert!(w.feishu.marks_on("om_root").is_empty());

    let (job, _) = w.bridge.accept(&push_message(
        OWNER,
        "om_m",
        Some("om_root"),
        "list the files",
        false,
    ));
    let (root, job) = job.expect("the topic's next message is the bridge's");
    w.bridge.work(&root, job).await.unwrap();
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1);
    let topic = w.bridge.topic("om_root").unwrap();
    assert!(
        starts[0]
            .windows(2)
            .any(|p| p[0] == "--session-id" && p[1] == topic.session_id),
        "a new session, with the topic's id"
    );
    assert_eq!(starts[0].last().unwrap(), "list the files");
    assert_eq!(topic.thread_id.as_deref(), Some("omt_om_root"));
    assert_eq!(w.feishu.marks_on("om_m"), [mark::ON_ITS_WAY]);
}

/// Claude Code logs the first message while Herdr is still starting it; a
/// sweep then must know the message as the topic's own, not post it back
/// as typed at the desk (seen live: "@bot hi" came back as "hi").
#[tokio::test]
async fn the_first_message_logged_while_claude_starts_is_not_echoed() {
    let w = world_with_default();
    let (reached, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    w.herdr.0.lock().unwrap().start_gate = Some((reached.clone(), release.clone()));
    let bridge = w.bridge.clone();
    let mention = tokio::spawn(async move {
        let job = Job::Mention {
            message_id: "om_root".into(),
            chat_id: "oc_1".into(),
            text: plain("hi"),
            quoted: None,
        };
        bridge.work("om_root", job).await
    });
    reached.notified().await;
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    w.log(&session_id, &[user_line("hi")]);
    w.bridge.sweep().await.unwrap();
    // Herdr does not list the agent yet, and no card is up: the mark stays.
    assert_eq!(w.feishu.marks_left("om_root"), [mark::ON_ITS_WAY]);
    release.notify_one();
    mention.await.unwrap().unwrap();
    w.log(&session_id, &[user_line("hi"), answer_line("Hello.")]);
    w.bridge.sweep().await.unwrap();

    let texts = w.feishu.texts();
    assert!(
        !texts
            .iter()
            .any(|t| t.contains("hi") && !t.contains("Hello.")),
        "no echo: {texts:?}"
    );
    // Answered: the mark that said it was heard is gone, and none says done.
    assert_eq!(w.feishu.marks_on("om_root"), [mark::ON_ITS_WAY]);
    assert!(w.feishu.marks_left("om_root").is_empty());
}

#[tokio::test]
async fn an_empty_mention_opens_a_topic_in_the_default_folder() {
    let w = world_with_default();
    w.mention("om_root", "").await;
    assert!(w.herdr.calls("agent", "start").is_empty());
    assert!(w.feishu.texts()[0].contains(&w.work_dir()));
    w.say_in("om_root", "om_m", "hello").await;
    assert_eq!(w.herdr.calls("agent", "start").len(), 1);
    assert_eq!(w.bridge.topic("om_root").unwrap().cwd, Some(w.work_dir()));
}

#[tokio::test]
async fn each_mention_is_a_session_of_its_own() {
    let w = world_with_default();
    w.mention("om_a", "one thing").await;
    w.mention("om_b", "another").await;
    let a = w.bridge.topic("om_a").unwrap().session_id;
    let b = w.bridge.topic("om_b").unwrap().session_id;
    assert_ne!(a, b);
    assert_eq!(w.herdr.calls("agent", "start").len(), 2);
}

#[tokio::test]
async fn a_picked_folder_wins_over_the_default() {
    let w = world_with_default();
    let other = w.other_dir();
    w.bridge
        .update(|s| s.groups.insert("oc_1".into(), Group { cwd: other.clone() }));
    w.mention("om_root", "go").await;
    assert_eq!(w.bridge.topic("om_root").unwrap().cwd, Some(other));
}

#[tokio::test]
async fn a_failed_start_keeps_the_topic_for_a_retry() {
    let w = world_with_default();
    w.herdr.0.lock().unwrap().failing_start = true;
    w.mention("om_root", "build it").await;
    let topic = w.bridge.topic("om_root").expect("the topic stays");
    assert!(topic.outbox.is_empty());
    assert_eq!(
        w.feishu.marks_on("om_root"),
        [mark::ON_ITS_WAY, mark::FAILED]
    );
    assert!(
        w.feishu
            .texts()
            .last()
            .unwrap()
            .contains("Not sent: Claude Code did not start")
    );
    assert_eq!(
        w.herdr.0.lock().unwrap().closed.len(),
        1,
        "the tab that never came up is closed"
    );

    w.herdr.0.lock().unwrap().failing_start = false;
    w.say_in("om_root", "om_again", "build it").await;
    let starts = w.herdr.calls("agent", "start");
    assert!(
        starts
            .last()
            .unwrap()
            .windows(2)
            .any(|p| p[0] == "--session-id" && p[1] == topic.session_id),
        "still a new session: it never wrote a log"
    );
}

#[tokio::test]
async fn a_refused_session_report_is_not_a_failed_start() {
    let w = world_with_default();
    w.herdr.0.lock().unwrap().refusing_reports = true;
    w.mention("om_root", "first").await;
    assert_eq!(w.feishu.marks_on("om_root"), [mark::ON_ITS_WAY]);
    assert!(w.herdr.0.lock().unwrap().closed.is_empty());

    w.say_in("om_root", "om_m", "second").await;
    assert_eq!(
        w.herdr.calls("agent", "start").len(),
        1,
        "the tab is found by its name"
    );
    assert_eq!(w.herdr.calls("agent", "prompt").len(), 1);
}

#[tokio::test]
async fn a_message_before_the_folder_starts_once_it_is_picked() {
    let w = world();
    w.mention("om_root", "").await;
    assert!(w.feishu.texts().last().unwrap().contains("//dir"));
    w.say_in("om_root", "om_m", "fix it").await;
    assert!(w.herdr.calls("agent", "start").is_empty());
    w.say_in("om_root", "om_dir", &format!("//dir {}", w.work_dir()))
        .await;
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].last().unwrap(), "fix it");
    assert_eq!(w.feishu.marks_on("om_m"), [mark::ON_ITS_WAY]);
}

#[tokio::test]
async fn dir_moves_only_new_topics_once_the_session_started() {
    let w = world();
    w.with_folder("oc_1");
    w.with_topic("om_root", "s-1");
    w.log("s-1", &[user_line("hi"), answer_line("Hello.")]);
    let other = w.other_dir();
    w.say_in("om_root", "om_dir", &format!("//dir {other}"))
        .await;
    assert_eq!(
        w.bridge.topic("om_root").unwrap().cwd,
        Some(w.work_dir()),
        "the session stays where its log is"
    );
    assert!(w.feishu.texts().last().unwrap().contains("stays"));
    w.mention("om_new", "").await;
    assert_eq!(w.bridge.topic("om_new").unwrap().cwd, Some(other));
}

#[tokio::test]
async fn a_dialog_before_the_first_log_line_shows_once() {
    // A new folder: Claude Code asks whether to trust it before it writes
    // anything to its log.
    let w = world_with_default();
    w.herdr.0.lock().unwrap().start_status = Some("blocked");
    w.mention("om_root", "list the files").await;
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    let name = HerdrCLI::agent_name(&session_id);
    w.herdr.set_screen(
        &name,
        "➜  work claude --session-id x 'list the files'\n\n\
         ────────────────────────────────────────\n \
         Accessing workspace:\n\n /work\n\n \
         Quick safety check: Is this a project you created or one you trust?\n\n \
         ❯ No, exit\n   Yes, I trust this folder\n\n \
         Enter to confirm · Esc to cancel\n",
    );
    let before = w.feishu.sent.lock().unwrap().len();
    for _ in 0..3 {
        w.bridge.sweep().await.unwrap();
    }
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 1, "one card: {sent:?}");
    assert_eq!(sent[0].1, "interactive");
    assert!(sent[0].2.to_string().contains("trust this folder"));
    assert_eq!(
        w.feishu.marks_on("om_root"),
        [mark::ON_ITS_WAY],
        "the message is still on its way"
    );
    assert_eq!(w.bridge.topic("om_root").unwrap().outbox.messages.len(), 1);
}

#[tokio::test]
async fn claude_quitting_before_its_log_says_so() {
    // As after Esc or "No, exit" at the trust dialog.
    let w = world_with_default();
    w.mention("om_root", "list the files").await;
    let pane = w.bridge.topic("om_root").unwrap().pane.unwrap();
    let agents = std::mem::take(&mut w.herdr.0.lock().unwrap().agents);
    for _ in 0..QUIT_LOOKS - 1 {
        w.bridge.sweep().await.unwrap();
    }
    w.herdr.0.lock().unwrap().agents = agents;
    w.bridge.sweep().await.unwrap();
    w.herdr.0.lock().unwrap().agents.clear();
    for _ in 0..QUIT_LOOKS - 1 {
        w.bridge.sweep().await.unwrap();
    }
    assert_eq!(
        w.feishu.marks_on("om_root"),
        [mark::ON_ITS_WAY],
        "a grace, counted again from the last look that saw the agent"
    );
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.marks_on("om_root"),
        [mark::ON_ITS_WAY, mark::FAILED]
    );
    assert!(w.feishu.texts().last().unwrap().contains("quit before"));
    assert_eq!(w.herdr.0.lock().unwrap().closed, [pane]);
    assert!(w.bridge.topic("om_root").unwrap().outbox.is_empty());
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.marks_on("om_root").len(), 2, "said once");
}

/// Claude Code deletes a log older than its `cleanupPeriodDays` while the
/// bridge follows it. The topic then stands as one with no log: a message
/// Claude Code can't resume the session for is said not to have arrived.
#[tokio::test]
async fn a_log_claude_code_deletes_is_let_go() {
    let w = world();
    w.with_topic("om_root", "s-1");
    let log = w.log(
        "s-1",
        &[user_line("first"), answer_line("One."), turn_line()],
    );
    w.bridge.sweep().await.unwrap();

    std::fs::remove_file(log).unwrap();
    w.say_in("om_root", "om_a", "go on").await;
    w.herdr.0.lock().unwrap().agents.clear();
    for _ in 0..QUIT_LOOKS {
        w.bridge.sweep().await.unwrap();
    }
    assert_eq!(w.feishu.marks_on("om_a"), [mark::ON_ITS_WAY, mark::FAILED]);
    assert!(w.feishu.texts().last().unwrap().contains("quit before"));
}

const CHROME: &str = "➜  work claude --session-id x 'list the files'\n\n\
    ────────────────────────────────────────\n  \
    Claude in Chrome extension detected\n\n  \
    Claude will use your Chrome browser by default.\n\n  \
    ❯ No, keep browser tools off\n    Yes, use my browser\n\n  \
    Enter to confirm · Esc to keep browser tools off\n";

#[tokio::test]
async fn a_dialog_herdr_calls_idle_still_shows_and_holds_messages_back() {
    // Claude Code 2.1's Chrome question at startup: Herdr says "idle".
    let w = world_with_default();
    w.mention("om_root", "list the files").await;
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    let name = HerdrCLI::agent_name(&session_id);
    w.herdr.set_screen(&name, CHROME);
    let before = w.feishu.sent.lock().unwrap().len();
    w.bridge.sweep().await.unwrap();
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 1, "one card: {sent:?}");
    let card = sent[0].2.to_string();
    assert!(card.contains("Claude in Chrome extension detected"));
    let buttons: Vec<(String, String)> = sent[0].2["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["tag"] == "button")
        .map(|e| {
            (
                e["text"]["content"].as_str().unwrap().to_string(),
                e["behaviors"][0]["value"]["keys"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            )
        })
        .collect();
    assert_eq!(
        buttons,
        [
            (
                "No, keep browser tools off".to_string(),
                "enter".to_string()
            ),
            ("Yes, use my browser".to_string(), "down enter".to_string()),
            ("Esc".to_string(), "esc".to_string()),
        ]
    );

    w.say_in("om_root", "om_more", "and the tests").await;
    assert!(
        w.herdr.calls("agent", "prompt").is_empty(),
        "nothing is typed into a dialog"
    );
    assert_eq!(
        w.feishu.marks_on("om_more"),
        [mark::ON_ITS_WAY, mark::FAILED]
    );

    let fingerprint = sent[0].2["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tag"] == "button")
        .unwrap()["behaviors"][0]["value"]["dialog"]
        .as_str()
        .unwrap()
        .to_string();
    let click = Job::Answer {
        keys: "down enter".into(),
        fingerprint,
    };
    w.bridge.work("om_root", click).await.unwrap();
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0][3..], ["down", "enter"]);
}

#[test]
fn choices_without_numbers_get_a_button_each() {
    let trust = "Accessing workspace:\n\n /work\n\n Security guide\n\n \
                 ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel";
    assert_eq!(
        unnumbered_choices(trust),
        [
            ("No, exit".to_string(), vec!["enter"]),
            (
                "Yes, I trust this folder".to_string(),
                vec!["down", "enter"]
            ),
        ]
    );
    let below = "Pick one\n  First\n  Second\n❯ Third";
    assert_eq!(
        unnumbered_choices(below),
        [
            ("First".to_string(), vec!["up", "up", "enter"]),
            ("Second".to_string(), vec!["up", "enter"]),
            ("Third".to_string(), vec!["enter"]),
        ]
    );
    assert!(unnumbered_choices("Do you want to proceed?\n ❯ 1. Yes\n   2. No").is_empty());
    assert!(unnumbered_choices("no cursor here").is_empty());
    assert_eq!(button_label(&"x".repeat(50)).chars().count(), 40);
}

// ---- Messages in a topic --------------------------------------------------

#[tokio::test]
async fn a_message_goes_to_the_live_agent_as_typed() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    let job = Job::Message {
        message_id: "om_m".into(),
        text: plain("now the tests @src/lib.rs"),
        quoted: None,
    };
    w.bridge.work("om_root", job).await.unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0][2], "xf-s1");
    assert_eq!(
        prompts[0][3], "now the tests @src/lib.rs ",
        "a trailing @-mention gets its space"
    );
    assert!(w.herdr.calls("agent", "start").is_empty());
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!(topic.outbox.messages[0].state, outbox::State::Sent);
}

#[tokio::test]
async fn a_session_running_at_the_desk_gets_the_message_there() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("default", "w1:p1", "idle", "S-1");
    let job = Job::Message {
        message_id: "om_m".into(),
        text: plain("hello"),
        quoted: None,
    };
    w.bridge.work("om_root", job).await.unwrap();
    let prompt = &w
        .herdr
        .0
        .lock()
        .unwrap()
        .calls
        .iter()
        .find(|c| c.contains(&"prompt".to_string()))
        .cloned()
        .unwrap();
    assert_eq!(prompt[0], "agent", "the default session is plain `herdr`");
    assert!(
        w.herdr.calls("agent", "start").is_empty(),
        "never a second copy"
    );
}

#[tokio::test]
async fn two_messages_to_a_closed_session_open_one_tab() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.log("s-1", &[user_line("earlier"), answer_line("Done.")]);
    let first = Job::Message {
        message_id: "om_a".into(),
        text: plain("first"),
        quoted: None,
    };
    let second = Job::Message {
        message_id: "om_b".into(),
        text: plain("second"),
        quoted: None,
    };
    w.bridge.work("om_root", first).await.unwrap();
    w.bridge.work("om_root", second).await.unwrap();
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1, "one tab");
    let start = &starts[0];
    assert!(
        start
            .windows(2)
            .any(|p| p[0] == "--resume" && p[1] == "s-1"),
        "the same session, resumed"
    );
    assert_eq!(start.last().unwrap(), "first");
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0][3], "second");
}

/// The config's model, effort and Ultracode go to Claude Code each time the
/// bridge starts a session and each time it resumes one, so a new model's
/// own default never takes over, and Ultracode, which Claude Code keeps only
/// for the running process, is not lost with the session's tab.
#[tokio::test]
async fn sessions_start_and_resume_on_the_configs_model_effort_and_ultracode() {
    let mut w = world_with_default();
    w.start = AgentStartOptions {
        mode: None,
        effort: Some("xhigh".into()),
        model: Some("opus".into()),
        ultracode: true,
    };
    w.restart();
    w.mention("om_new", "list the files").await;
    w.with_topic("om_old", "s-1");
    w.log("s-1", &[user_line("earlier"), answer_line("Done.")]);
    w.say_in("om_old", "om_a", "go on").await;
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 2, "{starts:?}");
    for (start, how) in starts.iter().zip(["--session-id", "--resume"]) {
        let at = start.iter().position(|a| a == "--model").unwrap();
        assert_eq!(
            start[at..at + 7],
            [
                "--model",
                "opus",
                "--effort",
                "xhigh",
                "--settings",
                r#"{"ultracode":true}"#,
                how
            ]
        );
    }
}

/// The tab the session ran in still wears its name, but a `/clear` typed
/// there moved it to another session: the session opens in a tab of its own.
#[tokio::test]
async fn a_closed_session_opens_beside_the_tab_that_moved_on() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.log("s-1", &[user_line("earlier"), answer_line("Done.")]);
    w.herdr.0.lock().unwrap().agents.push(FakeAgent {
        session: "flow".into(),
        name: HerdrCLI::agent_name("s-1"),
        pane: "w1:p7".into(),
        status: "idle",
        session_id: Some("s-2".into()),
    });
    w.say_in("om_root", "om_a", "go on").await;
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert_ne!(starts[0][2], HerdrCLI::agent_name("s-1"));
    assert!(
        starts[0]
            .windows(2)
            .any(|p| p[0] == "--resume" && p[1] == "s-1"),
        "the same session, resumed"
    );
    let pane = w.bridge.topic("om_root").unwrap().pane.unwrap();
    assert_ne!(pane, "w1:p7");
    assert!(w.herdr.0.lock().unwrap().closed.is_empty());
    assert!(
        !w.feishu
            .marks_on("om_a")
            .contains(&mark::FAILED.to_string())
    );
}

// ---- A tab that moved on, without Herdr's Claude hook ----------------------

const BEFORE: &str = "5b0f3c1e-7a2d-4e8f-9c1b-2d3e4f5a6b7c";
const AFTER: &str = "8e4d2a10-3c5b-4f6e-a7d8-9b0c1d2e3f4a";

impl World {
    /// What Claude Code writes on `/clear` (or `/new`) in the session
    /// `before`: that log ends, and a new one says it began from it.
    fn clear(&self, before: &str, after: &str) {
        self.append(before, &[json!({ "type": "cost-state" })]);
        let old = self
            .dir
            .join("claude/projects/-work")
            .join(format!("{before}.jsonl"));
        let earlier = std::time::SystemTime::now() - Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(earlier)
            .unwrap();
        let lines = [
            format!(r#"{{"type":"mode","mode":"default","sessionId":"{after}"}}"#),
            format!(r#"{{"type":"session-owner","sessionId":"{after}"}}"#),
            format!(
                r#"{{"type":"derived-from","v":1,"sessionId":"{after}","sessions":[{{"type":"claude_code_session","id":"{before}","via":"clear"}}]}}"#
            ),
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Caveat: run directly.</local-command-caveat>"}}"#.to_string(),
            r#"{"type":"user","message":{"role":"user","content":"<command-name>/clear</command-name>\n            <command-message>clear</command-message>\n            <command-args></command-args>"}}"#.to_string(),
            r#"{"type":"system","subtype":"local_command","content":"<local-command-stdout></local-command-stdout>","level":"info"}"#.to_string(),
        ];
        let path = self
            .dir
            .join("claude/projects/-work")
            .join(format!("{after}.jsonl"));
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }
}

/// `/new` typed in the topic: the tab goes on in a new session that Herdr,
/// without the hook, never hears of. The topic goes on with it, and the
/// next message lands there and is answered in the topic.
#[tokio::test]
async fn a_new_typed_in_the_topic_carries_it_on() {
    let w = world();
    w.with_topic("om_root", BEFORE);
    w.log(BEFORE, &[user_line("earlier"), answer_line("Done.")]);
    w.herdr
        .add_agent("flow", &HerdrCLI::agent_name(BEFORE), "idle", BEFORE);
    w.say_in("om_root", "om_new", "/new").await;
    w.clear(BEFORE, AFTER);
    w.bridge.sweep().await.unwrap();
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!(topic.session_id, AFTER);
    assert!(topic.outbox.is_empty(), "{:?}", topic.outbox);
    assert!(
        w.herdr
            .calls("pane", "report-agent-session")
            .iter()
            .any(|c| c.iter().any(|word| word == AFTER)),
        "Herdr is told"
    );
    w.say_in("om_root", "om_hi", "hello").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.last().unwrap().last().unwrap(), "hello");
    w.append(AFTER, &[user_line("hello"), answer_line("Hi again.")]);
    w.bridge.sweep().await.unwrap();
    let texts = w.feishu.texts();
    assert!(texts.iter().any(|t| t.contains("Hi again.")), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.contains("/clear")),
        "the topic's own command is not posted back: {texts:?}"
    );
    assert!(
        w.feishu.marks_left("om_new").is_empty(),
        "the command arrived"
    );
}

/// `/clear` typed at the desk in the topic's tab: the topic shows the new
/// session from there, the command first, as typed at the desk.
#[tokio::test]
async fn a_clear_typed_at_the_desk_carries_the_topic_on() {
    let w = world();
    w.with_topic("om_root", BEFORE);
    w.log(BEFORE, &[user_line("earlier"), answer_line("Done.")]);
    // The topic shows the session first. (With no tab to follow, no logs
    // are read for that; they are read at most every 20 s.)
    w.bridge.sweep().await.unwrap();
    assert!(
        w.feishu.texts().iter().any(|t| t.contains("Done.")),
        "{:?}",
        w.feishu.texts()
    );
    w.herdr
        .add_agent("flow", &HerdrCLI::agent_name(BEFORE), "idle", BEFORE);
    w.clear(BEFORE, AFTER);
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.bridge.topic("om_root").unwrap().session_id, AFTER);
    w.append(AFTER, &[user_line("from the desk"), answer_line("Seen.")]);
    w.bridge.sweep().await.unwrap();
    let texts = w.feishu.texts();
    assert!(texts.iter().any(|t| t.contains("> /clear")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Seen.")), "{texts:?}");
    // The new log's places start again; its posts are new ones all the same.
    let uuids = w.feishu.uuids.lock().unwrap().clone();
    let mut unique = uuids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), uuids.len(), "{uuids:?}");
}

/// A card from before the `/clear` still shows the session it showed: a
/// quote of it carries that session's answer.
#[tokio::test]
async fn a_card_from_before_a_clear_keeps_its_session() {
    let w = world();
    w.with_topic("om_root", BEFORE);
    w.log(
        BEFORE,
        &[
            user_line("how do I share this?"),
            answer_line("Wrap it in an Arc."),
        ],
    );
    w.bridge.update(|s| {
        s.topics
            .get_mut("om_root")
            .unwrap()
            .turn_cards
            .push(TurnCard {
                message_id: "om_card".into(),
                ordinal: 1,
                view: TurnView::Main,
                card_id: None,
                sequence: 0,
                at: None,
                len: None,
                session: None,
            })
    });
    w.herdr
        .add_agent("flow", &HerdrCLI::agent_name(BEFORE), "idle", BEFORE);
    w.clear(BEFORE, AFTER);
    w.append(AFTER, &[user_line("next"), answer_line("Something else.")]);
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.bridge.topic("om_root").unwrap().session_id, AFTER);
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_m".into(),
                text: plain("why an Arc?"),
                quoted: Some("om_card".into()),
            },
        )
        .await
        .unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts.last().unwrap()[3],
        "> Wrap it in an Arc.\n\nwhy an Arc?"
    );
}

/// A session another topic shows stays there: a `/clear` in a tab only
/// moves the topic of the session it began from.
#[tokio::test]
async fn a_clear_moves_only_the_topic_it_began_from() {
    let w = world();
    w.with_topic("om_root", BEFORE);
    w.with_topic("om_other", AFTER);
    w.log(BEFORE, &[user_line("earlier"), answer_line("Done.")]);
    w.clear(BEFORE, AFTER);
    w.herdr
        .add_agent("flow", &HerdrCLI::agent_name(AFTER), "idle", AFTER);
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.bridge.topic("om_root").unwrap().session_id, BEFORE);
    assert_eq!(w.bridge.topic("om_other").unwrap().session_id, AFTER);
}

/// `/resume` of another session at the desk: nothing says which one the
/// tab runs now, so it is no longer the topic's. A message in the topic
/// opens the topic's session again in a tab of its own; none goes into the
/// tab that moved on.
#[tokio::test]
async fn a_tab_resumed_elsewhere_takes_no_message_for_the_topic() {
    let w = world();
    w.with_topic("om_root", BEFORE);
    w.log(BEFORE, &[user_line("earlier"), answer_line("Done.")]);
    w.herdr
        .add_agent("flow", &HerdrCLI::agent_name(BEFORE), "idle", BEFORE);
    // Claude Code left the log and took up another; Herdr still names this
    // one. The logs are read at most every 20 s: this look is the first.
    w.append(BEFORE, &[json!({ "type": "cost-state" })]);
    w.bridge.sweep().await.unwrap();
    w.say_in("om_root", "om_hi", "go on").await;
    let moved = w.herdr.0.lock().unwrap().agents[0].pane.clone();
    assert!(
        w.herdr
            .calls("agent", "prompt")
            .iter()
            .all(|c| !c.contains(&HerdrCLI::agent_name(BEFORE)) && !c.contains(&moved)),
        "nothing typed into the tab that moved on"
    );
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!(
        starts[0]
            .windows(2)
            .any(|p| p[0] == "--resume" && p[1] == BEFORE)
    );
}

#[tokio::test]
async fn a_blocked_agent_takes_no_message() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "blocked", "s-1");
    let job = Job::Message {
        message_id: "om_m".into(),
        text: plain("go"),
        quoted: None,
    };
    w.bridge.work("om_root", job).await.unwrap();
    assert!(w.herdr.calls("agent", "prompt").is_empty());
    assert!(
        w.feishu
            .marks_on("om_m")
            .contains(&mark::FAILED.to_string())
    );
    assert!(w.bridge.topic("om_root").unwrap().outbox.is_empty());
}

/// The mark under a message is there so the owner does not wait on
/// silence. It stays until the message's own turn shows in a card, which
/// says the message arrived, and no mark says "done".
#[tokio::test]
async fn a_mark_stays_until_the_messages_turn_shows() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log("s-1", &[]);
    w.say_in("om_root", "om_m", "list the files").await;
    assert_eq!(w.feishu.marks_left("om_m"), [mark::ON_ITS_WAY]);

    // The log has the message, and nothing of the turn shows yet: the
    // screen can't be read, and Claude Code has written nothing.
    w.herdr.set_status("xf-s1", "working");
    w.append("s-1", &[user_line("list the files")]);
    let before = w.feishu.sent.lock().unwrap().len();
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.sent.lock().unwrap().len(), before, "no card yet");
    assert!(w.bridge.topic("om_root").unwrap().outbox.is_empty());
    assert_eq!(w.feishu.marks_left("om_m"), [mark::ON_ITS_WAY]);

    // A message sent meanwhile waits in Claude Code's queue, then lands
    // behind the first turn: that turn's card is not its answer.
    w.say_in("om_root", "om_n", "and their sizes").await;
    w.append("s-1", &[answer_line("Listing.")]);
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.sent.lock().unwrap().len(), before + 1);
    assert!(w.feishu.marks_left("om_m").is_empty(), "its card is up");
    assert_eq!(w.feishu.marks_left("om_n"), [mark::ON_ITS_WAY]);
    w.append("s-1", &[user_line("and their sizes")]);
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.marks_left("om_n"),
        [mark::ON_ITS_WAY],
        "the card that stands is the turn before it"
    );
    w.append("s-1", &[answer_line("Sizing.")]);
    w.bridge.sweep().await.unwrap();
    assert!(w.feishu.marks_left("om_n").is_empty());
    assert_eq!(w.feishu.marks_on("om_m"), [mark::ON_ITS_WAY]);
    assert_eq!(w.feishu.marks_on("om_n"), [mark::ON_ITS_WAY]);
    assert!(w.bridge.topic("om_root").unwrap().marks.is_empty());
}

/// A turn that ends with nothing to show leaves no mark behind: nothing
/// more is coming for it. One look that finds the agent idle is not enough,
/// because Claude Code may log a message before Herdr calls it working.
#[tokio::test]
async fn a_mark_goes_when_the_turn_ends_with_nothing_to_show() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log("s-1", &[]);
    w.say_in("om_root", "om_m", "list the files").await;
    w.herdr.set_status("xf-s1", "working");
    w.append("s-1", &[user_line("list the files")]);
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.marks_left("om_m"), [mark::ON_ITS_WAY]);

    w.herdr.set_status("xf-s1", "idle");
    for _ in 1..MARK_IDLE_LOOKS {
        w.bridge.sweep().await.unwrap();
        assert_eq!(w.feishu.marks_left("om_m"), [mark::ON_ITS_WAY]);
    }
    w.bridge.sweep().await.unwrap();
    assert!(w.feishu.marks_left("om_m").is_empty());
    assert!(w.bridge.topic("om_root").unwrap().marks.is_empty());
}

#[tokio::test]
async fn stop_presses_esc_only_while_working() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_s1".into(),
                text: plain("//stop"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    assert!(w.herdr.calls("agent", "send-keys").is_empty());
    assert_eq!(w.feishu.marks_on("om_s1"), [mark::FAILED]);

    w.herdr.set_status("xf-s1", "working");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_s2".into(),
                text: plain("//stop"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0][3], "esc");
    // Nothing is posted for it: it is marked as heard until the turn's card
    // changes or the turn is over.
    assert_eq!(w.feishu.marks_left("om_s2"), [mark::ON_ITS_WAY]);
    w.herdr.set_status("xf-s1", "idle");
    for _ in 0..MARK_IDLE_LOOKS {
        w.bridge.sweep().await.unwrap();
    }
    assert_eq!(w.feishu.marks_on("om_s2"), [mark::ON_ITS_WAY]);
    assert!(w.feishu.marks_left("om_s2").is_empty());
    assert!(w.bridge.topic("om_root").unwrap().marks.is_empty());
}

#[tokio::test]
async fn slash_commands_go_to_the_agent_and_unknown_double_slash_does_not() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_1".into(),
                text: plain("/stop"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_2".into(),
                text: plain("//stpo"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0][3], "/stop");
    assert_eq!(w.feishu.marks_on("om_2"), [mark::FAILED]);
}

#[tokio::test]
async fn a_dialog_button_presses_only_the_dialog_it_was_made_for() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "blocked", "s-1");
    let screen = "──────────\n Bash command\n\n   rm build\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n";
    w.herdr.set_screen("xf-s1", screen);
    let dialog = AgentScreenText::dialog(screen, DIALOG_MAX_LINES);
    let fingerprint = dialog_fingerprint(&dialog);

    let stale = Job::Answer {
        keys: "1".into(),
        fingerprint: "0000000000000000".into(),
    };
    w.bridge.work("om_root", stale).await.unwrap();
    assert!(
        w.herdr.calls("agent", "send-keys").is_empty(),
        "a stale button presses nothing"
    );

    let fresh = Job::Answer {
        keys: "2".into(),
        fingerprint,
    };
    w.bridge.work("om_root", fresh).await.unwrap();
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0][3], "2");
}

/// A dialog the turn stops at shows at the foot of the turn's one card,
/// with a button per choice and no words of the bridge's own. Answered, it
/// leaves the card, which goes on with the turn; a late tap does nothing.
#[tokio::test]
async fn a_dialog_in_a_turn_shows_in_its_card_and_leaves_it_once_answered() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "blocked", "s-1");
    w.log(
        "s-1",
        &[user_line("clean up"), answer_line("Removing the build.")],
    );
    let screen = "──────────\n Bash command\n\n   rm build\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n";
    w.herdr.set_screen("xf-s1", screen);
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(
        sent.len(),
        2,
        "the desk's message and the turn's card: {sent:?}"
    );
    let card = sent[1].2.clone();
    let text = card.to_string();
    assert!(text.contains("Removing the build.") && text.contains("rm build"));
    assert!(!text.contains("waiting"), "no words of the bridge's own");
    let fingerprint = card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e["behaviors"][0]["value"]["dialog"].as_str())
        .unwrap()
        .to_owned();

    let answer = Job::Answer {
        keys: "1".into(),
        fingerprint: fingerprint.clone(),
    };
    w.bridge.work("om_root", answer).await.unwrap();
    assert_eq!(w.herdr.calls("agent", "send-keys").len(), 1);

    // The dialog has gone and the turn goes on, in the same card.
    w.herdr.set_status("xf-s1", "working");
    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Removing… (4s)"));
    w.bridge.sweep().await.unwrap();
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    let card = card.to_string();
    assert_eq!(id, "om_reply_2");
    assert!(card.contains("Removing… (4s)") && !card.contains("rm build"));
    let late = Job::Answer {
        keys: "1".into(),
        fingerprint,
    };
    w.bridge.work("om_root", late).await.unwrap();
    assert_eq!(w.herdr.calls("agent", "send-keys").len(), 1);
    assert_eq!(w.feishu.sent.lock().unwrap().len(), 2, "still one card");
}

// ---- Claude Code's side question (/btw) ----------------------------------

/// Claude Code at its prompt after a turn.
fn idle_screen() -> String {
    let rule = "─".repeat(40);
    format!("❯ name a lighthouse\n\n⏺ Lindesnes fyr.\n\n{rule}\n❯ \n{rule}\n")
}

/// Claude Code 2.1.329's `/btw` panel in place of its input box, under the
/// conversation (whose prompts start with `❯`).
fn side_screen(answer: &str, footer: &str) -> String {
    let edge = "▔".repeat(60);
    format!(
        "❯ name a lighthouse\n\n⏺ Lindesnes fyr.\n\n{edge}\n  /btw how old is it?\n\n    {answer}\n\n  {footer}\n"
    )
}

fn buttons(card: &Value) -> Vec<String> {
    card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["tag"] == "button")
        .map(|e| e["text"]["content"].as_str().unwrap().to_string())
        .collect()
}

/// The panel is on the screen only: Claude Code never logs a side
/// question. It shows as a card of its own that follows the panel, with a
/// button per key its footer offers and no words of the bridge's own; the
/// side question has landed once its panel shows. Closed, the card keeps
/// its words without buttons.
#[tokio::test]
async fn a_side_question_shows_as_a_card_that_follows_its_panel() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log(
        "s-1",
        &[
            user_line("name a lighthouse"),
            answer_line("Lindesnes fyr."),
        ],
    );
    w.herdr.set_screen("xf-s1", &idle_screen());
    w.bridge.sweep().await.unwrap();
    let before = w.feishu.sent.lock().unwrap().len();

    w.say_in("om_root", "om_btw", "/btw how old is it?").await;
    assert_eq!(w.herdr.calls("agent", "prompt").len(), 1);
    // Herdr calls the agent working while the panel is up.
    w.herdr.set_status("xf-s1", "working");
    w.herdr.set_screen(
        "xf-s1",
        &side_screen("✳ Answering…", "x to clear history · Esc to close"),
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 1, "one card, no dialog card: {sent:?}");
    let text = sent[0].2.to_string();
    assert!(text.contains("/btw how old is it?") && text.contains("Answering"));
    assert_eq!(buttons(&sent[0].2), ["x", "Esc"]);
    // The panel's card answers it.
    assert_eq!(w.feishu.marks_on("om_btw"), [mark::ON_ITS_WAY]);
    assert!(w.feishu.marks_left("om_btw").is_empty());
    assert!(w.bridge.topic("om_root").unwrap().outbox.is_empty());

    w.herdr.set_screen(
        "xf-s1",
        &side_screen(
            "First lit in 1655.",
            "c to copy · f to fork · x to clear history · Esc to close",
        ),
    );
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before + 1,
        "changed in place"
    );
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(id, format!("om_reply_{}", before + 1));
    assert!(card.to_string().contains("First lit in 1655."));
    // Claude Code's `c` copies on the computer it runs on; the card's words copy in Feishu.
    assert_eq!(buttons(&card), ["f", "x", "Esc"]);

    let fingerprint = card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e["behaviors"][0]["value"]["side"].as_str())
        .unwrap()
        .to_owned();
    let esc = Job::Side {
        keys: "esc".into(),
        fingerprint,
    };
    w.bridge.work("om_root", esc).await.unwrap();
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.last().unwrap()[3..], ["esc"]);

    w.herdr.set_status("xf-s1", "idle");
    w.herdr.set_screen("xf-s1", &idle_screen());
    w.bridge.sweep().await.unwrap();
    let (closed_id, closed) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(closed_id, id);
    assert!(closed.to_string().contains("First lit in 1655."));
    assert!(
        buttons(&closed).is_empty(),
        "the words stay, the buttons go"
    );
    assert!(w.bridge.topic("om_root").unwrap().side_card.is_none());
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before + 1,
        "nothing else posted"
    );
}

/// The panel takes every key while it is up, and a message typed then is
/// lost: Esc goes first, then the message.
#[tokio::test]
async fn a_message_typed_while_the_side_panel_is_up_closes_it_first() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log(
        "s-1",
        &[
            user_line("name a lighthouse"),
            answer_line("Lindesnes fyr."),
        ],
    );
    w.herdr.set_screen(
        "xf-s1",
        &side_screen("First lit in 1655.", "f to fork · Esc to close"),
    );
    w.herdr.set_after_keys("xf-s1", &[idle_screen()]);
    w.say_in("om_root", "om_next", "and the tallest?").await;
    assert_eq!(w.herdr.typed(), ["esc", "and the tallest?"]);
    assert_eq!(w.feishu.marks_on("om_next"), [mark::ON_ITS_WAY]);
}

/// A panel in place of Claude Code's input box, or over it where Claude Code
/// draws without the terminal's alternate screen.
fn panel_screen(edge: &str, lines: &str, under: &str) -> String {
    let edge = edge.repeat(60);
    format!("❯ name a lighthouse\n\n⏺ Lindesnes fyr.\n\n{edge}\n{lines}\n\n{under}")
}

/// So does what the desk left open, which Herdr reads as idle; `/config`
/// goes back a step at a time. No more Escs than it takes: the next would
/// stop the turn.
#[tokio::test]
async fn a_message_closes_what_the_desk_left_open() {
    let settings = |search: &str, esc: &str| {
        let lines = format!("  Settings  Status   Config\n\n  ⌕ {search}\n\n  Esc to {esc}");
        panel_screen("▔", &lines, "")
    };
    let transcript = "  Showing detailed transcript · ctrl+o to toggle";
    let menu = "  Select model\n\n  ❯ 1. Opus ✔\n    2. Sonnet\n\n  s to use this session only · enter to save · esc to cancel";
    let rule = "─".repeat(60);
    let under = format!("{rule}\n❯\u{A0}\n{rule}\n  ⏵⏵ auto mode on\n");
    for (status, shown, before) in [
        ("idle", panel_screen("─", transcript, ""), vec![]),
        ("working", panel_screen("▔", menu, ""), vec![]),
        ("working", panel_screen("─", menu, &under), vec![]),
        (
            "idle",
            settings("model", "clear"),
            vec![settings("", "go back"), settings("", "close")],
        ),
    ] {
        let w = world();
        w.with_topic("om_root", "s-1");
        w.herdr.add_agent("flow", "xf-s1", status, "s-1");
        w.log("s-1", &[user_line("name a lighthouse")]);
        w.herdr.set_screen("xf-s1", &shown);
        let escs = before.len() + 1;
        let after: Vec<String> = before.into_iter().chain([idle_screen()]).collect();
        w.herdr.set_after_keys("xf-s1", &after);
        w.say_in("om_root", "om_next", "and the tallest?").await;
        let typed = [vec!["esc"; escs], vec!["and the tallest?"]].concat();
        assert_eq!(w.herdr.typed(), typed, "{shown}");
        assert_eq!(w.feishu.marks_on("om_next"), [mark::ON_ITS_WAY]);
    }
}

/// An Esc that Claude Code is slow to act on is not sent again: it would read
/// both, and the second stops the turn.
#[tokio::test]
async fn an_esc_goes_once_to_a_slow_claude_code() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("name a lighthouse")]);
    let workflows = "  Dynamic workflows\n\n  ❯ ⏺ release-notes  16s\n\n  esc to close";
    w.herdr
        .set_screen("xf-s1", &panel_screen("▔", workflows, ""));
    w.say_in("om_root", "om_next", "and the tallest?").await;
    assert_eq!(w.herdr.typed(), ["esc"]);
    assert!(
        w.feishu
            .marks_on("om_next")
            .contains(&mark::FAILED.to_string())
    );
}

/// The desk looks at one of the session's agents: a message typed there goes to
/// that agent, and Esc stops it. The rows under the footer lead back.
#[tokio::test]
async fn a_message_and_a_stop_leave_the_agent_the_desk_looks_at() {
    let rule = "─".repeat(60);
    let view = |hint: &str, rows: &str| {
        let footer = "  ⏵⏵ auto mode on · esc to stop · ↓ to manage";
        format!("⏺ On it.\n\n{rule}\n❯\u{A0}{hint}\n{rule}\n{footer}\n\n{rows}")
    };
    let agent = "seed-check  Check the seeds  12s · ↑ 1.0k tokens";
    let hint = "Message @seed-check…";
    let before = view(hint, &format!("  ◯ main\n  ● {agent}"));
    let steps = [
        view(hint, &format!("❯ ◯ main\n  ● {agent}")),
        view("", &format!("❯ ● main\n  ◯ {agent}")),
        view("", &format!("  ● main\n  ◯ {agent}")),
    ];
    let seen = || {
        let w = world();
        w.with_topic("om_root", "s-1");
        w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
        w.log("s-1", &[user_line("check the seeds")]);
        w.herdr.set_screen("xf-s1", &before);
        w
    };
    let w = seen();
    w.herdr.set_after_keys("xf-s1", &steps);
    w.say_in("om_root", "om_next", "and the beds?").await;
    assert_eq!(w.herdr.typed(), ["down", "enter", "and the beds?"]);
    assert_eq!(w.feishu.marks_on("om_next"), [mark::ON_ITS_WAY]);
    // The cursor stays on the session's row, which takes the first Esc.
    let w = seen();
    w.herdr.set_after_keys("xf-s1", &steps);
    w.say_in("om_root", "om_stop", "//stop").await;
    assert_eq!(w.herdr.typed(), ["down", "enter", "esc", "esc"]);
    // Where that doesn't work, nothing goes to the agent.
    for words in ["and the beds?", "//stop"] {
        let w = seen();
        w.say_in("om_root", "om_next", words).await;
        let typed = w.herdr.typed();
        assert!(typed.iter().all(|keys| keys == "down"), "{typed:?}");
        assert!(
            w.feishu
                .marks_on("om_next")
                .contains(&mark::FAILED.to_string())
        );
    }
}

/// Work in the background that reported back behind a panel has Claude Code
/// call itself waiting, until the panel is closed.
#[tokio::test]
async fn a_message_closes_a_panel_herdr_calls_a_dialog() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "blocked", "s-1");
    w.log("s-1", &[user_line("check the seeds")]);
    let panel = panel_screen("▔", "  Dynamic workflows\n\n  esc to close", "");
    w.herdr.set_screen("xf-s1", &panel);
    w.herdr.set_after_keys("xf-s1", &[idle_screen()]);
    w.herdr.0.lock().unwrap().rests_after_keys = true;
    w.say_in("om_root", "om_next", "and the beds?").await;
    assert_eq!(w.herdr.typed(), ["esc", "and the beds?"]);
    assert_eq!(w.feishu.marks_on("om_next"), [mark::ON_ITS_WAY]);
}

/// What asks something is the owner's to answer, also during a turn, where
/// Herdr says the agent works: Esc would turn it down.
#[tokio::test]
async fn a_question_asked_in_a_turn_shows_in_its_card_and_holds_messages_back() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log(
        "s-1",
        &[user_line("clean up"), answer_line("Removing the build.")],
    );
    let rule = "─".repeat(60);
    let under = format!("{rule}\n❯\u{A0}\n{rule}\n  ⏵⏵ auto mode on · esc to interrupt\n");
    let asked = "  Switch model?\n  Your next response will be slower\n\n  ❯ 1. Yes, switch to Sonnet 5.6\n    2. No, go back\n\n  enter to confirm · esc to cancel";
    w.herdr
        .set_screen("xf-s1", &panel_screen("─", asked, &under));
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().cloned().unwrap().2;
    assert_eq!(buttons(&card), ["1", "2", "Esc"]);
    let words = card.to_string();
    assert!(words.contains("Switch model?") && words.contains("Removing the build."));

    w.say_in("om_root", "om_next", "and the tests").await;
    assert!(w.herdr.typed().is_empty(), "{:?}", w.herdr.typed());
    assert_eq!(
        w.feishu.marks_on("om_next"),
        [mark::ON_ITS_WAY, mark::FAILED]
    );

    let fingerprint = card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e["behaviors"][0]["value"]["dialog"].as_str())
        .unwrap()
        .to_owned();
    let answer = Job::Answer {
        keys: "1".into(),
        fingerprint,
    };
    w.bridge.work("om_root", answer).await.unwrap();
    assert_eq!(w.herdr.typed(), ["1"]);
}

#[tokio::test]
async fn a_side_button_presses_only_the_panel_it_was_made_for() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.herdr.set_screen(
        "xf-s1",
        &side_screen("First lit in 1655.", "f to fork · Esc to close"),
    );
    let stale = Job::Side {
        keys: "f".into(),
        fingerprint: "0000000000000000".into(),
    };
    w.bridge.work("om_root", stale).await.unwrap();
    assert!(
        w.herdr.calls("agent", "send-keys").is_empty(),
        "a stale button presses nothing"
    );
    let fresh = Job::Side {
        keys: "f".into(),
        fingerprint: dialog_fingerprint("how old is it?"),
    };
    w.bridge.work("om_root", fresh).await.unwrap();
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0][3], "f");
}

// ---- The log, shown in the topic ------------------------------------------

#[tokio::test]
async fn the_topic_shows_the_log_without_echoing_its_own_messages() {
    let w = world();
    w.with_folder("oc_1");
    w.bridge
        .work(
            "om_root",
            Job::Mention {
                message_id: "om_root".into(),
                chat_id: "oc_1".into(),
                text: plain("rename it"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    let name = HerdrCLI::agent_name(&session_id);
    w.herdr.set_status(&name, "working");
    w.log(
        &session_id,
        &[user_line("rename it"), answer_line("Renaming…")],
    );
    let before = w.feishu.sent.lock().unwrap().len();

    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 1, "the turn under way, live: {sent:?}");
    assert!(sent[0].2.to_string().contains("Renaming…"));
    let live = format!("om_reply_{}", before + 1);
    assert!(
        w.feishu.marks_left("om_root").is_empty(),
        "the first message landed, and its turn's card says so"
    );

    w.herdr.set_status(&name, "idle");
    w.append(
        &session_id,
        &[
            answer_line("Renamed."),
            user_line("typed at the desk"),
            answer_line("Sure."),
        ],
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(
        sent.len(),
        3,
        "the live turn, the desk's message, a turn: {sent:?}"
    );
    // The live card now holds the finished turn, in place.
    let patched = w.feishu.patched.lock().unwrap().clone();
    let (id, card) = patched.last().expect("the live card changed");
    assert_eq!(*id, live);
    assert!(card.to_string().contains("Renaming…") && card.to_string().contains("Renamed."));
    // The desk's message, set off as typed, with nothing added.
    let desk = sent[1].2.to_string();
    assert!(desk.contains("> typed at the desk") && !desk.contains("Typed in"));
    assert!(sent[2].2.to_string().contains("Sure."));
    assert!(
        !sent
            .iter()
            .any(|(_, _, c)| c.to_string().contains("rename it")),
        "the topic's own message is not echoed"
    );
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!((topic.shown, topic.live.is_none()), (5, true));

    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before + 3,
        "nothing twice"
    );
    assert_eq!(w.feishu.patched.lock().unwrap().len(), patched.len());
}

/// Claude Code at its prompt, its box holding `text`: the lines after the
/// first indented by two spaces.
fn box_screen(text: &str) -> String {
    let rule = "─".repeat(40);
    let text = text.replace('\n', "\n  ");
    format!("{rule}\n❯ {text}\n{rule}\n")
}

/// Claude Code's screen while it works: its answer so far, the working
/// line over the input box, the box.
fn working_screen(line: &str) -> String {
    let rule = "─".repeat(40);
    format!("⏺ Looking.\n\n{line}\n\n{rule}\n❯ \n{rule}\n")
}

/// A turn under way that already has a card: the session's topic, its
/// working agent, and the card the first sweep posted.
async fn a_live_turn() -> (World, String) {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("find the bug"), answer_line("Looking.")]);
    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (5s · ↓ 1.2k tokens)"),
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(
        sent.len(),
        2,
        "the desk's message and the live turn: {sent:?}"
    );
    let card = sent[1].2.to_string();
    assert!(card.contains("Looking.") && card.contains("Processing… (5s · ↓ 1.2k tokens)"));
    (w, "om_reply_2".to_owned())
}

/// A fold opened while the turn runs stays open as the card follows the
/// turn: the turn's new words show around it, a tap folds it mid-turn, and
/// it is still open in the finished turn. Once the turn's words leave it
/// no room, it folds itself, so the turn stays in view; tapped then, it
/// opens in the card's place and stays until it is folded.
#[tokio::test]
async fn a_fold_opened_while_the_turn_runs_stays_open() {
    let (w, live) = a_live_turn().await;
    let shown = |w: &World| {
        let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
        assert_eq!(id, live, "one card, changed in place");
        assert!(card.to_string().len() <= 30 * 1024);
        card
    };
    let tap = |value: Value| {
        let (job, toast) = w.bridge.accept(&push_click(OWNER, value));
        assert!(toast.is_none());
        job.expect("a tap on a card is a job")
    };
    let call = |n: usize| {
        [
            json!({ "type": "assistant", "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": format!("t{n}"), "name": "Bash",
                  "input": { "command": format!("check {n}") } }
            ] } }),
            json!({ "type": "user", "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": format!("t{n}"),
                  "content": format!("output of check {n}") }
            ] } }),
            answer_line(&format!("Step {n} done.")),
        ]
    };
    w.append("s-1", &call(1));
    w.bridge.sweep().await.unwrap();
    let closed = shown(&w);
    let lines = taps_of(&closed);
    assert_eq!(lines.len(), 1);
    assert!(!closed.to_string().contains("output of check 1"));

    let (root, job) = tap(lines[0].clone());
    w.bridge.work(&root, job).await.unwrap();
    assert!(shown(&w).to_string().contains("output of check 1"));

    // The turn goes on: each look keeps the fold open, with the new words
    // and the working line around it.
    for n in 2..5 {
        w.append("s-1", &call(n));
        w.herdr.set_screen(
            "xf-s1",
            &working_screen(&format!("✽ Processing… ({n}0s · ↓ 1.2k tokens)")),
        );
        w.bridge.sweep().await.unwrap();
        let card = shown(&w).to_string();
        assert!(card.contains("output of check 1"), "look {n}: still open");
        assert!(card.contains(&format!("Step {n} done.")) && card.contains(&format!("({n}0s")));
        assert!(
            !card.contains(&format!("output of check {n}")),
            "only that one"
        );
    }

    // A tap on the open line folds it while the turn runs, and it stays so.
    let fold = taps_of(&shown(&w))
        .into_iter()
        .find(|value| value["view"] == "Main")
        .expect("the open line folds");
    let (root, job) = tap(fold);
    w.bridge.work(&root, job).await.unwrap();
    assert!(!shown(&w).to_string().contains("output of check"));
    w.append("s-1", &call(5));
    w.bridge.sweep().await.unwrap();
    let card = shown(&w);
    assert!(card.to_string().contains("Step 5 done.") && !card.to_string().contains("output of"));

    // Open again, it stays open while the card has room for it.
    let (root, job) = tap(taps_of(&card)[2].clone());
    w.bridge.work(&root, job).await.unwrap();
    assert!(shown(&w).to_string().contains("output of check 3"));
    let filling = "A long account of what was found. ".repeat(60);
    for n in 6..9 {
        w.append("s-1", &[answer_line(&format!("Part {n}. {filling}"))]);
        w.bridge.sweep().await.unwrap();
        let card = shown(&w).to_string();
        assert!(card.contains("output of check 3") && card.contains(&format!("Part {n}.")));
    }
    // The turn's words fill the card: the fold gives way to them.
    let mut parts = 9;
    while shown(&w).to_string().contains("output of check 3") {
        assert!(parts < 40, "the card never filled");
        w.append("s-1", &[answer_line(&format!("Part {parts}. {filling}"))]);
        w.bridge.sweep().await.unwrap();
        parts += 1;
    }
    let card = shown(&w);
    let text = card.to_string();
    assert!(text.contains("Looking.") && text.contains(&format!("Part {}.", parts - 1)));
    assert!(text.contains("Processing…"), "the turn is still what shows");

    // Tapped now, a fold opens in the card's place, and stays through the
    // looks that follow and into the finished turn.
    let line = taps_of(&card)[0].clone();
    assert_eq!(line["view"]["Open"]["alone"], true);
    let (root, job) = tap(line);
    w.bridge.work(&root, job).await.unwrap();
    assert!(shown(&w).to_string().contains("output of check 1"));
    w.append("s-1", &[answer_line("Nearly there.")]);
    w.bridge.sweep().await.unwrap();
    assert!(shown(&w).to_string().contains("output of check 1"));
    w.herdr.set_status("xf-s1", "idle");
    w.append("s-1", &[answer_line("Found it."), turn_line()]);
    w.bridge.sweep().await.unwrap();
    let done = shown(&w);
    assert!(done.to_string().contains("output of check 1"));
    // Folding it brings the whole finished turn back.
    let fold = taps_of(&done)
        .into_iter()
        .find(|value| value["view"] == "Main")
        .expect("the open line folds");
    let (root, job) = tap(fold);
    w.bridge.work(&root, job).await.unwrap();
    let text = shown(&w).to_string();
    assert!(text.contains("Looking.") && text.contains("Found it."));
    assert!(!text.contains("output of check"));
    assert_eq!(w.feishu.sent.lock().unwrap().len(), 2, "still one card");
}

/// The turn under way shows as the terminal draws it, in one card that
/// changes in place: with the screen while the log is still, through a
/// restart, and into the finished turn.
#[tokio::test]
async fn a_turn_under_way_follows_the_screen_and_ends_in_place() {
    let (w, live) = a_live_turn().await;
    let last_patch = |w: &World| w.feishu.patched.lock().unwrap().last().cloned().unwrap();

    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (7s · ↓ 1.4k tokens)"),
    );
    w.bridge.sweep().await.unwrap();
    let (id, card) = last_patch(&w);
    assert_eq!(id, live);
    assert!(
        card.to_string().contains("(7s · ↓ 1.4k tokens)"),
        "the log was still"
    );
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.patched.lock().unwrap().len(),
        1,
        "unchanged, untouched"
    );

    // The bridge restarts: the log is read again, the same card changes.
    w.bridge.tails.lock().await.clear();
    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (9s · ↓ 1.6k tokens)"),
    );
    w.bridge.sweep().await.unwrap();
    assert_eq!(last_patch(&w).0, live);

    w.herdr.set_status("xf-s1", "idle");
    w.append("s-1", &[answer_line("Found it."), turn_line()]);
    w.bridge.sweep().await.unwrap();
    let (id, card) = last_patch(&w);
    let card = card.to_string();
    assert_eq!(id, live);
    assert!(card.contains("Found it.") && card.contains("✻ ") && !card.contains("Processing"));
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        2,
        "nothing posted anew"
    );
    assert!(w.bridge.topic("om_root").unwrap().live.is_none());
}

/// The session went on at the desk while the bridge was off: started
/// again, the topic shows where the session stands, the last message and
/// its turn, and not the turns between, which Claude Code keeps. From then
/// on everything posts as it comes.
#[tokio::test]
async fn after_a_restart_a_topic_shows_only_where_its_session_stands() {
    let mut w = world();
    w.with_topic("om_root", "s-1");
    w.log(
        "s-1",
        &[user_line("first"), answer_line("One."), turn_line()],
    );
    w.bridge.sweep().await.unwrap();
    let before = w.feishu.sent.lock().unwrap().len();
    assert_eq!(before, 2, "the desk's message and its turn");

    w.restart();
    w.append(
        "s-1",
        &[
            user_line("second at the desk"),
            answer_line("Two."),
            turn_line(),
            user_line("third at the desk"),
            answer_line("Three."),
            turn_line(),
        ],
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the last message and its turn: {sent:?}");
    assert!(sent[0].2.to_string().contains("third at the desk"));
    assert!(sent[1].2.to_string().contains("Three."));
    assert!(!sent.iter().any(|(_, _, c)| {
        let card = c.to_string();
        card.contains("second at the desk") || card.contains("Two.")
    }));
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!((topic.shown, topic.caught_up), (9, true));

    w.append(
        "s-1",
        &[
            user_line("fourth"),
            answer_line("Four."),
            turn_line(),
            user_line("fifth"),
            answer_line("Five."),
            turn_line(),
        ],
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before + 2..].to_vec();
    assert_eq!(sent.len(), 4, "both messages and both turns: {sent:?}");
    assert!(sent[1].2.to_string().contains("Four."));
}

/// A turn whose card was live when the bridge stopped ends in that card
/// once it starts again, though more came after it; the turns between it
/// and the last are not posted.
#[tokio::test]
async fn after_a_restart_a_live_card_still_ends_in_place() {
    let (mut w, live) = a_live_turn().await;
    w.restart();
    w.herdr.set_status("xf-s1", "idle");
    w.append(
        "s-1",
        &[
            answer_line("Found it."),
            turn_line(),
            user_line("now fix it"),
            answer_line("Fixing."),
            turn_line(),
            user_line("and test it"),
            answer_line("All pass."),
            turn_line(),
        ],
    );
    w.bridge.sweep().await.unwrap();
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(id, live);
    assert!(card.to_string().contains("Found it."));
    let sent = w.feishu.sent.lock().unwrap()[2..].to_vec();
    assert_eq!(sent.len(), 2, "the last message and its turn: {sent:?}");
    assert!(sent[0].2.to_string().contains("and test it"));
    assert!(sent[1].2.to_string().contains("All pass."));
    assert!(
        !sent
            .iter()
            .any(|(_, _, c)| c.to_string().contains("Fixing."))
    );
    assert!(w.bridge.topic("om_root").unwrap().live.is_none());
}

/// Still for an hour when the bridge starts again, the session shows
/// nothing of what it did meanwhile, not even its last turn; what comes
/// next posts as ever.
#[tokio::test]
async fn after_a_restart_a_session_still_for_an_hour_shows_nothing() {
    let mut w = world();
    w.with_topic("om_root", "s-1");
    w.log(
        "s-1",
        &[user_line("first"), answer_line("One."), turn_line()],
    );
    w.bridge.sweep().await.unwrap();
    let before = w.feishu.sent.lock().unwrap().len();

    w.restart();
    w.append(
        "s-1",
        &[
            user_line("second at the desk"),
            answer_line("Two."),
            turn_line(),
        ],
    );
    w.still_for("s-1", QUIET_AFTER + Duration::from_secs(60));
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before,
        "nothing posted"
    );
    assert_eq!(w.bridge.topic("om_root").unwrap().shown, 6);

    w.append(
        "s-1",
        &[user_line("third"), answer_line("Three."), turn_line()],
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the new message and its turn: {sent:?}");
    assert!(sent[1].2.to_string().contains("Three."));
}

/// A live card from before the stop still ends in place, however long ago
/// its turn ended.
#[tokio::test]
async fn after_a_restart_a_live_card_ends_though_the_session_is_long_still() {
    let (mut w, live) = a_live_turn().await;
    w.restart();
    w.herdr.set_status("xf-s1", "idle");
    w.append(
        "s-1",
        &[
            answer_line("Found it."),
            turn_line(),
            user_line("now fix it"),
            answer_line("Fixed."),
            turn_line(),
        ],
    );
    w.still_for("s-1", QUIET_AFTER * 3);
    w.bridge.sweep().await.unwrap();
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(id, live);
    assert!(card.to_string().contains("Found it."));
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        2,
        "nothing posted anew"
    );
}

/// A turn under way is where the session stands, however long its log has
/// been still (one long call): it shows live.
#[tokio::test]
async fn after_a_restart_a_turn_under_way_shows_though_its_log_is_still() {
    let mut w = world();
    w.with_topic("om_root", "s-1");
    w.log(
        "s-1",
        &[user_line("first"), answer_line("One."), turn_line()],
    );
    w.bridge.sweep().await.unwrap();
    let before = w.feishu.sent.lock().unwrap().len();

    w.restart();
    w.append(
        "s-1",
        &[user_line("build it at the desk"), answer_line("Building.")],
    );
    w.still_for("s-1", QUIET_AFTER * 2);
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (5s · ↓ 1.2k tokens)"),
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the message and the live turn: {sent:?}");
    assert!(sent[0].2.to_string().contains("build it at the desk"));
    let card = sent[1].2.to_string();
    assert!(card.contains("Building.") && card.contains("Processing…"));
}

/// A call under way shows behind a dot as what it is doing, and for how
/// long, as the terminal draws it; the finished turn keeps no dot.
#[tokio::test]
async fn a_call_under_way_shows_what_it_is_doing() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    let call = json!({ "type": "assistant", "timestamp": "2026-11-23T09:00:00.000Z",
        "message": { "role": "assistant", "content": [
        { "type": "tool_use", "id": "toolu_1", "name": "Bash",
          "input": { "command": "cargo test", "description": "Run the tests" } }
    ] } });
    w.log("s-1", &[user_line("run the tests"), call]);
    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Testing… (5s)"));
    w.bridge.sweep().await.unwrap();
    let posted = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(
        posted.contains("<font color='grey'>●</font> Running the tests · ")
            && posted.contains("⎿ $ cargo test"),
        "{posted}"
    );
    let last_patch = |w: &World| {
        w.feishu
            .patched
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .to_string()
    };

    w.herdr.set_status("xf-s1", "idle");
    let done = json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "toolu_1", "content": "ok" }
    ] } });
    w.append("s-1", &[done, answer_line("Green."), turn_line()]);
    w.bridge.sweep().await.unwrap();
    let ended = last_patch(&w);
    assert!(
        ended.contains("Ran 1 shell command") && !ended.contains('●'),
        "{ended}"
    );
}

/// Claude Code's screen while a step is under way, with its colours: the
/// model's words, the step behind its grey dot with its command under it,
/// the working line, the box.
fn stepping_screen(title: &str, command: &str) -> String {
    let grey = "\u{1b}[0m\u{1b}[38;2;153;153;153m";
    let white = "\u{1b}[0m\u{1b}[38;2;255;255;255m";
    let reset = "\u{1b}[0m";
    let rule = "─".repeat(60);
    [
        format!("{white}● {reset}Fetching them now."),
        String::new(),
        format!("{grey}● {reset}{title}"),
        format!("{grey}  ⎿  $ {command}{reset}"),
        String::new(),
        "✽ Processing… (9s · ↓ 1.4k tokens)".to_owned(),
        String::new(),
        format!("{grey}{rule}{reset}"),
        "❯ ".to_owned(),
        format!("{grey}{rule}{reset}"),
    ]
    .join("\n")
}

/// Claude Code 2.1.333 writes a call to its log when the call ends, so the
/// step under way is on its screen only. The card shows it from there, over
/// the working line; once the log holds the call, the card draws it from
/// the log, and the next step from the screen.
#[tokio::test]
async fn a_step_the_log_does_not_hold_yet_shows_from_the_screen() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log(
        "s-1",
        &[
            user_line("fetch the shots"),
            answer_line("Fetching them now."),
        ],
    );
    w.herdr.set_screen(
        "xf-s1",
        &stepping_screen(
            "Downloading four screenshots · 6s",
            "curl -sO https://example.com/a.png (7s)",
        ),
    );
    w.bridge.sweep().await.unwrap();
    let posted = w.feishu.sent.lock().unwrap().last().unwrap().clone();
    let card = posted.2.to_string();
    assert!(
        card.contains("<font color='grey'>●</font> Downloading four screenshots · 6s")
            && card.contains("⎿ $ curl -sO https://example.com/a.png (7s)")
            && card.contains("Processing… (9s · ↓ 1.4k tokens)"),
        "{card}"
    );
    let last_patch = |w: &World| {
        w.feishu
            .patched
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .to_string()
    };

    // The call ended and is in the log; the next one runs.
    let call = json!({ "type": "assistant", "timestamp": "2026-12-01T09:00:00.000Z",
        "message": { "role": "assistant", "content": [
        { "type": "tool_use", "id": "toolu_1", "name": "Bash",
          "input": { "command": "curl -sO https://example.com/a.png", "description": "Download four screenshots" } }
    ] } });
    let done = json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "toolu_1", "content": "ok" }
    ] } });
    w.append("s-1", &[call, done]);
    w.herdr.set_screen(
        "xf-s1",
        &stepping_screen("Listing what came · 2s", "ls shots (2s)"),
    );
    w.bridge.sweep().await.unwrap();
    let next = last_patch(&w);
    assert!(
        next.contains("Ran 1 shell command")
            && next.contains("<font color='grey'>●</font> Listing what came · 2s")
            && next.contains("⎿ $ ls shots (2s)")
            && !next.contains("<font color='grey'>●</font> Downloading"),
        "{next}"
    );

    // The model thinks, and the terminal still draws the finished call as
    // its last step, for as long as it thinks. The log has the call, so the
    // card draws it once, as the step it still is on the screen.
    w.herdr.set_screen(
        "xf-s1",
        &stepping_screen(
            "Downloading four screenshots",
            "curl -sO https://example.com/a.png",
        ),
    );
    w.bridge.sweep().await.unwrap();
    let thinking = last_patch(&w);
    assert!(
        thinking.contains("<font color='grey'>●</font> Downloading four screenshots")
            && thinking.contains("⎿ $ curl -sO https://example.com/a.png")
            && thinking.matches("Downloading four screenshots").count() == 1
            && !thinking.contains("Ran 1 shell command"),
        "{thinking}"
    );

    // Its words come next on the screen, before the log has them: the step
    // is over there, and the card folds it.
    let screen = stepping_screen("", "");
    let words_only: Vec<&str> = screen
        .split('\n')
        .enumerate()
        .filter(|(row, _)| !(2..4).contains(row))
        .map(|(_, line)| line)
        .collect();
    w.herdr.set_screen("xf-s1", &words_only.join("\n"));
    w.bridge.sweep().await.unwrap();
    let after = last_patch(&w);
    assert!(
        after.contains("Ran 1 shell command") && !after.contains("<font color='grey'>●</font>"),
        "{after}"
    );
}

/// Claude Code's screen while the steps in `blocks` are on it, each a block
/// of lines with its colours, over the working line and the box.
fn screen_with(blocks: &[Vec<String>]) -> String {
    let grey = "\u{1b}[0m\u{1b}[38;2;153;153;153m";
    let white = "\u{1b}[0m\u{1b}[38;2;255;255;255m";
    let reset = "\u{1b}[0m";
    let rule = "─".repeat(60);
    let mut lines = vec![format!("{white}● {reset}Reading the guide."), String::new()];
    for block in blocks {
        lines.extend(block.iter().cloned());
        lines.push(String::new());
    }
    lines.extend([
        "✽ Processing… (9s · ↓ 1.4k tokens)".to_owned(),
        String::new(),
        format!("{grey}{rule}{reset}"),
        "❯ ".to_owned(),
        format!("{grey}{rule}{reset}"),
    ]);
    lines.join("\n")
}

/// A step's block behind a dot in `color` (`38;2;…`), with a line under it.
fn block(color: &str, title: &str, under: &str) -> Vec<String> {
    let dot = format!("\u{1b}[0m\u{1b}[{color}m");
    let grey = "\u{1b}[0m\u{1b}[38;2;153;153;153m";
    let reset = "\u{1b}[0m";
    vec![
        format!("{dot}● {reset}{title}"),
        format!("{grey}  ⎿  {under}{reset}"),
    ]
}

const RUNNING: &str = "38;2;153;153;153";
const ENDED: &str = "38;2;78;186;101";

/// A call to Claude Code's web-fetch agent made with a shell command, in
/// the order Claude Code 2.1.335 logs them: each as it starts.
fn fetch_and_list() -> [Value; 2] {
    [
        json!({ "type": "assistant", "timestamp": "2026-12-03T09:00:00.000Z",
            "message": { "id": "m1", "role": "assistant", "content": [
            { "type": "tool_use", "id": "toolu_f", "name": "Agent",
              "input": { "description": "Read the heading guide", "subagent_type": "web-fetch",
                         "prompt": "Read https://example.com/guide/headings and list its rules." } }
        ] } }),
        json!({ "type": "assistant", "timestamp": "2026-12-03T09:00:01.000Z",
            "message": { "id": "m1", "role": "assistant", "content": [
            { "type": "tool_use", "id": "toolu_l", "name": "Bash",
              "input": { "command": "ls guide", "description": "List the guide's pages" } }
        ] } }),
    ]
}

fn fetched() -> Value {
    json!({ "type": "user", "toolUseResult": { "status": "completed", "agentType": "web-fetch",
        "content": [{ "type": "text", "text": "Headings use sentence case." }],
        "totalDurationMs": 8123, "totalTokens": 12956, "totalToolUseCount": 2 },
        "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "toolu_f",
            "content": [{ "type": "text", "text": "Headings use sentence case." }] }] } })
}

fn listed() -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "toolu_l", "content": "headings.md\nlists.md" }
    ] } })
}

/// A fetch made together with a shell command runs on a line of its own,
/// as the terminal draws the two: both under way at once, each behind its
/// dot, then each done as it ends. Once the turn is over, the fetch's line
/// says what came back and the commands fold into theirs.
#[tokio::test]
async fn a_fetch_runs_on_its_own_line_beside_a_command() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    let fetching_line = "<font color='grey'>●</font> **Fetch**(https://example.com/guide/headings)";
    // Both are on the screen before the log holds them: both show from it.
    w.log(
        "s-1",
        &[
            user_line("read the guide"),
            answer_line("Reading the guide."),
        ],
    );
    let both = screen_with(&[
        block(
            RUNNING,
            "Fetch(https://example.com/guide/headings)",
            "Fetching…",
        ),
        block(RUNNING, "Listing the guide's pages", "$ ls guide"),
    ]);
    w.herdr.set_screen("xf-s1", &both);
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    let fetch_at =
        card.find("<font color='grey'>●</font> Fetch(https://example.com/guide/headings)");
    let list_at = card.find("<font color='grey'>●</font> Listing the guide's pages");
    assert!(
        fetch_at
            .zip(list_at)
            .is_some_and(|(fetch, list)| fetch < list)
            && card.contains("⎿ Fetching…")
            && card.contains("⎿ $ ls guide"),
        "{card}"
    );
    let last_patch = |w: &World| {
        w.feishu
            .patched
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .to_string()
    };

    // Now the log holds both: each is drawn from it, once.
    w.append("s-1", &fetch_and_list());
    w.bridge.sweep().await.unwrap();
    let both_logged = last_patch(&w);
    assert!(
        both_logged.contains(fetching_line)
            && both_logged.contains("⎿ Fetching…")
            && both_logged.contains("<font color='grey'>●</font> Listing the guide's pages")
            && both_logged.contains("⎿ $ ls guide")
            && both_logged.matches("example.com/guide/headings").count() == 1,
        "{both_logged}"
    );

    // The fetch comes back first; the command runs on.
    w.append("s-1", &[fetched()]);
    w.herdr.set_screen(
        "xf-s1",
        &screen_with(&[
            block(
                ENDED,
                "Fetch(https://example.com/guide/headings)",
                "Received 27 bytes",
            ),
            block(RUNNING, "Listing the guide's pages", "$ ls guide"),
        ]),
    );
    w.bridge.sweep().await.unwrap();
    let back = last_patch(&w);
    assert!(
        back.contains("<font color='green'>●</font> **Fetch**(https://example.com/guide/headings)")
            && back.contains("⎿ Received 27 bytes")
            && !back.contains("Headings use sentence case.")
            && back.contains("<font color='grey'>●</font> Listing the guide's pages"),
        "{back}"
    );

    // The command ends, another follows it, and the turn is over.
    let count = json!({ "type": "assistant", "message": { "role": "assistant", "content": [
        { "type": "tool_use", "id": "toolu_c", "name": "Bash",
          "input": { "command": "wc -l guide/*.md", "description": "Count the lines" } }
    ] } });
    let counted = json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "toolu_c", "content": "12 total" }
    ] } });
    w.append(
        "s-1",
        &[
            listed(),
            count,
            counted,
            answer_line("Sentence case."),
            turn_line(),
        ],
    );
    w.herdr.set_status("xf-s1", "idle");
    w.bridge.sweep().await.unwrap();
    let done = last_patch(&w);
    assert!(
        done.contains("<font color='green'>●</font> **Fetch**(https://example.com/guide/headings)")
            && done.contains("⎿ Received 27 bytes")
            && done.contains("Ran 2 shell commands")
            && done.contains("Sentence case.")
            && !done.contains("<font color='grey'>●</font>"),
        "{done}"
    );
}

/// The command made with a fetch ends first: the terminal draws it done
/// under the fetch, which runs on, and the card does the same.
#[tokio::test]
async fn a_fetch_runs_on_after_the_command_made_with_it() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    let [fetch, list] = fetch_and_list();
    w.log(
        "s-1",
        &[
            user_line("read the guide"),
            answer_line("Reading the guide."),
            fetch,
            list,
            listed(),
        ],
    );
    w.herdr.set_screen(
        "xf-s1",
        &screen_with(&[
            block(
                RUNNING,
                "Fetch(https://example.com/guide/headings)",
                "Fetching…",
            ),
            block(ENDED, "List the guide's pages", "headings.md"),
        ]),
    );
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(
        card.contains("<font color='grey'>●</font> **Fetch**(https://example.com/guide/headings)")
            && card.contains("⎿ Fetching…")
            && card.contains("Ran 1 shell command")
            && card.matches("<font color='grey'>●</font>").count() == 1,
        "{card}"
    );
}

/// With no working line on the screen, nothing moves at the desk: the dot
/// holds still, and the card is left alone between sweeps.
#[tokio::test]
async fn a_call_under_way_holds_still_with_no_working_line() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    // A described call would read as what it is doing, for how long; with
    // nothing moving on the screen, its time doesn't tick in the card.
    let call = json!({ "type": "assistant", "timestamp": "2026-11-23T09:00:00.000Z",
        "message": { "role": "assistant", "content": [
        { "type": "tool_use", "id": "toolu_1", "name": "Bash",
          "input": { "command": "cargo test", "description": "Run the tests" } }
    ] } });
    w.log("s-1", &[user_line("run the tests"), call]);
    w.herdr.set_screen("xf-s1", "⏺ Bash(cargo test)\n");
    w.bridge.sweep().await.unwrap();
    let posted = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(posted.contains("<font color='grey'>●</font> Running 1 shell command…"));
    w.bridge.sweep().await.unwrap();
    let settled = w.feishu.patched.lock().unwrap().len();
    w.bridge.sweep().await.unwrap();
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.patched.lock().unwrap().len(), settled);
}

/// Feishu refuses to change the card: the finished turn is posted anew and
/// the stale card taken back, so nothing of it is lost.
#[tokio::test]
async fn a_refused_change_posts_the_finished_turn_anew() {
    let (w, live) = a_live_turn().await;
    w.feishu
        .refusing_patches
        .store(true, std::sync::atomic::Ordering::Relaxed);
    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (7s · ↓ 1.4k tokens)"),
    );
    for _ in 1..super::LIVE_REFUSALS {
        w.bridge.sweep().await.unwrap();
        assert!(!w.bridge.topic("om_root").unwrap().live.unwrap().stuck);
    }
    w.bridge.sweep().await.unwrap();
    assert!(w.bridge.topic("om_root").unwrap().live.unwrap().stuck);

    w.herdr.set_status("xf-s1", "idle");
    w.append("s-1", &[answer_line("Found it.")]);
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 3);
    let card = sent[2].2.to_string();
    assert!(card.contains("Looking.") && card.contains("Found it."));
    assert_eq!(*w.feishu.recalled.lock().unwrap(), [live]);
}

/// Feishu fails one change ("Server Internal Error"): the next look tries
/// again, and the card goes on following the turn.
#[tokio::test]
async fn a_change_that_fails_once_is_tried_again() {
    let (w, live) = a_live_turn().await;
    let refusing = |on| {
        w.feishu
            .refusing_patches
            .store(on, std::sync::atomic::Ordering::Relaxed)
    };
    refusing(true);
    w.herdr.set_screen(
        "xf-s1",
        &working_screen("✽ Processing… (7s · ↓ 1.4k tokens)"),
    );
    w.bridge.sweep().await.unwrap();
    refusing(false);
    w.bridge.sweep().await.unwrap();
    let topic = w.bridge.topic("om_root").unwrap().live.unwrap();
    assert!(!topic.stuck && topic.refusals == 0);
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(id, live);
    assert!(card.to_string().contains("(7s · ↓ 1.4k tokens)"));
}

/// Stopped before any answer, the turn leaves nothing in the terminal; its
/// card is taken back too.
#[tokio::test]
async fn a_turn_stopped_before_its_answer_takes_its_card_back() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("find the bug")]);
    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Thinking… (2s)"));
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert!(
        sent.last()
            .unwrap()
            .2
            .to_string()
            .contains("Thinking… (2s)")
    );
    let live = format!("om_reply_{}", sent.len());

    w.herdr.set_status("xf-s1", "idle");
    w.bridge.sweep().await.unwrap();
    assert_eq!(*w.feishu.recalled.lock().unwrap(), [live]);
    assert!(w.bridge.topic("om_root").unwrap().live.is_none());
}

/// A log line that ends a turn: "✻ … for 4s", which an older reader dropped.
fn turn_line() -> Value {
    json!({"type": "system", "subtype": "turn_duration", "durationMs": 4000, "uuid": "t"})
}

/// The shared rules changed and the same log reads as more entries: what
/// the topic showed is not posted again, and what came while the bridge
/// was down still is.
#[tokio::test]
async fn a_topic_counted_by_an_older_reader_posts_only_what_it_had_not() {
    let w = world();
    let session_id = "0b7e1c2a-5d4f-4e3a-9b8c-1a2b3c4d5e6f";
    w.with_topic("om_root", session_id);
    let log = w.log(
        session_id,
        &[user_line("rename it"), answer_line("Renamed."), turn_line()],
    );
    // Shown in full by a reader that saw two entries there, not three.
    let read = std::fs::metadata(&log).unwrap().len();
    w.bridge.update(|s| {
        let topic = s.topics.get_mut("om_root").unwrap();
        (topic.shown, topic.reader, topic.shown_at, topic.caught_up) = (2, 0, read, true);
    });
    // Then, while the bridge was down, a message at the desk and its turn.
    w.append(
        session_id,
        &[
            user_line("typed at the desk"),
            answer_line("Sure."),
            turn_line(),
        ],
    );
    let before = w.feishu.sent.lock().unwrap().len();

    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the desk's message and its turn: {sent:?}");
    assert!(sent[0].2.to_string().contains("typed at the desk"));
    assert!(sent[1].2.to_string().contains("Sure."));
    assert!(sent[1].2.to_string().contains("✻ "));
    assert!(
        !sent
            .iter()
            .any(|(_, _, c)| c.to_string().contains("Renamed."))
    );
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!(
        (topic.shown, topic.reader, topic.caught_up),
        (6, *READER, true)
    );
}

/// Counted while a turn was under way: that turn posts once it ends.
#[tokio::test]
async fn a_topic_counted_mid_turn_by_an_older_reader_posts_that_turn() {
    let w = world();
    let session_id = "0b7e1c2a-5d4f-4e3a-9b8c-1a2b3c4d5e70";
    w.with_topic("om_root", session_id);
    let log = w.log(
        session_id,
        &[
            user_line("rename it"),
            answer_line("Renamed."),
            turn_line(),
            user_line("and the tests"),
            answer_line("Running them…"),
        ],
    );
    let read = std::fs::metadata(&log).unwrap().len();
    w.bridge.update(|s| {
        let topic = s.topics.get_mut("om_root").unwrap();
        (topic.shown, topic.reader, topic.shown_at, topic.caught_up) = (3, 0, read, false);
    });
    w.append(session_id, &[answer_line("All pass."), turn_line()]);
    let before = w.feishu.sent.lock().unwrap().len();

    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    // The desk's message went out when it was typed.
    assert_eq!(sent.len(), 1, "the whole turn: {sent:?}");
    let turn = sent[0].2.to_string();
    assert!(turn.contains("Running them…") && turn.contains("All pass."));
    assert!(!turn.contains("Renamed.") && !turn.contains("and the tests"));
}

#[test]
fn pieces_wait_for_a_running_turn() {
    use crate::transcript::{Entry, Transcript};
    let entry = |kind, text: &str| Entry::new(kind, text);
    let transcript = Transcript {
        title: None,
        entries: vec![
            entry(EntryKind::User, "a"),
            entry(EntryKind::Assistant, "b"),
            entry(EntryKind::User, "c"),
            entry(EntryKind::Assistant, "d"),
        ],
        run: Default::default(),
        queued: vec![],
        taken_back_messages: 0,
        background: vec![],
        call: Default::default(),
    };
    let from_topic: BTreeSet<usize> = [0].into();
    let (pieces, shown) = super::pieces(&transcript, 0, &from_topic, false);
    assert_eq!(shown, 3, "the last run is still being written");
    assert_eq!(pieces.len(), 2);
    assert!(matches!(&pieces[1], Piece::Typed { at: 2, text } if text == "c"));
    let (rest, shown) = super::pieces(&transcript, 3, &from_topic, true);
    assert_eq!((rest.len(), shown), (1, 4));
}

/// Turns the real logs named in `XF_LOGS` (one path a line) into the cards a
/// topic would get, and checks each one fits in a Feishu message:
/// `XF_LOGS=… cargo test real_cards -- --ignored --nocapture`.
#[test]
#[ignore = "reads the real logs named in XF_LOGS"]
fn real_cards() {
    let paths = std::env::var("XF_LOGS").unwrap_or_default();
    let (mut cards, mut heaviest, mut opened) = (0, 0, 0);
    for path in paths.lines().filter(|p| !p.is_empty()) {
        let mut scanner = Scanner::default();
        scanner.feed(&std::fs::read(path).expect("a readable log"));
        let Some(transcript) = scanner.finish() else {
            continue;
        };
        let (pieces, _) = super::pieces(&transcript, 0, &BTreeSet::new(), true);
        for piece in pieces {
            let Piece::Turn { run, .. } = piece else {
                continue;
            };
            // One card a turn: in its main view, and with each of its
            // folds open, on every page of what the fold holds.
            let card_at = |view: TurnView| {
                render::turn_card(
                    "om_root",
                    0,
                    &run,
                    Vec::new(),
                    view,
                    &render::Progress::Ended,
                )
            };
            let main = card_at(TurnView::Main);
            let mut views: Vec<(TurnView, Value)> = vec![(TurnView::Main, main.clone())];
            for tap in taps_of(&main) {
                let mut next = Some(tap);
                while let Some(tap) = next {
                    let view: TurnView = serde_json::from_value(tap["view"].clone()).unwrap();
                    let card = card_at(view);
                    next = button_value(&card, "Next ›");
                    views.push((view, card));
                }
            }
            for (view, card) in views {
                let weight = card.to_string().len();
                assert!(
                    weight <= 30 * 1024,
                    "{path}: a card of {weight} bytes ({view:?})"
                );
                let count = render::element_count(card["body"]["elements"].as_array().unwrap());
                assert!(count <= 200, "{path}: {count} elements ({view:?})");
                heaviest = heaviest.max(weight);
                opened += 1;
            }
            cards += 1;
        }
    }
    println!("{cards} cards in {opened} views, the heaviest {heaviest} bytes");

    // Each log as an earlier conversation's card: wherever it stands, and
    // with each fold it shows open, on every page of what the fold holds.
    let (mut views, mut heaviest) = (0, 0);
    for path in paths.lines().filter(|p| !p.is_empty()) {
        let mut scanner = Scanner::default();
        scanner.feed(&std::fs::read(path).expect("a readable log"));
        let Some(transcript) = scanner.finish() else {
            continue;
        };
        let exchanges = render::exchanges("om_root", &transcript.entries);
        let mut spots = vec![None];
        for (e, x) in exchanges.iter().enumerate() {
            spots
                .extend((0..x.pages.len()).map(|p| Some((e, crate::state::HistoryPage::Words(p)))));
        }
        for spot in spots {
            let card = render::history_card("om_root", &exchanges, spot);
            let mut shown = vec![(spot, card.clone())];
            for tap in taps_of(&card) {
                let mut next = Some(tap);
                while let Some(tap) = next {
                    let spot: Option<render::Spot> =
                        serde_json::from_value(tap["history"].clone()).unwrap();
                    let card = render::history_card("om_root", &exchanges, spot);
                    next = button_value(&card, "Next ›");
                    shown.push((spot, card));
                }
            }
            for (spot, card) in shown {
                let weight = card.to_string().len();
                assert!(
                    weight <= 30 * 1024,
                    "{path}: a history card of {weight} bytes ({spot:?})"
                );
                let count = render::element_count(card["body"]["elements"].as_array().unwrap());
                assert!(count <= 200, "{path}: {count} elements ({spot:?})");
                heaviest = heaviest.max(weight);
                views += 1;
            }
        }
    }
    println!("history cards in {views} views, the heaviest {heaviest} bytes");
}

// ---- An earlier session, carried on in a new topic -------------------------

const EARLIER: &str = "e4a1b2c3-0000-4000-8000-00000000000e";

/// A session that ran in the `work` folder: `exchanges` questions and answers.
fn earlier_session(w: &World, id: &str, exchanges: usize) {
    let cwd = w.work_dir();
    let mut lines = Vec::new();
    for n in 1..=exchanges {
        let mut question = user_line(&format!("question {n}"));
        question["cwd"] = json!(cwd);
        lines.push(question);
        lines.push(answer_line(&format!("answer {n}")));
    }
    w.log(id, &lines);
}

/// Claude Code's record that a process of it runs this session: this test
/// process stands in for it.
fn open_elsewhere(w: &World, id: &str) {
    open_elsewhere_as(w, id, "idle");
}

fn open_elsewhere_as(w: &World, id: &str, status: &str) {
    claude_record(w, std::process::id(), id, status);
}

/// Claude Code's record of one of its processes, as it writes it.
fn claude_record(w: &World, pid: u32, id: &str, status: &str) {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let started = stat
        .rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_owned();
    let dir = w.dir.join("claude/sessions");
    std::fs::create_dir_all(&dir).unwrap();
    let record = json!({ "pid": pid, "sessionId": id, "procStart": started, "name": "desk-tab", "status": status });
    std::fs::write(dir.join(format!("{pid}.json")), record.to_string()).unwrap();
}

#[tokio::test]
async fn resume_lists_the_folders_sessions_to_pick_from() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 2);
    w.mention("om_root", "//resume").await;
    let card = w.feishu.texts().last().unwrap().clone();
    assert!(
        card.contains("question 1") && card.contains(EARLIER),
        "{card}"
    );
    // The list is the answer.
    assert!(w.feishu.marks_on("om_root").is_empty());
}

/// The picked session goes on in the topic: its conversation so far in one
/// card, folded between its first and last exchange, and what comes next
/// as usual.
#[tokio::test]
async fn a_picked_session_carries_on_with_its_history_in_one_card() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 5);
    w.mention("om_root", "//resume").await;
    let before = w.feishu.sent.lock().unwrap().len();
    let pick = Job::Resume {
        session_id: EARLIER.into(),
    };
    w.bridge.work("om_root", pick).await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 1, "one card: {sent:?}");
    let card = sent[0].2.to_string();
    assert!(card.contains("question 1") && card.contains("answer 5"));
    assert!(!card.contains("question 3"), "the middle is folded");
    assert!(card.contains("Exchanges 2–4"));
    let history = format!("om_reply_{}", before + 1);
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!((topic.session_id.as_str(), topic.shown), (EARLIER, 10));

    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before + 1,
        "nothing old again"
    );
    w.append(EARLIER, &[user_line("question 6"), answer_line("answer 6")]);
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before + 1..].to_vec();
    assert_eq!(sent.len(), 2, "the desk's message and its turn: {sent:?}");

    // One exchange a tap, in place.
    w.bridge
        .work(
            "om_root",
            Job::Page {
                spot: Some((1, crate::state::HistoryPage::Words(0))),
            },
        )
        .await
        .unwrap();
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    let card = card.to_string();
    assert_eq!(id, history);
    assert!(card.contains("question 2") && card.contains("2 of 5"));
    assert!(card.contains("‹ Previous") && card.contains("Next ›") && card.contains("Fold"));
    // After a restart the card is paged from the log, as it stood.
    w.bridge.histories.lock().unwrap().clear();
    w.bridge
        .work(
            "om_root",
            Job::Page {
                spot: Some((4, crate::state::HistoryPage::Words(0))),
            },
        )
        .await
        .unwrap();
    let card = w
        .feishu
        .patched
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .to_string();
    assert!(card.contains("5 of 5") && !card.contains("question 6"));
    w.bridge
        .work("om_root", Job::Page { spot: None })
        .await
        .unwrap();
    let card = w
        .feishu
        .patched
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .to_string();
    assert!(!card.contains("of 5") && card.contains("Exchanges 2–4"));
}

/// A run of tools in an earlier conversation's card is one line. Its calls
/// and output are not in the card until the line is tapped; then they show
/// between the first exchange and the last.
#[tokio::test]
async fn a_history_cards_fold_opens_on_its_output() {
    let w = world_with_default();
    let mut question = user_line("question 1");
    question["cwd"] = json!(w.work_dir());
    w.log(
        EARLIER,
        &[
            question,
            json!({ "type": "assistant", "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "git status" } }
            ] } }),
            json!({ "type": "user", "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": "t1", "content": "nothing to commit" }
            ] } }),
            answer_line("answer 1"),
            user_line("question 2"),
            answer_line("answer 2"),
        ],
    );
    w.mention("om_root", "//resume e4a1b2c3").await;
    let sent = w.feishu.sent.lock().unwrap().last().cloned().unwrap().2;
    let card = sent.to_string();
    assert!(card.contains("Ran 1 shell command") && card.contains("answer 2"));
    assert!(!card.contains("nothing to commit") && !card.contains("git status"));

    let lines = taps_of(&sent);
    assert_eq!(lines.len(), 1);
    let (job, _) = w.bridge.accept(&push_click(OWNER, lines[0].clone()));
    let (root, job) = job.expect("a tap on a run's line is a job");
    w.bridge.work(&root, job).await.unwrap();
    let patched = || w.feishu.patched.lock().unwrap().last().unwrap().1.clone();
    // It opens under its line, between the question and the answer.
    let opened = patched();
    let card = opened.to_string();
    assert!(card.contains("nothing to commit") && card.contains("Bash  git status"));
    let (line, output, answer) = (
        card.find("Ran 1 shell command").unwrap(),
        card.find("nothing to commit").unwrap(),
        card.find("answer 1").unwrap(),
    );
    assert!(line < output && output < answer, "{card}");
    assert!(card.contains("question 1") && card.contains("answer 2"));
    let open = crate::state::HistoryPage::Open {
        open: 0,
        page: 0,
        back: None,
    };
    let spot = w.bridge.topic("om_root").unwrap().history.unwrap().spot;
    assert_eq!(spot, Some((0, open)));

    // A tap on the open line folds it: the card is as it was posted.
    let fold = taps_of(&opened);
    assert_eq!(fold, [json!({ "topic": "om_root", "history": null })]);
    let (job, _) = w.bridge.accept(&push_click(OWNER, fold[0].clone()));
    let (root, job) = job.expect("a tap on the open line is a job");
    w.bridge.work(&root, job).await.unwrap();
    assert_eq!(patched(), sent);
    assert_eq!(
        w.bridge.topic("om_root").unwrap().history.unwrap().spot,
        None
    );

    // A card posted before a tap opened one fold asks for a page of the
    // exchange's whole output: it is drawn again with lines that open, not
    // refused.
    let changes = w.feishu.patched.lock().unwrap().len();
    let old = json!({ "topic": "om_root", "history": [0, { "output": 0 }] });
    let (job, toast) = w.bridge.accept(&push_click(OWNER, old));
    let (root, job) = job.expect("an old card's tap is still a job");
    assert!(toast.is_none());
    w.bridge.work(&root, job).await.unwrap();
    assert_eq!(w.feishu.patched.lock().unwrap().len(), changes + 1);
    assert_eq!(patched(), sent);
}

/// A session open in a Claude Code Herdr can't tie to it is not carried on:
/// two would write one log. The topic that had it keeps it.
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn resume_is_refused_where_a_session_would_run_twice() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 1);
    open_elsewhere(&w, EARLIER);
    w.with_topic("om_other", EARLIER);
    w.mention("om_root", "//resume e4a1b2c3").await;
    let said = w.feishu.texts().last().unwrap().clone();
    assert!(
        said.contains("open in another Claude Code") && said.contains("desk-tab"),
        "{said}"
    );
    assert_eq!(w.feishu.marks_on("om_root"), [mark::FAILED]);
    assert_ne!(w.bridge.topic("om_root").unwrap().session_id, EARLIER);
    assert_eq!(w.bridge.topic("om_other").unwrap().session_id, EARLIER);
    assert!(w.bridge.state.lock().unwrap().released.is_empty());
}

/// A session shows in one topic. `//resume` in a new topic takes it from
/// the topic that had it, and that topic is left as it stands for good:
/// nothing is said in it, and nothing said or tapped there is answered.
#[tokio::test]
async fn resume_takes_a_session_from_the_topic_that_had_it() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 1);
    w.with_topic("om_other", EARLIER);
    w.bridge.update(|s| {
        let other = s.topics.get_mut("om_other").unwrap();
        other.dialog_card = Some(DialogCard {
            message_id: "om_dialog".into(),
            text: "Do you want to proceed?".into(),
        });
        other.live = Some(Live {
            at: 2,
            serial: 1,
            cards: vec![LiveCard {
                message_id: "om_live".into(),
                hash: 0,
                card_id: Some("card_1".into()),
            }],
            stuck: false,
            refusals: 0,
            ordinal: 1,
            view: TurnView::Main,
            sequence: 4,
        });
    });

    w.mention("om_root", "//resume e4a1b2c3").await;
    assert_eq!(w.bridge.topic("om_root").unwrap().session_id, EARLIER);
    assert!(w.feishu.marks_left("om_root").is_empty());
    assert!(w.bridge.topic("om_other").is_none());
    assert!(
        !w.feishu.texts().iter().any(|t| t.contains("another topic")),
        "the takeover is not refused"
    );
    // The dialog is no longer the old topic's to answer.
    let (id, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(id, "om_dialog");
    let card = card.to_string();
    assert!(card.contains("Do you want to proceed?") && !card.contains("\"keys\""));
    // Its card of the turn under way stays, and no longer streams.
    assert!(w.feishu.recalled.lock().unwrap().is_empty());
    assert_eq!(
        w.feishu.entity_settings.lock().unwrap().last().cloned(),
        Some(("card_1".into(), json!({ "streaming_mode": false }), 5))
    );

    // The old topic stays as it was left, an @-mention there included.
    for (id, mentions_bot) in [("om_8", false), ("om_9", true)] {
        let push = push_message(OWNER, id, Some("om_other"), "carry on", mentions_bot);
        let (job, _) = w.bridge.accept(&push);
        assert!(job.is_none(), "a message in the topic left behind");
    }
    let (job, toast) = w.bridge.accept(&push_click(
        OWNER,
        json!({ "topic": "om_other", "keys": "1", "dialog": "x" }),
    ));
    assert!(job.is_none());
    assert_eq!(toast.unwrap()["toast"]["type"], "info");
    w.bridge.sweep().await.unwrap();
    assert!(
        w.feishu
            .sent
            .lock()
            .unwrap()
            .iter()
            .all(|(to, _, _)| to == "om_root"),
        "nothing is said in the topic left behind"
    );
    // The new topic goes on as any topic does.
    let push = push_message(OWNER, "om_10", Some("om_root"), "carry on", false);
    assert!(w.bridge.accept(&push).0.is_some());

    // Still left alone after a restart.
    let saved = Store::new(&w.dir.join("state")).load().unwrap();
    assert!(saved.released.contains("om_other") && !saved.topics.contains_key("om_other"));
}

/// A Claude Code started at the desk in a Herdr pane, with no hook: a
/// process whose environment names the pane, as Herdr sets it for all a
/// pane runs, and Claude Code's record that the process has the session
/// open. The process ends with the test.
struct DeskClaude {
    process: std::process::Child,
    pane: String,
}

impl DeskClaude {
    fn pid(&self) -> u32 {
        self.process.id()
    }
}

impl Drop for DeskClaude {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// `id` open in a desk tab of `session`, Claude Code in front in its pane.
fn at_the_desk(w: &World, session: &str, id: &str) -> DeskClaude {
    let pane = w.herdr.add_desk_agent(session, "idle");
    let desk = started_in(w, session, &pane, id);
    w.herdr.set_foreground(&pane, desk.pid());
    desk
}

/// A process started in `pane`, with Claude Code's record that it has `id`
/// open. What is in front in the pane is left to the test.
fn started_in(w: &World, session: &str, pane: &str, id: &str) -> DeskClaude {
    let process = std::process::Command::new("sleep")
        .arg("600")
        .env("HERDR_SESSION", session)
        .env("HERDR_PANE_ID", pane)
        .stdin(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let desk = DeskClaude {
        process,
        pane: pane.into(),
    };
    claude_record(w, desk.pid(), id, "idle");
    desk
}

/// A desk tab Herdr knows no session for is still the session's tab: the
/// process with the session open was started in that pane, and Herdr says
/// it is the one in front there. `//resume` takes the tab over, and the
/// owner's words are typed into it, with nothing started and Herdr told
/// nothing.
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn a_desk_tab_herdr_knows_no_session_for_is_taken_over() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 1);
    let desk = at_the_desk(&w, "flow", EARLIER);
    // Another Claude Code at the desk, with a session of its own.
    let other = at_the_desk(&w, "flow", "0ther000-0000-4000-8000-00000000000f");

    w.mention("om_root", "//resume e4a1b2c3").await;
    let topic = w.bridge.topic("om_root").unwrap();
    assert_eq!(topic.session_id, EARLIER, "{:?}", w.feishu.texts().last());
    assert!(topic.adopted, "a desk tab in the bridge's session");
    // The card of the conversation so far is the answer.
    assert!(w.feishu.marks_on("om_root").is_empty());

    w.say_in("om_root", "om_m", "go on").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(
        (prompts[0][2].as_str(), prompts[0][3].as_str()),
        (desk.pane.as_str(), "go on")
    );
    assert_ne!(desk.pane, other.pane);
    assert!(w.herdr.calls("agent", "start").is_empty());
    assert!(w.herdr.calls("pane", "report-agent-session").is_empty());

    // Each look asks Herdr again, and only about the pane the process names.
    let asked = w.herdr.calls("pane", "process-info").len();
    w.bridge.sweep().await.unwrap();
    let asks = w.herdr.calls("pane", "process-info");
    assert_eq!(asks.len(), asked + 1);
    assert!(asks.iter().all(|call| call[3] == desk.pane), "{asks:?}");
}

/// The pane a process was started in ties nothing by itself. Claude Code
/// suspended there leaves the shell in front, and what is typed would go to
/// the shell; a pane Herdr no longer has may have moved. The session stays
/// out of reach, as before.
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn a_desk_tab_is_tied_only_while_its_claude_code_is_in_front() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 1);
    let desk = at_the_desk(&w, "flow", EARLIER);
    w.herdr.set_foreground(&desk.pane, desk.pid() + 1);
    w.mention("om_root", "//resume e4a1b2c3").await;
    let said = w.feishu.texts().last().unwrap().clone();
    assert!(said.contains("open in another Claude Code"), "{said}");
    assert_ne!(w.bridge.topic("om_root").unwrap().session_id, EARLIER);

    // Herdr can't say what runs in the pane.
    w.herdr.0.lock().unwrap().foreground.clear();
    w.with_topic("om_other", EARLIER);
    w.say_in("om_other", "om_m", "go on").await;
    let said = w.feishu.texts().last().unwrap().clone();
    assert!(
        said.contains("Not sent: this session is open in another Claude Code"),
        "{said}"
    );
    assert!(w.herdr.calls("agent", "prompt").is_empty());
    assert!(w.herdr.calls("agent", "start").is_empty());
}

/// A tab the bridge started, or one Herdr knows the session of, is what
/// Herdr and its name say it is: a process started in its pane (a Claude
/// Code run from inside it, say) does not make it another session's tab.
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn a_tab_with_a_session_of_its_own_is_not_tied_to_another() {
    let w = world();
    earlier_session(&w, EARLIER, 1);
    w.with_topic("om_root", EARLIER);
    for (name, known) in [("xf-s1", None), ("", Some("s-2".to_string()))] {
        let pane = w.herdr.add_desk_agent("flow", "idle");
        {
            let mut herd = w.herdr.0.lock().unwrap();
            let agent = herd.agents.last_mut().unwrap();
            agent.name = name.into();
            agent.session_id = known;
        }
        let inside = started_in(&w, "flow", &pane, EARLIER);
        w.herdr.set_foreground(&pane, inside.pid());
        w.say_in("om_root", &format!("om_{pane}"), "go on").await;
        let said = w.feishu.texts().last().unwrap().clone();
        assert!(
            said.contains("Not sent: this session is open in another Claude Code"),
            "{name}: {said}"
        );
    }
    assert!(w.herdr.calls("agent", "prompt").is_empty());
    assert!(w.herdr.calls("pane", "process-info").is_empty());
}

/// A topic whose tab has closed does not start its session again while a
/// desk tab has it open.
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn a_session_open_at_the_desk_is_not_started_a_second_time() {
    let w = world();
    earlier_session(&w, EARLIER, 1);
    w.with_topic("om_root", EARLIER);
    open_elsewhere(&w, EARLIER);
    w.say_in("om_root", "om_m", "go on").await;
    assert!(w.herdr.calls("agent", "start").is_empty());
    let said = w.feishu.texts().last().unwrap().clone();
    assert!(
        said.contains("Not sent: this session is open in another Claude Code"),
        "{said}"
    );
}

/// Resumed while it works: the history stops before the turn under way,
/// which shows live.
#[tokio::test]
async fn a_session_resumed_mid_turn_shows_that_turn_live() {
    let w = world_with_default();
    earlier_session(&w, EARLIER, 2);
    w.append(
        EARLIER,
        &[user_line("question 3"), answer_line("Working on it…")],
    );
    w.herdr.add_agent("flow", "xf-e4a1", "working", EARLIER);
    w.herdr
        .set_screen("xf-e4a1", &working_screen("✽ Processing… (3s)"));
    w.mention("om_root", &format!("//resume {EARLIER}")).await;
    let history = w.feishu.texts().last().unwrap().clone();
    // Its first exchange, the one folded, and the message of the turn under way.
    assert!(history.contains("answer 1") && history.contains("Exchange 2"));
    assert!(history.contains("question 3") && !history.contains("Working on it…"));

    w.bridge.sweep().await.unwrap();
    let live = w.feishu.texts().last().unwrap().clone();
    assert!(
        live.contains("Working on it…") && live.contains("Processing… (3s)"),
        "{live}"
    );
}

/// The last few turns of the log in `XF_LOGS`, as cards: how many each
/// takes and what fills them.
#[test]
#[ignore = "reads the real log named in XF_LOGS"]
fn real_last_turns() {
    let path = std::env::var("XF_LOGS").unwrap_or_default();
    let mut scanner = Scanner::default();
    scanner.feed(&std::fs::read(path.trim()).expect("a readable log"));
    let transcript = scanner.finish().expect("a conversation");
    let (pieces, _) = super::pieces(&transcript, 0, &BTreeSet::new(), true);
    for piece in pieces.iter().rev().take(4).rev() {
        let Piece::Turn { run, .. } = piece else {
            continue;
        };
        let cards = [render::turn_card(
            "om_root",
            0,
            run,
            Vec::new(),
            TurnView::Main,
            &render::Progress::Ended,
        )];
        let mut kinds: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
        for entry in run {
            let kind = format!("{:?}", entry.kind)
                .split([' ', '{', '('])
                .next()
                .unwrap()
                .to_owned();
            let slot = kinds.entry(kind).or_default();
            slot.0 += 1;
            slot.1 += entry.text.len();
        }
        println!("{} entries, {} cards: {kinds:?}", run.len(), cards.len());
        println!("  {} bytes", cards[0].to_string().len());
        for element in cards[0]["body"]["elements"].as_array().unwrap() {
            let shown = match element["tag"].as_str() {
                Some("interactive_container") => {
                    format!("[folded] {}", element["elements"][0]["content"])
                }
                Some("button") => format!("[button] {}", element["text"]["content"]),
                _ => element["content"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(70)
                    .collect(),
            };
            println!("  {shown}");
        }
    }
}

/// A recap Claude Code writes after a turn follows the same message as the
/// turn: a tap on the turn's card changes that card, with its own entries,
/// never the recap's card.
#[tokio::test]
async fn a_tap_changes_the_card_that_was_tapped() {
    let w = world();
    w.with_topic("om_root", "s-1");
    let output: Vec<String> = (0..20).map(|l| format!("line {l}")).collect();
    w.log(
        "s-1",
        &[
            user_line("run the checks"),
            json!({ "type": "assistant", "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "check" } }
            ] } }),
            json!({ "type": "user", "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": "t1", "content": output.join("\n") }
            ] } }),
            answer_line("All checks pass."),
            turn_line(),
        ],
    );
    w.bridge.sweep().await.unwrap();
    let turn = w.feishu.sent.lock().unwrap().last().unwrap().clone();
    assert!(turn.2.to_string().contains("All checks pass."));
    let turn_card = format!("om_reply_{}", w.feishu.sent.lock().unwrap().len());

    w.append(
        "s-1",
        &[json!({"type": "system", "subtype": "away_summary", "content": "While you were away: checks pass."})],
    );
    w.bridge.sweep().await.unwrap();
    let recap = w.feishu.sent.lock().unwrap().last().unwrap().clone();
    assert!(recap.2.to_string().contains("While you were away"));

    let tap = Job::TurnView {
        ordinal: 1,
        view: TurnView::Open {
            at: 0,
            page: 0,
            back: None,
            alone: false,
        },
        message_id: Some(turn_card.clone()),
    };
    w.bridge.work("om_root", tap).await.unwrap();
    let (changed, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(changed, turn_card, "the tapped card, not the recap's");
    let card = card.to_string();
    assert!(card.contains("line 19") && !card.contains("While you were away"));
    assert!(card.contains("All checks pass."), "open under its line");
    // Back to its main view: still its own words, without the recap.
    let back = Job::TurnView {
        ordinal: 1,
        view: TurnView::Main,
        message_id: Some(turn_card.clone()),
    };
    w.bridge.work("om_root", back).await.unwrap();
    let (changed, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert_eq!(changed, turn_card);
    let card = card.to_string();
    assert!(card.contains("All checks pass.") && !card.contains("While you were away"));
}

/// A turn with dozens of tool calls and hundreds of KB of output is still
/// one card: its words whole and each run of tools one line, which opens
/// on its calls and their whole output, under the line, a page at a time,
/// and a second tap folds it again.
#[tokio::test]
async fn a_long_turn_is_one_card_whose_output_pages_in_place() {
    let w = world();
    w.with_topic("om_root", "s-1");
    let mut lines = vec![user_line("audit the build")];
    for n in 0..72 {
        if n % 12 == 0 {
            lines.push(answer_line(&format!("Step {}.", n / 12)));
        }
        lines.push(json!({ "type": "assistant", "message": { "role": "assistant", "content": [
            { "type": "tool_use", "id": format!("t{n}"), "name": "Bash", "input": { "command": format!("check {n}") } }
        ] } }));
        let output: Vec<String> = (0..200).map(|l| format!("line {l} of check {n}")).collect();
        lines.push(
            json!({ "type": "user", "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": format!("t{n}"), "content": output.join("\n") }
        ] } }),
        );
    }
    lines.push(answer_line("All checks pass."));
    w.log("s-1", &lines);
    w.bridge.sweep().await.unwrap();

    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(
        sent.len(),
        2,
        "the desk's message and one card: {} sent",
        sent.len()
    );
    let card = sent[1].2.to_string();
    assert!(card.len() <= 30 * 1024, "{} bytes", card.len());
    assert!(
        card.contains("Step 0.") && card.contains("Step 5.") && card.contains("All checks pass.")
    );
    // Each run of tools is one line; its calls and their output are not in
    // the card, and no button stands under it.
    assert!(card.contains("Ran 12 shell commands") && !card.contains("check 71"));
    assert!(!card.contains("\"tag\":\"button\""));
    let id = "om_reply_2".to_owned();

    // A tap on the last run's line opens that run under it, and no other.
    let closed = sent[1].2.clone();
    let lines = taps_of(&closed);
    assert_eq!(lines.len(), 6);
    let tap = |value: Value| {
        let (job, toast) = w.bridge.accept(&push_click(OWNER, value));
        let (root, job) = job.expect("a tap on a card is a job");
        assert!(toast.is_none() && root == "om_root");
        (root, job)
    };
    let patched = || {
        let (patched, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
        assert_eq!(patched, id);
        assert!(card.to_string().len() <= 30 * 1024);
        card
    };
    let (root, job) = tap(lines[5].clone());
    w.bridge.work(&root, job).await.unwrap();
    let opened = patched();
    let card = opened.to_string();
    assert!(card.contains("Bash  check 60") && !card.contains("Bash  check 59"));
    assert!(
        card.contains("Step 0.") && card.contains("All checks pass."),
        "the rest of the turn stays"
    );
    assert_eq!(card.matches("Ran 12 shell commands").count(), 6);

    // Its output is long: it pages under its line.
    let mut all = card.clone();
    let mut pages = 1;
    let mut card = opened.clone();
    while let Some(next) = button_value(&card, "Next ›") {
        let (root, job) = tap(next);
        w.bridge.work(&root, job).await.unwrap();
        card = patched();
        assert!(button_value(&card, "‹ Previous").is_some());
        all.push_str(&card.to_string());
        pages += 1;
    }
    assert!(pages > 1, "{pages} pages");
    for n in 60..72 {
        assert!(all.contains(&format!("line 199 of check {n}")), "check {n}");
    }
    assert!(!all.contains("of check 59"));

    // A tap on the open line folds it: the card is as it was.
    let fold = taps_of(&opened)
        .into_iter()
        .find(|value| value["view"] == "Main")
        .expect("the open line folds");
    assert_eq!(button_value(&card, "Fold"), Some(fold.clone()));
    let (root, job) = tap(fold);
    w.bridge.work(&root, job).await.unwrap();
    assert_eq!(patched(), closed);
    assert_eq!(w.feishu.sent.lock().unwrap().len(), 2, "still one card");

    // A card posted before a tap opened one fold asks for a page of the
    // whole output: it is drawn again with lines that open, not refused.
    let (root, job) = tap(json!({ "topic": "om_root", "turn": 1, "view": { "Output": 3 } }));
    w.bridge.work(&root, job).await.unwrap();
    assert_eq!(patched(), closed);
}

/// What a tap on each line of a card that opens asks for, in order.
fn taps_of(card: &Value) -> Vec<Value> {
    card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["tag"] == "interactive_container")
        .map(|e| e["behaviors"][0]["value"].clone())
        .collect()
}

/// What the button labelled `label` asks for, wherever it sits in a card.
fn button_value(card: &Value, label: &str) -> Option<Value> {
    match card {
        Value::Object(map) => {
            if map.get("tag") == Some(&json!("button")) && map["text"]["content"] == label {
                return Some(map["behaviors"][0]["value"].clone());
            }
            map.values().find_map(|v| button_value(v, label))
        }
        Value::Array(list) => list.iter().find_map(|v| button_value(v, label)),
        _ => None,
    }
}

/// A session working in a desk tab Herdr can't tie to it: Claude Code's own
/// record says it is busy, so its turn is one card that grows, not a card
/// for every look at a growing log (seen live: dozens of cards).
#[tokio::test]
#[cfg_attr(not(target_os = "linux"), ignore = "reads Linux's /proc")]
async fn a_turn_in_a_tab_herdr_cannot_see_is_still_one_card() {
    let w = world();
    w.with_topic("om_root", EARLIER);
    earlier_session(&w, EARLIER, 1);
    w.bridge.sweep().await.unwrap();
    let before = w.feishu.sent.lock().unwrap().len();

    open_elsewhere_as(&w, EARLIER, "busy");
    w.append(EARLIER, &[user_line("go on"), answer_line("Step one.")]);
    w.bridge.sweep().await.unwrap();
    w.append(EARLIER, &[answer_line("Step two.")]);
    w.bridge.sweep().await.unwrap();
    w.append(EARLIER, &[answer_line("Step three.")]);
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the desk's message and one card: {sent:?}");

    open_elsewhere_as(&w, EARLIER, "idle");
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        before + 2,
        "still one card"
    );
    let card = w
        .feishu
        .patched
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .to_string();
    assert!(card.contains("Step one.") && card.contains("Step three."));
    assert!(w.bridge.topic("om_root").unwrap().live.is_none());
}

/// Herdr's start gives up waiting for Claude Code to be ready, which is
/// already at work on the first message: the tab stays, and the message
/// counts as sent (seen live: the bridge closed the tab and killed the turn).
#[tokio::test]
async fn a_start_that_times_out_on_a_working_claude_keeps_its_tab() {
    let w = world_with_default();
    {
        let mut herd = w.herdr.0.lock().unwrap();
        herd.timing_out_start = true;
        herd.start_status = Some("working");
    }
    w.mention("om_root", "audit the build").await;
    let herd = w.herdr.0.lock().unwrap();
    assert!(herd.closed.is_empty(), "the tab stays: {:?}", herd.closed);
    assert_eq!(herd.agents.len(), 1);
    drop(herd);
    assert!(
        !w.feishu
            .marks_on("om_root")
            .contains(&mark::FAILED.to_string())
    );
    assert!(w.bridge.topic("om_root").unwrap().pane.is_some());
}

/// The bridge's own Herdr session: a tab there closes once its session sat
/// idle past the prompt cache, though Herdr dropped the tab's name (seen
/// live: no tab ever closed). A tab at the desk never does.
#[tokio::test]
async fn an_idle_tab_in_flow_closes_though_herdr_dropped_its_name() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.with_topic("om_desk", "s-2");
    let log = w.log("s-1", &[user_line("go"), answer_line("Done.")]);
    let desk_log = w.log("s-2", &[user_line("go"), answer_line("Done.")]);
    w.bridge.sweep().await.unwrap();
    w.herdr.add_agent("flow", "", "idle", "s-1");
    w.herdr.add_agent("default", "", "idle", "s-2");
    let panes: Vec<String> = w
        .herdr
        .0
        .lock()
        .unwrap()
        .agents
        .iter()
        .map(|a| a.pane.clone())
        .collect();
    let rule = "─".repeat(40);
    for pane in &panes {
        let screen = format!("{rule}\n❯ \n{rule}\n  ⏵⏵ auto mode on\n");
        w.herdr.set_screen(pane, &screen);
    }
    w.bridge.sweep().await.unwrap();
    w.bridge.sweep().await.unwrap();
    assert!(
        w.herdr.0.lock().unwrap().closed.is_empty(),
        "used a moment ago"
    );

    let age = || {
        let old = SystemTime::now() - Duration::from_secs(2 * 3600);
        for path in [&log, &desk_log] {
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(old).unwrap();
        }
    };
    // A task it is to run later lives in its process alone.
    let tasks = |armed: Value| {
        let carry = json!({"type": "session_cron_carry", "tasks": [], "otherArmed": armed});
        json!({"type": "attachment", "attachment": carry, "sessionId": "s-1"}).to_string()
    };
    let add = |line: String| {
        let mut file = std::fs::File::options().append(true).open(&log).unwrap();
        writeln!(file, "{line}").unwrap();
    };
    add(tasks(
        json!([{"id": "a1", "prompt": "Water the beans", "recurring": false}]),
    ));
    age();
    // The first look reads what is new.
    w.bridge.sweep().await.unwrap();
    w.bridge.sweep().await.unwrap();
    assert!(w.herdr.0.lock().unwrap().closed.is_empty(), "runs it yet");
    add(tasks(json!([])));
    age();
    w.bridge.sweep().await.unwrap();
    w.bridge.sweep().await.unwrap();
    assert_eq!(
        w.herdr.0.lock().unwrap().closed,
        [panes[0].clone()],
        "only the bridge's"
    );
    let sent = w.feishu.texts();
    assert!(
        !sent.iter().any(|t| t.contains("closed")),
        "a tab closing says nothing"
    );
}

/// With leave to make card entities, a turn's card is one: made streaming,
/// sent once, changed through CardKit with a rising sequence, and taken out
/// of streaming when the turn ends.
#[tokio::test]
async fn a_turn_streams_in_a_card_entity() {
    let w = world();
    w.feishu
        .entities
        .store(true, std::sync::atomic::Ordering::Relaxed);
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("find the bug"), answer_line("Looking.")]);
    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Processing… (5s)"));
    w.bridge.sweep().await.unwrap();

    let created = w.feishu.created.lock().unwrap().clone();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0]["config"]["streaming_mode"], true);
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(
        sent.last().unwrap().2,
        json!({ "type": "card", "data": { "card_id": "card_1" } })
    );

    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Processing… (7s)"));
    w.bridge.sweep().await.unwrap();
    w.herdr.set_status("xf-s1", "idle");
    w.append("s-1", &[answer_line("Found it.")]);
    w.bridge.sweep().await.unwrap();

    let updates = w.feishu.entity_updates.lock().unwrap().clone();
    assert_eq!(updates.len(), 2, "the working line, then the end");
    let (id, last, _) = updates.last().unwrap();
    assert_eq!(id, "card_1");
    assert_eq!(last["config"]["streaming_mode"], false);
    assert!(last.to_string().contains("Found it."));
    let settings = w.feishu.entity_settings.lock().unwrap().clone();
    assert_eq!(settings.len(), 1);
    assert_eq!(settings[0].1, json!({ "streaming_mode": false }));
    assert!(settings[0].2 > updates.last().unwrap().2);
    assert!(
        w.feishu.patched.lock().unwrap().is_empty(),
        "no message edits"
    );
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        sent.len(),
        "still one card"
    );

    // Its buttons change the same entity.
    let page = Job::TurnView {
        ordinal: 1,
        view: TurnView::Main,
        message_id: None,
    };
    w.bridge.work("om_root", page).await.unwrap();
    assert_eq!(w.feishu.entity_updates.lock().unwrap().len(), 3);
}

// ---- Workflows, and words in the box's edge -------------------------------

/// Claude Code's screen: `over` above its box, whose top edge carries
/// `label` ("ultracode", or the session's name) and which holds `text`, and
/// `under` below its footer.
fn labelled_screen(over: &str, label: &str, text: &str, under: &str) -> String {
    let edge = "─".repeat(58 - label.chars().count());
    let rule = "─".repeat(61);
    format!(
        "{over}\n\n{edge} {label} ─\n❯ {text}\n{rule}\n  \
         ⏵⏵ bypass permissions on (shift+tab to cycle)\n\n{under}\n"
    )
}

/// The row of a workflow with 8 agents under the box, `done` of them done.
/// The colour of its mark says how it stands.
fn workflow_row(color: &str, done: usize, time: &str) -> String {
    let cells = done * 20 / 8;
    format!(
        "  \u{1b}[{color}m◯ \u{1b}[{RUNNING}mrelease-notes\u{1b}[39m  {}\u{1b}[{RUNNING}m{}\u{1b}[39m  \
         \u{1b}[{RUNNING}m{done}/8 · {time} · ↓ {done}.0k tokens\u{1b}[39m",
        "▰".repeat(cells),
        "▱".repeat(20 - cells),
    )
}

/// Claude Code's screen after a turn that left a workflow running.
fn waiting_screen(row: &str) -> String {
    labelled_screen(
        "● It checks every recipe.\n\n✻ Waiting for 1 dynamic workflow to finish",
        "ultracode",
        "",
        row,
    )
}

/// A turn that starts a workflow and ends while it runs, as Claude Code
/// 2.1.358 logs it.
fn turn_with_a_workflow() -> Vec<Value> {
    let script = "export const meta = {\n  name: 'release-notes',\n  \
                  description: 'Draft the release notes',\n}\n\
                  await agent('Read the changes')\n";
    vec![
        user_line("draft the notes"),
        json!({ "type": "assistant", "message": { "role": "assistant", "content": [
            { "type": "tool_use", "id": "toolu_w", "name": "Workflow", "input": { "script": script } }
        ] } }),
        json!({ "type": "user", "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "toolu_w",
              "content": "Workflow launched in background. Task ID: w1" }
        ] }, "toolUseResult": { "status": "async_launched", "taskId": "w1",
            "taskType": "local_workflow", "workflowName": "release-notes" } }),
        answer_line("It checks every recipe."),
        json!({ "type": "system", "subtype": "turn_duration", "durationMs": 4000,
            "pendingWorkflowCount": 1, "uuid": "t1" }),
    ]
}

/// The workflow ended: Claude Code reads the notice and starts a turn by
/// itself.
fn workflow_report() -> Value {
    json!({ "type": "user", "origin": { "kind": "task-notification" }, "promptSource": "system",
        "message": { "role": "user", "content": "<task-notification>\n<task-id>w1</task-id>\n\
            <tool-use-id>toolu_w</tool-use-id>\n<status>completed</status>\n\
            <summary>Dynamic workflow \"Draft the release notes\" completed</summary>\n\
            <result>\"ok\"</result>\n<usage><agent_count>8</agent_count>\
            <subagent_tokens>8000</subagent_tokens><duration_ms>14000</duration_ms></usage>\n\
            </task-notification>" } })
}

const REPORTED: &str =
    "● Dynamic workflow \"Draft the release notes\" completed · 14s · 8 agents · 8k tokens";

/// A turn that leaves a workflow running is not over: Herdr calls Claude
/// Code working until the turn the workflow's end starts is done too. All
/// that time it is one card, which says what it waits for, with the
/// workflow's row at its foot as the terminal draws it.
#[tokio::test]
async fn a_turns_card_goes_on_until_its_workflow_has_reported() {
    let w = world();
    w.feishu
        .entities
        .store(true, std::sync::atomic::Ordering::Relaxed);
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &turn_with_a_workflow());
    w.herdr
        .set_screen("xf-s1", &waiting_screen(&workflow_row(RUNNING, 4, "6s")));
    w.bridge.sweep().await.unwrap();
    let posted = w.feishu.sent.lock().unwrap().len();
    let last = |w: &World| w.feishu.entity_updates.lock().unwrap().last().cloned();

    w.bridge.sweep().await.unwrap();
    let (id, card, _) = last(&w).unwrap();
    let words = card.to_string();
    assert_eq!(id, "card_1");
    assert_eq!(card["config"]["streaming_mode"], true, "it goes on");
    assert!(
        words.contains("**Workflow**(Draft the release notes)")
            && words.contains("⎿ Running in background")
            && words.contains("✻ Waiting for 1 dynamic workflow to finish")
            && words.contains("release-notes")
            && words.contains("4/8 · 6s · ↓ 4.0k tokens"),
        "{words}"
    );
    assert!(!words.contains("done"), "it is not: {words}");
    assert!(!words.contains("await agent"), "the script is behind a tap");

    // It gets further, with nothing new in the log for as long as it runs.
    w.still_for("s-1", Duration::from_secs(3 * 3600));
    w.herdr
        .set_screen("xf-s1", &waiting_screen(&workflow_row(RUNNING, 6, "3h 2m")));
    w.bridge.sweep().await.unwrap();
    let words = last(&w).unwrap().1.to_string();
    assert!(words.contains("6/8 · 3h 2m") && !words.contains("4/8"));

    // It reports back, and Claude Code goes on by itself.
    w.append("s-1", &[workflow_report()]);
    w.herdr.set_screen(
        "xf-s1",
        &labelled_screen(
            &format!("{REPORTED}\n\n✽ Writing… (3s)"),
            "ultracode",
            "",
            &workflow_row(ENDED, 8, "14s"),
        ),
    );
    w.bridge.sweep().await.unwrap();
    let words = last(&w).unwrap().1.to_string();
    assert!(
        words.contains("Dynamic workflow \\\"Draft the release notes\\\" completed · 14s")
            && words.contains("Writing… (3s)")
            && words.contains("8/8 · 14s"),
        "{words}"
    );

    w.append("s-1", &[answer_line("The notes are ready."), turn_line()]);
    w.herdr.set_status("xf-s1", "idle");
    w.bridge.sweep().await.unwrap();
    let (id, card, _) = last(&w).unwrap();
    let words = card.to_string();
    assert_eq!(id, "card_1");
    assert_eq!(card["config"]["streaming_mode"], false);
    assert!(
        words.contains("It checks every recipe.") && words.contains("The notes are ready."),
        "{words}"
    );
    assert!(!words.contains("8/8"), "its row goes with the turn");
    assert_eq!(
        w.feishu.sent.lock().unwrap().len(),
        posted,
        "one card for all of it"
    );
    assert!(w.bridge.topic("om_root").unwrap().live.is_none());
}

/// A card sent as a message takes only so many changes: while a turn waits
/// for a workflow it holds still, and the turn's end changes it as ever.
#[tokio::test]
async fn a_card_sent_as_a_message_holds_still_while_a_workflow_runs() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &turn_with_a_workflow());
    let mut changes = Vec::new();
    for time in ["6s", "8s", "10s", "12s"] {
        w.herdr
            .set_screen("xf-s1", &waiting_screen(&workflow_row(RUNNING, 4, time)));
        w.bridge.sweep().await.unwrap();
        changes.push(w.feishu.patched.lock().unwrap().len());
    }
    assert_eq!(changes[1..], [changes[1]; 3], "settled, it holds still");
    let posted = w.feishu.sent.lock().unwrap().clone();
    let words = posted.last().unwrap().2.to_string();
    assert!(words.contains("✻ Waiting for 1 dynamic workflow to finish"));

    w.append(
        "s-1",
        &[
            workflow_report(),
            answer_line("The notes are ready."),
            turn_line(),
        ],
    );
    w.herdr.set_status("xf-s1", "idle");
    w.bridge.sweep().await.unwrap();
    let (_, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert!(card.to_string().contains("The notes are ready."));
    assert_eq!(w.feishu.sent.lock().unwrap().len(), posted.len());
}

/// Where Herdr calls the waiting Claude Code idle, the turn's card ends
/// saying what it waits for, and the turn the workflow's end starts comes
/// as the next card, though nobody wrote a message.
#[tokio::test]
async fn a_turn_that_starts_by_itself_shows_though_the_last_one_had_ended() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log("s-1", &turn_with_a_workflow());
    w.herdr
        .set_screen("xf-s1", &waiting_screen(&workflow_row(RUNNING, 4, "6s")));
    w.bridge.sweep().await.unwrap();
    let ended = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(
        ended.contains("✻ Waiting for 1 dynamic workflow to finish") && !ended.contains("done"),
        "{ended}"
    );
    let before = w.feishu.sent.lock().unwrap().len();
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.sent.lock().unwrap().len(), before);

    w.append("s-1", &[workflow_report()]);
    w.herdr.set_status("xf-s1", "working");
    w.herdr.set_screen(
        "xf-s1",
        &labelled_screen(
            &format!("{REPORTED}\n\n✽ Writing… (3s)"),
            "ultracode",
            "",
            "",
        ),
    );
    w.bridge.sweep().await.unwrap();
    let sent = w.feishu.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), before + 1);
    let live = sent.last().unwrap().2.to_string();
    assert!(live.contains("completed · 14s") && live.contains("Writing… (3s)"));

    w.append("s-1", &[answer_line("The notes are ready."), turn_line()]);
    w.herdr.set_status("xf-s1", "idle");
    w.bridge.sweep().await.unwrap();
    let (_, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert!(card.to_string().contains("The notes are ready."));
    assert_eq!(w.feishu.sent.lock().unwrap().len(), before + 1);
}

/// An agent of the workflow stops at a permission while the session waits
/// for it. The dialog shows at the foot of the turn's card; the box's edge
/// Claude Code leaves under it is no part of it.
#[tokio::test]
async fn a_workflows_agent_asks_at_the_foot_of_the_card() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "blocked", "s-1");
    w.log("s-1", &turn_with_a_workflow());
    let rule = "─".repeat(61);
    let edge = "─".repeat(50);
    w.herdr.set_screen(
        "xf-s1",
        &format!(
            "✻ Waiting for 1 dynamic workflow to finish\n\n{rule}\n \
             Bash command · from the \"release-notes\" workflow\n Read the changes\n\n \
             git log --oneline -5\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n \
             tab to amend · esc to cancel\n{edge} red-kite ─\n"
        ),
    );
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().unwrap().2.clone();
    let words = card.to_string();
    assert!(
        words.contains("Waiting for 1 dynamic workflow")
            && words.contains("from the \\\"release-notes\\\" workflow")
            && words.contains("esc to cancel\\n```"),
        "{words}"
    );
    assert!(!words.contains("red-kite"), "{words}");
    assert_eq!(buttons(&card), ["1", "2", "Esc"]);

    let keys = card["body"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tag"] == "button")
        .unwrap()["behaviors"][0]["value"]
        .clone();
    let answer = Job::Answer {
        keys: "1".into(),
        fingerprint: keys["dialog"].as_str().unwrap().into(),
    };
    w.bridge.work("om_root", answer).await.unwrap();
    assert_eq!(w.herdr.calls("agent", "send-keys").len(), 1);
    w.herdr.set_status("xf-s1", "working");
    w.herdr
        .set_screen("xf-s1", &waiting_screen(&workflow_row(RUNNING, 4, "9s")));
    w.bridge.sweep().await.unwrap();
    let (_, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    let words = card.to_string();
    assert!(words.contains("Waiting for 1 dynamic workflow") && !words.contains("proceed"));
}

/// With Ultracode on, or a session that has a name, Claude Code writes the
/// word into its box's top edge. It is the same box: a message is typed into
/// it, what it held at the desk is cleared first, and it is no dialog.
#[tokio::test]
async fn a_message_is_typed_into_a_box_with_a_word_in_its_edge() {
    for label in ["ultracode", "red-kite"] {
        let w = world();
        w.with_topic("om_root", "s-1");
        w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
        w.log("s-1", &[user_line("go"), answer_line("Done."), turn_line()]);
        let over = "❯ go\n\n● Done.";
        w.herdr
            .set_screen("xf-s1", &labelled_screen(over, label, "", ""));
        w.bridge.sweep().await.unwrap();
        let shown = w.feishu.sent.lock().unwrap().len();

        w.say_in("om_root", "om_m", "now the tests").await;
        w.bridge.sweep().await.unwrap();
        let prompts = w.herdr.calls("agent", "prompt");
        assert_eq!(prompts.len(), 1, "{label}");
        assert_eq!(prompts[0][3], "now the tests");
        assert_eq!(w.feishu.marks_on("om_m"), [mark::ON_ITS_WAY], "{label}");
        assert_eq!(
            w.feishu.sent.lock().unwrap().len(),
            shown,
            "no dialog to show: {label}"
        );
        assert!(w.herdr.calls("agent", "send-keys").is_empty());

        // Typed at the desk and left there: cleared before the message goes.
        w.herdr
            .set_screen("xf-s1", &labelled_screen(over, label, "half a thought", ""));
        w.say_in("om_root", "om_n", "and the docs").await;
        assert!(!w.herdr.calls("agent", "send-keys").is_empty(), "{label}");
    }
}

/// The step and the working line show over a box with a word in its edge.
#[tokio::test]
async fn a_turn_under_way_shows_over_a_box_with_a_word_in_its_edge() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("tidy up"), answer_line("Looking.")]);
    let step = block(RUNNING, "Listing what is there · 2s", "$ ls garden (2s)");
    w.herdr.set_screen(
        "xf-s1",
        &labelled_screen(
            &format!("● Looking.\n\n{}\n\n✽ Tidying… (5s)", step.join("\n")),
            "ultracode",
            "",
            "",
        ),
    );
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(
        card.contains("Listing what is there · 2s")
            && card.contains("⎿ $ ls garden (2s)")
            && card.contains("Tidying… (5s)"),
        "{card}"
    );
}

/// Someone at the desk scrolled the tab back to read. The bridge still reads
/// the pane's bottom, where the working line, a dialog and the box are.
#[tokio::test]
async fn a_tab_scrolled_back_at_the_desk_is_read_at_its_bottom() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.log("s-1", &[user_line("tidy up"), answer_line("Looking.")]);
    w.herdr
        .set_screen("xf-s1", &working_screen("✽ Tidying… (5s)"));
    w.herdr
        .scroll_back("xf-s1", "❯ which kites fly\n\n● The red one does.\n");
    w.bridge.sweep().await.unwrap();
    let card = w.feishu.sent.lock().unwrap().last().unwrap().2.to_string();
    assert!(card.contains("Tidying… (5s)"), "{card}");

    w.herdr.set_status("xf-s1", "blocked");
    w.herdr.set_screen(
        "xf-s1",
        &format!(
            "● Looking.\n\n{}\n Bash command\n\n   ls garden\n\n \
             Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n Esc to cancel\n",
            "─".repeat(40)
        ),
    );
    w.bridge.sweep().await.unwrap();
    let (_, card) = w.feishu.patched.lock().unwrap().last().cloned().unwrap();
    assert!(card.to_string().contains("ls garden"), "{card}");
    assert_eq!(buttons(&card), ["1", "2", "Esc"]);

    // What the box holds is cleared before the next message, as ever.
    w.append("s-1", &[turn_line()]);
    w.herdr.set_status("xf-s1", "idle");
    w.herdr.set_screen("xf-s1", &box_screen("half a thought"));
    w.bridge.sweep().await.unwrap();
    assert!(w.herdr.calls("agent", "send-keys").is_empty());
    w.say_in("om_root", "om_m", "now the tests").await;
    assert_eq!(w.herdr.calls("agent", "send-keys")[0][3], "ctrl+e");
}

/// A tab still for the hour stays open while something runs in it, which
/// closing it would end: Herdr calls a session idle whose shell command goes
/// on. A word in the box's edge keeps no tab open.
#[tokio::test]
async fn an_idle_tab_stays_while_something_runs_in_the_background() {
    let empty = labelled_screen("● Done.", "ultracode", "", "");
    let shell = empty.replace("(shift+tab to cycle)", "· 1 shell · ↓ to manage");
    assert_ne!(shell, empty);
    let stays = [
        waiting_screen(&workflow_row(RUNNING, 4, "2h 9m")),
        // A low window has no room for the workflow's row.
        waiting_screen(""),
        shell,
        labelled_screen("● Done.", "ultracode", "half a thought", ""),
    ];
    for (screen, closes) in stays
        .iter()
        .map(|screen| (screen, false))
        .chain([(&empty, true)])
    {
        let w = world();
        w.with_topic("om_root", "s-1");
        w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
        w.log("s-1", &[user_line("go"), answer_line("Done.")]);
        w.herdr.set_screen("xf-s1", screen);
        w.bridge.sweep().await.unwrap();
        w.still_for("s-1", Duration::from_secs(2 * 3600));
        w.bridge.sweep().await.unwrap();
        let closed = w.herdr.0.lock().unwrap().closed.len();
        assert_eq!(closed, usize::from(closes), "{screen}");
    }
}

// ---- Quotes ---------------------------------------------------------------

#[tokio::test]
async fn a_quote_is_sorted_by_where_it_sits() {
    let w = world();
    // A reply in the chat that quotes someone and @s the bot opens a topic.
    let (job, _) = w.bridge.accept(&push_reply(
        "om_1",
        "om_ann",
        "om_ann",
        "",
        "is this right?",
        true,
    ));
    let (root, job) = job.expect("a quote with an @ opens a topic");
    assert_eq!(root, "om_1");
    assert!(
        matches!(job, Job::Mention { quoted: Some(ref q), text: Text::Plain(ref t), .. } if q == "om_ann" && t == "is this right?")
    );
    // A quote without an @ outside a topic is chatter.
    let (job, _) = w
        .bridge
        .accept(&push_reply("om_2", "om_ann", "om_ann", "", "agreed", false));
    assert!(job.is_none());
    // An @ inside a topic someone else opened makes it a session's.
    let (job, _) = w
        .bridge
        .accept(&push_reply("om_3", "om_x", "om_x", "omt_x", "hi", true));
    assert!(
        matches!(job, Some((ref r, Job::Join { ref thread_id, quoted: None, .. })) if r == "om_x" && thread_id == "omt_x")
    );

    w.with_topic("om_root", "s-1");
    w.bridge
        .update(|s| s.topics.get_mut("om_root").unwrap().thread_id = Some("omt_r".into()));
    // In the topic, every message names the root as its parent: no quote.
    let (job, _) = w.bridge.accept(&push_reply(
        "om_4", "om_root", "om_root", "omt_r", "go on", false,
    ));
    assert!(matches!(job, Some((ref r, Job::Message { quoted: None, .. })) if r == "om_root"));
    // Another parent is a message the owner quoted.
    let (job, _) = w.bridge.accept(&push_reply(
        "om_5", "om_root", "om_card", "omt_r", "why?", false,
    ));
    assert!(matches!(job, Some((_, Job::Message { quoted: Some(ref q), .. })) if q == "om_card"));
    // The topic's thread finds it even when Feishu roots it elsewhere, as
    // it may for a topic opened under a quoting reply.
    let (job, _) = w.bridge.accept(&push_reply(
        "om_6",
        "om_ann",
        "om_ann",
        "omt_r",
        "and then?",
        false,
    ));
    assert!(matches!(job, Some((ref r, Job::Message { quoted: None, .. })) if r == "om_root"));
}

/// What the owner quotes goes above their words, as a Markdown quote, and
/// the message lands when the log shows the two together.
#[tokio::test]
async fn a_quoted_message_goes_above_the_owners_words() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.feishu
        .keep_text("om_ann", "Can we ship Friday?\n\nThe build is red.");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_m".into(),
                text: plain("what's blocking this?"),
                quoted: Some("om_ann".into()),
            },
        )
        .await
        .unwrap();
    let sent = "> Ann: Can we ship Friday?\n>\n> The build is red.\n\nwhat's blocking this?";
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0][3], sent);

    // Claude Code 2.1.3xx logs what Herdr pastes inside its tags.
    let logged = format!("<pasted_content id=\"p1\">{sent}</pasted_content>");
    w.log(
        "s-1",
        &[user_line(&logged), answer_line("CI is red on main.")],
    );
    w.bridge.sweep().await.unwrap();
    assert_eq!(w.feishu.marks_on("om_m"), [mark::ON_ITS_WAY]);
    assert!(w.feishu.marks_left("om_m").is_empty(), "it landed");
    let texts = w.feishu.texts();
    assert!(
        !texts.iter().any(|t| t.contains("Can we ship Friday")),
        "not posted again as typed at the desk: {texts:?}"
    );
}

/// A turn's card is the bridge's own: its answer comes from the log, as
/// Feishu gives back only a stand-in for a JSON 2.0 card.
#[tokio::test]
async fn a_quoted_turn_card_carries_its_answer() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log(
        "s-1",
        &[
            user_line("how do I share this?"),
            answer_line("Wrap it in an Arc."),
            answer_line("Then lock a Mutex inside."),
        ],
    );
    w.bridge.update(|s| {
        s.topics
            .get_mut("om_root")
            .unwrap()
            .turn_cards
            .push(TurnCard {
                message_id: "om_card".into(),
                ordinal: 1,
                view: TurnView::Main,
                card_id: Some("card_1".into()),
                sequence: 3,
                at: None,
                len: None,
                session: None,
            })
    });
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_m".into(),
                text: plain("why a Mutex?"),
                quoted: Some("om_card".into()),
            },
        )
        .await
        .unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts[0][3],
        "> Wrap it in an Arc.\n>\n> Then lock a Mutex inside.\n\nwhy a Mutex?"
    );
    assert!(w.feishu.fetched.lock().unwrap().is_empty());
}

/// A quote the bridge can't read is never dropped quietly: the message
/// does not go, and the topic says why.
#[tokio::test]
async fn a_quote_that_cannot_be_read_stops_the_message() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.feishu
        .keep("om_gone", "text", "This message was recalled", true);
    let stand_in = json!({ "title": null, "elements": [[
        { "tag": "img", "image_key": "img_1" },
        { "tag": "text", "text": "请升级至最新版本客户端，以查看内容" }
    ]] });
    w.feishu
        .keep("om_card", "interactive", &stand_in.to_string(), false);
    w.feishu.keep(
        "om_pic",
        "image",
        &json!({ "image_key": "img_2" }).to_string(),
        false,
    );
    for (id, quoted, why) in [
        ("om_1", "om_gone", "recalled"),
        ("om_2", "om_card", "copy the part you mean"),
        ("om_3", "om_pic", "image"),
        ("om_4", "om_missing", "did not give"),
    ] {
        w.bridge
            .work(
                "om_root",
                Job::Message {
                    message_id: id.into(),
                    text: plain("look"),
                    quoted: Some(quoted.into()),
                },
            )
            .await
            .unwrap();
        assert_eq!(w.feishu.marks_on(id), [mark::FAILED]);
        assert!(w.feishu.texts().last().unwrap().contains(why));
    }
    assert!(w.herdr.calls("agent", "prompt").is_empty());
}

/// A quote with no words of the owner's opens the topic and goes with the
/// next message, which asks about it.
#[tokio::test]
async fn a_bare_quote_waits_for_the_next_message() {
    let w = world_with_default();
    w.feishu.keep_text("om_ann", "Deploy failed on step 3.");
    w.bridge
        .work(
            "om_root",
            Job::Mention {
                message_id: "om_root".into(),
                chat_id: "oc_1".into(),
                text: plain(""),
                quoted: Some("om_ann".into()),
            },
        )
        .await
        .unwrap();
    assert!(w.herdr.calls("agent", "start").is_empty());
    assert_eq!(
        w.bridge.topic("om_root").unwrap().held_quote.as_deref(),
        Some("Ann: Deploy failed on step 3.")
    );
    w.say_in("om_root", "om_m", "what went wrong?").await;
    assert_eq!(w.herdr.calls("agent", "start").len(), 1);
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts[0][3],
        "> Ann: Deploy failed on step 3.\n\nwhat went wrong?"
    );
    assert_eq!(w.bridge.topic("om_root").unwrap().held_quote, None);
}

#[tokio::test]
async fn a_bridge_command_with_a_quote_is_still_the_command() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "working", "s-1");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_m".into(),
                text: plain("//stop"),
                quoted: Some("om_ann".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(w.herdr.calls("agent", "send-keys").len(), 1);
    assert!(w.feishu.fetched.lock().unwrap().is_empty());
}

#[test]
fn quotes_go_above_the_words() {
    assert_eq!(with_quotes(&["a\n\nb"], "why?"), "> a\n>\n> b\n\nwhy?");
    assert_eq!(with_quotes(&["a", "b"], "both?"), "> a\n\n> b\n\nboth?");
    assert_eq!(with_quotes(&[], "plain"), "plain");
}

/// Claude Code reads a `/` command only at the start of a message: one
/// with a quote is refused, and a held quote waits past one.
#[tokio::test]
async fn a_slash_command_takes_no_quote() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.feishu.keep_text("om_ann", "Deploy failed.");
    w.bridge
        .work(
            "om_root",
            Job::Message {
                message_id: "om_1".into(),
                text: plain("/model opus"),
                quoted: Some("om_ann".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(w.feishu.marks_on("om_1"), [mark::FAILED]);
    assert!(w.herdr.calls("agent", "prompt").is_empty());

    w.bridge.update(|s| {
        s.topics.get_mut("om_root").unwrap().held_quote = Some("Deploy failed.".into())
    });
    w.say_in("om_root", "om_2", "/model opus").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts[0][3], "/model opus");
    assert_eq!(
        w.bridge.topic("om_root").unwrap().held_quote.as_deref(),
        Some("Deploy failed."),
        "still waiting for words"
    );
}

/// Herdr takes no line break in a start argument, so a first message with
/// one (every quote has one) is typed in once Claude Code is ready.
#[tokio::test]
async fn a_first_message_with_line_breaks_is_typed_in_once_ready() {
    let w = world_with_default();
    w.feishu.keep_text("om_ann", "Deploy failed on step 3.");
    w.bridge
        .work(
            "om_root",
            Job::Mention {
                message_id: "om_root".into(),
                chat_id: "oc_1".into(),
                text: plain("what went wrong?"),
                quoted: Some("om_ann".into()),
            },
        )
        .await
        .unwrap();
    let starts = w.herdr.calls("agent", "start");
    assert_eq!(starts.len(), 1);
    assert!(
        !starts[0].iter().any(|a| a.contains("Deploy")),
        "not an argument: {:?}",
        starts[0]
    );
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts.len(), 1);
    assert_eq!(
        prompts[0][3],
        "> Ann: Deploy failed on step 3.\n\nwhat went wrong?"
    );
    assert_eq!(w.feishu.marks_on("om_root"), [mark::ON_ITS_WAY]);
}

/// Claude Code once kept a two-line first message in its box after Herdr's
/// Return, with no log to show it never went: Return is pressed again.
#[tokio::test]
async fn a_message_left_in_the_box_gets_another_return() {
    let w = world_with_default();
    w.herdr.0.lock().unwrap().dropped_returns = 1;
    w.mention("om_root", "line one\nline two").await;
    assert_eq!(w.herdr.calls("agent", "prompt").len(), 1);
    let keys = w.herdr.calls("agent", "send-keys");
    assert_eq!(keys.len(), 1, "{keys:?}");
    assert_eq!(keys[0][3..], ["enter"]);
    assert_eq!(w.feishu.marks_on("om_root"), [mark::ON_ITS_WAY]);
}

/// A message the box keeps after every Return did not go, and says so: it
/// never wears the mark of one that landed.
#[tokio::test]
async fn a_message_the_box_keeps_is_not_sent() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.log("s-1", &[user_line("hi"), answer_line("Hello.")]);
    w.bridge.sweep().await.unwrap();
    w.herdr.0.lock().unwrap().dropped_returns = 1 + EXTRA_RETURNS;
    w.say_in("om_root", "om_m", "fix it").await;
    assert_eq!(
        w.herdr.calls("agent", "send-keys").len(),
        EXTRA_RETURNS,
        "Return pressed again, a few times at most"
    );
    assert_eq!(w.feishu.marks_on("om_m").last().unwrap(), mark::FAILED);
    assert!(w.feishu.texts().last().unwrap().contains("input box"));
    assert!(w.bridge.topic("om_root").unwrap().outbox.is_empty());
    for _ in 0..4 {
        w.bridge.sweep().await.unwrap();
    }
    assert_eq!(w.feishu.marks_left("om_m"), [mark::FAILED]);
}

/// Return is never pressed again once Herdr calls the agent blocked: it
/// would answer the dialog.
#[tokio::test]
async fn no_second_return_lands_on_a_dialog() {
    let w = world();
    w.with_topic("om_root", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    {
        let mut herd = w.herdr.0.lock().unwrap();
        herd.dropped_returns = 1;
        herd.blocks_on_prompt = true;
    }
    w.say_in("om_root", "om_m", "fix it").await;
    assert!(w.herdr.calls("agent", "send-keys").is_empty());
    assert_ne!(w.feishu.marks_on("om_m").last().unwrap(), mark::FAILED);
}

/// A typed first message never presses Return on a dialog, whether Herdr
/// calls the agent blocked or, as it can, idle with the dialog on screen.
#[tokio::test]
async fn a_typed_first_message_never_answers_a_dialog() {
    let w = world_with_default();
    w.herdr.0.lock().unwrap().start_status = Some("blocked");
    w.mention("om_root", "line one\nline two").await;
    assert!(w.herdr.calls("agent", "prompt").is_empty());
    assert_eq!(w.feishu.marks_on("om_root").last().unwrap(), mark::FAILED);
    assert!(w.feishu.texts().last().unwrap().contains("answer it"));

    let w = world_with_default();
    w.mention("om_root", "").await;
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    w.herdr
        .set_screen(&HerdrCLI::agent_name(&session_id), CHROME);
    w.say_in("om_root", "om_m", "line one\nline two").await;
    assert_eq!(w.herdr.calls("agent", "start").len(), 1);
    assert!(w.herdr.calls("agent", "prompt").is_empty());
    assert_eq!(w.feishu.marks_on("om_m").last().unwrap(), mark::FAILED);
}

/// A topic that opened straight into a turn, with no words of the bridge's
/// first, still knows its thread: a later message there finds it even under
/// another root, as Feishu may give a topic opened under a quoting reply.
#[tokio::test]
async fn a_topic_learns_its_thread_from_any_reply() {
    let w = world_with_default();
    w.mention("om_root", "fix it").await;
    let session_id = w.bridge.topic("om_root").unwrap().session_id;
    w.log(&session_id, &[user_line("fix it"), answer_line("Fixed.")]);
    w.herdr
        .set_status(&HerdrCLI::agent_name(&session_id), "idle");
    w.bridge.sweep().await.unwrap();
    assert!(w.feishu.texts().iter().any(|t| t.contains("Fixed.")));
    assert_eq!(
        w.bridge.topic("om_root").unwrap().thread_id.as_deref(),
        Some("omt_om_root")
    );
    let (job, _) = w.bridge.accept(&push_reply(
        "om_next",
        "om_q",
        "om_q",
        "omt_om_root",
        "and the tests?",
        false,
    ));
    assert!(matches!(job, Some((ref r, Job::Message { quoted: None, .. })) if r == "om_root"));
}

// ---- A topic someone else opened -----------------------------------------

/// Ann's topic, where Bob answered, the owner chimed in, and then @-ed the bot.
fn anns_topic(w: &World) {
    w.feishu.keep_thread(
        "omt_x",
        vec![
            said("om_x", "ou_ann", 1, "Should we drop Android 8?"),
            said("om_b", "ou_bob", 2, "Analytics says 2%.\nMostly tablets."),
            said("om_k", OWNER, 3, "hmm"),
            said("om_at", OWNER, 4, "@_user_1 what do you think?"),
        ],
    );
}

/// The first @-mention brings the discussion so far, everyone's, with
/// their names, and the bridge answers in that topic.
#[tokio::test]
async fn an_at_in_someone_elses_topic_brings_its_discussion() {
    let w = world_with_default();
    anns_topic(&w);
    w.bridge
        .work(
            "om_x",
            Job::Join {
                message_id: "om_at".into(),
                chat_id: "oc_1".into(),
                thread_id: "omt_x".into(),
                text: plain("what do you think?"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts[0][3],
        "> Ann: Should we drop Android 8?\n>\n> Bob: Analytics says 2%.\n> Mostly tablets.\n>\n> Kim: hmm\n\nwhat do you think?"
    );
    let topic = w.bridge.topic("om_x").unwrap();
    assert!(topic.shared);
    assert_eq!(topic.thread_id.as_deref(), Some("omt_x"));
    assert_eq!(topic.thread_upto, Some(4));
    assert_eq!(w.feishu.marks_on("om_at"), [mark::ON_ITS_WAY]);

    // From then on the owner's words there are theirs, unless they @ the bot.
    let (job, _) = w.bridge.accept(&push_reply(
        "om_k2",
        "om_x",
        "om_x",
        "omt_x",
        "Bob, agreed",
        false,
    ));
    assert!(job.is_none(), "talking with the people there");
    let (job, _) = w.bridge.accept(&push_reply(
        "om_at2",
        "om_x",
        "om_x",
        "omt_x",
        "and iOS 15?",
        true,
    ));
    assert!(matches!(job, Some((ref r, Job::Message { .. })) if r == "om_x"));
}

/// Each later @-mention brings only what was said since the last, and
/// leaves out the bridge's own messages.
#[tokio::test]
async fn a_later_at_brings_what_was_said_since() {
    let w = world();
    w.with_topic("om_x", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.bridge.update(|s| {
        let t = s.topics.get_mut("om_x").unwrap();
        t.shared = true;
        t.thread_id = Some("omt_x".into());
        t.thread_upto = Some(4);
    });
    let messages = vec![
        said("om_x", "ou_ann", 1, "Should we drop Android 8?"),
        said("om_at", OWNER, 4, "what do you think?"),
        said("om_card", APP_ID, 5, "a turn card"),
        said("om_k2", OWNER, 6, "Bob, agreed"),
        said("om_a2", "ou_ann", 7, "and iOS 15?"),
        said("om_at2", OWNER, 8, "and this?"),
    ];
    w.feishu.keep_thread("omt_x", messages);
    w.bridge
        .work(
            "om_x",
            Job::Message {
                message_id: "om_at2".into(),
                text: plain("and this?"),
                quoted: None,
            },
        )
        .await
        .unwrap();
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts[0][3],
        "> Kim: Bob, agreed\n>\n> Ann: and iOS 15?\n\nand this?"
    );
    assert_eq!(w.bridge.topic("om_x").unwrap().thread_upto, Some(8));
}

/// Without the member list the discussion still says who is who, by number;
/// an image is named where it stood; a recalled message is left out.
#[tokio::test]
async fn a_discussion_without_names_or_with_images_still_goes() {
    let w = world();
    w.with_topic("om_x", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.bridge.update(|s| {
        let t = s.topics.get_mut("om_x").unwrap();
        t.shared = true;
        t.thread_id = Some("omt_x".into());
    });
    w.feishu
        .refusing_members
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let mut picture = said("om_p", "ou_bob", 2, "");
    picture.msg_type = "image".into();
    picture.content = json!({ "image_key": "img_1" }).to_string();
    let mut gone = said("om_g", "ou_bob", 3, "oops");
    gone.deleted = true;
    w.feishu.keep_thread(
        "omt_x",
        vec![
            said("om_x", "ou_ann", 1, "Look at this crash"),
            picture,
            gone,
            said("om_a", "ou_ann", 4, "any idea?"),
            said("om_at", OWNER, 5, "why?"),
        ],
    );
    w.say_in("om_x", "om_at", "why?").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts[0][3],
        "> Member 1: Look at this crash\n>\n> Member 2: [image]\n>\n> Member 1: any idea?\n\nwhy?"
    );
}

/// A `/` command in a shared topic goes as typed; the discussion waits for
/// the next message with words.
#[tokio::test]
async fn a_command_in_a_shared_topic_leaves_the_discussion_for_later() {
    let w = world();
    w.with_topic("om_x", "s-1");
    w.herdr.add_agent("flow", "xf-s1", "idle", "s-1");
    w.bridge.update(|s| {
        let t = s.topics.get_mut("om_x").unwrap();
        t.shared = true;
        t.thread_id = Some("omt_x".into());
    });
    anns_topic(&w);
    w.say_in("om_x", "om_at", "/model opus").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(prompts[0][3], "/model opus");
    assert_eq!(w.bridge.topic("om_x").unwrap().thread_upto, None);
}

/// The owner's words to the bot (a bare @, an @-ed command, a `//dir`)
/// were for the bridge, not the people there: they stay out of the
/// discussion, and a `//` command there works without an @.
#[tokio::test]
async fn a_shared_topic_takes_commands_and_keeps_them_out_of_the_discussion() {
    let w = world();
    let addressed = |id: &str, at: u64, words: &str| Fetched {
        content: json!({ "text": format!("@_user_1 {words}") }).to_string(),
        mentions: vec![event::Mention {
            key: "@_user_1".into(),
            open_id: Some(BOT.into()),
            name: "Bridge".into(),
        }],
        ..said(id, OWNER, at, "")
    };
    let dir = format!("//dir {}", w.work_dir());
    w.feishu.keep_thread(
        "omt_x",
        vec![
            said("om_x", "ou_ann", 1, "Should we drop Android 8?"),
            addressed("om_at0", 2, ""),
            said("om_dir", OWNER, 3, &dir),
            addressed("om_cmd", 4, "/model opus"),
            said("om_b", "ou_bob", 5, "2% of users"),
            addressed("om_at", 6, "what do you think?"),
        ],
    );
    // A bare @ in a group with no folder: the bridge asks for one.
    w.bridge
        .work(
            "om_x",
            Job::Join {
                message_id: "om_at0".into(),
                chat_id: "oc_1".into(),
                thread_id: "omt_x".into(),
                text: plain(""),
                quoted: None,
            },
        )
        .await
        .unwrap();
    assert!(w.feishu.texts().last().unwrap().contains("//dir"));
    // The answer comes without an @, as the bridge asked for it.
    let (job, _) = w
        .bridge
        .accept(&push_reply("om_dir", "om_x", "om_x", "omt_x", &dir, false));
    let (root, job) = job.expect("a `//` command in a shared topic is the bridge's");
    w.bridge.work(&root, job).await.unwrap();
    assert!(w.feishu.marks_on("om_dir").is_empty());

    w.say_in("om_x", "om_at", "what do you think?").await;
    let prompts = w.herdr.calls("agent", "prompt");
    assert_eq!(
        prompts.last().unwrap()[3],
        "> Ann: Should we drop Android 8?\n>\n> Bob: 2% of users\n\nwhat do you think?"
    );
}
