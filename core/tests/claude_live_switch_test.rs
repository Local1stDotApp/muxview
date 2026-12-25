//! Switching a running Claude Code against a scripted one in Herdr, which
//! takes the keys as Claude Code 2.1.358 did when tried on 2026-12-25: its
//! pickers open while a turn runs too; `s` applies a pick to the session; a
//! model whose conversation is cached is asked about first; what the turn asks
//! waits until the picker is closed; what the desk left open takes every key;
//! and Esc with nothing open stops the turn. The commands run in a real shell.

mod shell_desk;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use muxview_core::prelude::*;
use shell_desk::ShellDesk;

const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Where the slider's mark stands for each level.
const MARKS: [usize; 5] = [1, 11, 20, 30, 40];
const MODELS: [&str; 3] = ["Opus", "Sonnet", "Haiku"];
/// The footer's words for the modes, in Shift+Tab's order; the last only where
/// Claude Code was started with it allowed.
const MODES: [(&str, &str); 5] = [
    ("⏵⏵ auto mode on", "auto"),
    ("⏸ manual mode on", "default"),
    ("⏵⏵ accept edits on", "acceptEdits"),
    ("⏸ plan mode on", "plan"),
    ("⏵⏵ bypass permissions on", "bypassPermissions"),
];

/// What has the input box's place.
#[derive(Debug, Clone, PartialEq)]
enum Up {
    Effort {
        level: usize,
        ultracode: bool,
    },
    Model {
        at: usize,
    },
    Question {
        to: usize,
    },
    Permission,
    /// A plan to approve, which Shift+Tab does.
    Plan,
    /// What becomes of the work in the background, asked on `/exit`.
    Exit,
    /// The list of all sessions, with what is typed into its own box.
    Sessions(&'static str),
    /// Left open at the desk, as Claude Code draws it, with the Escs it takes
    /// to close.
    Open(&'static str, usize),
}

const WORKFLOWS: Up = Up::Open(
    "  Dynamic workflows\n  ❯ ⏺ release-notes   16s · 4 agents\n\n  ↑/↓ to navigate · enter to view · esc to close",
    1,
);
const SETTINGS: Up = Up::Open(
    "  Settings  Status   Config   Usage   Stats\n\n  ⌕ Search settings…\n\n  ↑/↓ to navigate · esc to close",
    3,
);
/// What Esc does in a panel, by how many it still takes: one more only leaves
/// the search in the settings, and one before that clears it.
const ESC_DOES: [&str; 3] = ["esc to close", "esc to go back", "esc to clear"];
const TRANSCRIPT: Up = Up::Open(
    "  Showing detailed transcript · ctrl+o to toggle · ctrl+e to show all",
    1,
);

/// What the box takes an Esc for before the turn does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum First {
    /// Vim's keys, in INSERT.
    Insert,
    /// The files listed for an `@`: over the box, or under it.
    Files,
    /// The shortcuts `?` shows.
    Shortcuts,
}

/// Once so many keys were pressed, or so many commands ran on the server.
#[derive(Debug, Clone, Copy, PartialEq)]
enum When {
    Keys(usize),
    Commands(usize),
}

type Change = (When, fn(&mut Pane));

#[derive(Debug, Clone, Default, PartialEq)]
struct Pane {
    /// A turn runs.
    working: bool,
    /// The session's name, which takes the place of `ultracode` in the edge.
    name: Option<&'static str>,
    level: usize,
    ultracode: bool,
    /// A model that has no Ultracode.
    without_ultracode: bool,
    model: usize,
    /// The conversation is cached for the model.
    cached: bool,
    /// The turn asks for a permission once no picker is in the way.
    asks: bool,
    /// Slash commands wait for the turn to end, as in older versions.
    queues: bool,
    /// How many looks at its status still say `blocked` once nothing is open.
    /// Work in the background reported back behind a panel, and herdr-core and
    /// Rex, which go by Claude Code's own word ("waiting"), call that so.
    called_blocked: usize,
    /// It draws without the terminal's alternate screen: during a turn a panel
    /// stands over the box, which stays where it is.
    inline: bool,
    up: Option<Up>,
    draft: &'static str,
    /// Where it stands in `MODES`, and whether that goes on to Bypass.
    mode: usize,
    bypass: bool,
    /// The desk looks at one of the session's agents, and the row it is on
    /// under the box, the session's own being the first; or it is on the count
    /// of the work in the footer.
    agent_in_view: bool,
    row: Option<usize>,
    on_the_count: bool,
    /// The agent in view has ended.
    agent_ended: bool,
    first: Option<First>,
    /// For how many looks it reads no key, on a computer with a lot to do, and
    /// the keys that wait for it.
    stuck: usize,
    unread: Vec<String>,
    /// Shell commands in the background, and jobs to run later, which the
    /// screen says nothing of.
    shells: usize,
    jobs: usize,
    /// It runs apart from the terminal, which only shows it.
    apart: bool,
    /// How many lines of a panel the window has room for, 44 columns wide as a
    /// phone's terminal left it, and how far down it is; 0 for all of them. With
    /// fewer than seven there is none for the footer either.
    low: usize,
    scrolled: usize,
    /// The window ends under the box's first line.
    cut: bool,
    /// What happens in the terminal meanwhile.
    later: Option<Change>,
    /// The messages that reached the box.
    messages: Vec<String>,
    /// What went elsewhere: to the agent in view, or into a new session.
    astray: Vec<String>,
    agent_stopped: bool,
    approved: bool,
    /// What was typed or pressed, in order.
    keys: Vec<String>,
    stopped: bool,
    declined: bool,
}

impl Pane {
    fn happen(&mut self, now: When) {
        if let Some((_, change)) = self.later.take_if(|(when, _)| *when == now) {
            change(self);
        }
    }

    fn close(&mut self) {
        self.up = self.asks.then_some(Up::Permission);
    }

    fn press(&mut self, key: &str) {
        let twice = key == "esc" && self.keys.last().is_some_and(|last| last == "esc");
        self.keys.push(key.to_string());
        if self.stuck > 0 {
            return self.unread.push(key.to_string());
        }
        self.take(key, twice);
    }

    fn take(&mut self, key: &str, twice: bool) {
        match (self.up.clone(), key) {
            (Some(Up::Effort { .. }), "down") if self.low > 0 => {
                let end = self.picker().len().saturating_sub(self.low);
                self.scrolled = (self.scrolled + 1).min(end);
            }
            (Some(Up::Effort { level, ultracode }), _) => {
                let (level, ultracode) = match key {
                    "left" => (level.saturating_sub(1), ultracode),
                    "right" => ((level + 1).min(4), ultracode),
                    "tab" if !self.without_ultracode => (level, !ultracode),
                    "s" => {
                        (self.level, self.ultracode) = (level, ultracode);
                        return self.close();
                    }
                    "esc" => return self.close(),
                    _ => (level, ultracode),
                };
                self.up = Some(Up::Effort { level, ultracode });
            }
            (Some(Up::Model { at }), _) => match key {
                // Around the ends.
                "up" => self.up = Some(Up::Model { at: (at + 2) % 3 }),
                "down" => self.up = Some(Up::Model { at: (at + 1) % 3 }),
                "s" if at != self.model && self.cached => self.up = Some(Up::Question { to: at }),
                "s" => {
                    self.model = at;
                    self.close();
                }
                "esc" => self.close(),
                _ => {}
            },
            (Some(Up::Question { to }), "1") => {
                self.model = to;
                self.close();
            }
            (Some(Up::Question { to }), "2" | "esc") => self.up = Some(Up::Model { at: to }),
            (Some(Up::Question { .. }), _) => {}
            (Some(Up::Permission | Up::Plan), "esc") => self.declined = true,
            (Some(Up::Plan), "shift+tab") => self.approved = true,
            (Some(Up::Exit), "esc") => self.close(),
            (Some(Up::Permission | Up::Plan | Up::Exit), _) => {}
            (Some(Up::Sessions("")), "esc") => self.close(),
            (Some(Up::Sessions(_)), "esc") if twice => self.up = Some(Up::Sessions("")),
            (Some(Up::Sessions(_)), _) => {}
            (Some(Up::Open(panel, escs)), "esc") => {
                self.up = Some(Up::Open(panel, escs - 1));
                if escs == 1 {
                    self.close();
                }
            }
            (Some(Up::Open(..)), _) => {}
            (None, "down") if self.agent_in_view && self.shells > 0 && !self.on_the_count => {
                self.on_the_count = true;
            }
            (None, "down") if self.agent_in_view => {
                self.on_the_count = false;
                self.row = Some(self.row.map_or(0, |row| (row + 1).min(2)));
            }
            (None, "up") if self.row.is_some() => {
                self.row = self.row.and_then(|row| row.checked_sub(1));
            }
            // It stays on that row.
            (None, "enter") if self.row == Some(0) => self.agent_in_view = false,
            (None, "esc") if self.row.take().is_some() => {}
            (None, "esc") if std::mem::take(&mut self.on_the_count) => {}
            (None, "esc") if self.agent_in_view => self.agent_stopped = true,
            (None, "esc") if self.first.take().is_some() => {}
            (None, "esc") => self.stopped |= self.working,
            // In an empty box.
            (None, "left") if self.draft.is_empty() => self.up = Some(Up::Sessions("")),
            (None, "shift+tab") => {
                self.mode = (self.mode + 1) % (4 + usize::from(self.bypass));
            }
            // They go to the row, not to the box.
            (None, _) if self.row.is_some() || self.on_the_count => {}
            (None, "ctrl+u") => self.draft = "",
            (None, "s") => self.draft = "s",
            (None, _) => {}
        }
    }

    fn typed(&mut self, text: &str) {
        self.keys.push(text.to_string());
        let (level, ultracode) = (self.level, self.ultracode);
        match text {
            _ if matches!(self.up, Some(Up::Sessions(_))) => self.astray.push(text.to_string()),
            // What is up takes the words, or drops them.
            _ if self.up.is_some() => {}
            _ if self.queues && self.working => {}
            "/effort" => (self.up, self.scrolled) = (Some(Up::Effort { level, ultracode }), 0),
            "/model" => self.up = Some(Up::Model { at: self.model }),
            "/exit" if self.shells + self.jobs > 0 => self.up = Some(Up::Exit),
            "/exit" if self.apart => self.up = Some(Up::Sessions("")),
            _ if self.agent_in_view => self.astray.push(text.to_string()),
            _ => self.messages.push(format!("{}{text}", self.draft)),
        }
    }

    /// A panel in a terminal 44 columns wide.
    fn picker(&self) -> Vec<String> {
        let text = match self.up {
            Some(Up::Effort { level, ultracode }) => {
                let name = match level {
                    0 => "low ›".to_string(),
                    4 => "‹ max".to_string(),
                    _ => format!("‹ {} ›", LEVELS[level]),
                };
                let note = if level == 4 {
                    "\n  May use excessive tokens resulting in\n  long response times or overthinking. Use\n  sparingly for the hardest tasks.\n"
                } else {
                    "\n"
                };
                let state = if ultracode { "on" } else { "off" };
                format!(
                    "  Effort\n\n                 {name}\n{note}\n               Ultracode  {state}\n               tab to toggle\n\n  ←/→ to adjust · s to use this session\n  only · enter to save · esc to cancel"
                )
            }
            Some(Up::Model { at }) => {
                let intro = "  Select model\n  Your pick is the default for new\n  sessions. For other models, use --model.";
                let current = if at == self.model { " ✔" } else { "" };
                let row = format!("  ❯ {}. {}{current}", at + 1, MODELS[at]);
                // It lists one of them, the first with more to say of it.
                let list = match at {
                    0 => format!(
                        "\n{row}     The model for\n               complex work\n    ↓ 2 more"
                    ),
                    1 => format!("    ↑ 1 more\n{row}\n    ↓ 1 more"),
                    _ => format!("    ↑ 2 more\n{row}\n"),
                };
                format!(
                    "{intro}\n{list}\n  s to use this session only · enter to\n  save · esc to cancel"
                )
            }
            Some(Up::Question { to }) => format!(
                "  Switch model?\n  Your next response will be slower and\n  use more tokens\n\n  This conversation is cached for the\n  current model. Switching to {}\n  means the full history gets re-read.\n\n  ❯ 1. Yes, switch to {}\n\n  enter to confirm · esc to cancel",
                MODELS[to], MODELS[to]
            ),
            _ => String::new(),
        };
        text.lines().map(str::to_string).collect()
    }

    /// As much of it as the window has room for, marked where it goes on if more
    /// than two lines are out of sight.
    fn picker_part(&self) -> Vec<String> {
        let all = self.picker();
        let end = (self.scrolled + self.low).min(all.len());
        let mut shown = all[self.scrolled..end].to_vec();
        let mark = |line: Option<&mut String>, mark: &str| {
            if let Some(line) = line {
                let columns = line.chars().count();
                *line += &(" ".repeat(43 - columns) + mark);
            }
        };
        let hides = self.low + 2 < all.len();
        if hides && self.scrolled > 0 {
            mark(shown.first_mut(), "↑");
        }
        if hides && end < all.len() {
            mark(shown.last_mut(), "↓");
        }
        shown
    }

    /// With the escape sequences of what is drawn dim.
    fn screen(&self) -> String {
        let columns = if self.low > 0 { 44 } else { 80 };
        let rule = "─".repeat(columns);
        let panel = if self.inline { "─" } else { "▔" }.repeat(columns);
        let mut lines = vec!["● On it.".to_string(), String::new()];
        if self.working && !(self.agent_in_view && self.agent_ended) {
            lines.extend(["✽ Weeding… (12s · ↓ 1.2k tokens)".into(), String::new()]);
        }
        match &self.up {
            Some(Up::Effort { .. } | Up::Model { .. } | Up::Question { .. }) if self.low > 0 => {
                lines.push(panel);
                lines.extend(self.picker_part());
            }
            Some(Up::Effort { level, ultracode }) => {
                let at = MARKS[*level];
                let track = format!("{}▲{}", "─".repeat(at), "─".repeat(41 - at));
                let state = if *ultracode { "on" } else { "off" };
                let (switch, keys) = if self.without_ultracode {
                    (String::new(), "")
                } else {
                    (format!("      Ultracode  {state}"), "      tab to toggle")
                };
                lines.extend([
                    panel,
                    "  Effort".into(),
                    String::new(),
                    format!("     {track}{switch}"),
                    format!("     low     medium     high     xhigh      max{keys}"),
                    String::new(),
                    "  ←/→ to adjust · s to use this session only · enter to save · esc to cancel"
                        .into(),
                ]);
            }
            Some(Up::Model { at }) => {
                lines.extend([panel, "  Select model".into(), String::new()]);
                for (index, model) in MODELS.iter().enumerate() {
                    let cursor = if index == *at { "❯" } else { " " };
                    let current = if index == self.model { " ✔" } else { "" };
                    let number = index + 1;
                    lines.push(format!(
                        "  {cursor} {number}. {model}{current}     {model} 5.6"
                    ));
                }
                lines.extend([
                    format!("  ◐ {} effort ←/→ to adjust", LEVELS[self.level]),
                    "  s to use this session only · enter to save · esc to cancel".into(),
                ]);
            }
            Some(Up::Question { to }) => lines.extend([
                panel,
                "  Switch model?".into(),
                "  Your next response will be slower and use more tokens".into(),
                String::new(),
                format!("  ❯ 1. Yes, switch to {}", MODELS[*to]),
                "    2. No, go back".into(),
                String::new(),
                "  enter to confirm · esc to cancel".into(),
            ]),
            Some(Up::Permission) => lines.extend([
                rule.clone(),
                " Run a dynamic workflow?".into(),
                String::new(),
                "  Draft the release notes".into(),
                String::new(),
                "  ❯ 1. Yes, run it".into(),
                "    2. View raw script".into(),
                "    3. No".into(),
                String::new(),
                "  tab to amend · esc to cancel".into(),
            ]),
            Some(Up::Plan) => lines.extend([
                panel,
                "  Ready to code?".into(),
                "  Here is Claude's plan:".into(),
                "  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌".into(),
                "  Water the beans, then switch plan mode on again".into(),
                "  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌".into(),
                "  Would you like to proceed?".into(),
                "  ❯ 1. Yes, and auto-accept edits".into(),
                "    2. No, keep planning".into(),
                "  shift+tab to approve · esc to cancel".into(),
            ]),
            Some(Up::Exit) => lines.extend([
                panel,
                "  Background work is running".into(),
                "  The following will stop when you exit:".into(),
                String::new(),
                "  shell · npm run dev".into(),
                String::new(),
                "  ❯ 1. Exit and stop tasks".into(),
                "    2. Move to background and exit".into(),
                "    3. Stay".into(),
                String::new(),
                "  enter to confirm · esc to cancel".into(),
            ]),
            Some(Up::Sessions(draft)) => lines.extend([
                "  Your session moved to the background · enter to open · esc to return".into(),
                String::new(),
                "  ✻ garden    Water the beans          2m".into(),
                rule.clone(),
                match *draft {
                    "" => "❯\u{A0}describe a task for a new session".to_string(),
                    draft => format!("❯\u{A0}{draft}"),
                },
                rule.clone(),
                match *draft {
                    "" => "  enter to return · space to reply · ctrl+x to remove".into(),
                    _ => "  enter to create · esc twice to clear · ctrl+f to find".into(),
                },
            ]),
            Some(Up::Open(shown, escs)) => {
                let shown = shown.replace(ESC_DOES[0], ESC_DOES[escs - 1]);
                // The transcript's own edge is a bare rule everywhere.
                let edge = if shown.contains("transcript") {
                    rule.clone()
                } else {
                    panel
                };
                lines.extend([edge, shown]);
            }
            None => {}
        }
        let alone = matches!(
            self.up,
            Some(Up::Permission | Up::Plan | Up::Exit | Up::Sessions(_))
        );
        let beside = self.inline && self.working && !alone;
        if self.up.is_none() || beside {
            let agent = self.agent_in_view.then_some("@seed-check");
            let label = agent.or(self.name);
            let label = label.or(self.ultracode.then_some("ultracode"));
            let top = match label {
                Some(label) => format!("{} {label} ─", "─".repeat(columns - 3 - label.len())),
                None => rule.clone(),
            };
            let hint = if self.agent_in_view && self.draft.is_empty() {
                "\u{1B}[2mMessage @seed-check…\u{1B}[22m"
            } else {
                self.draft
            };
            let mut footer = format!("  {} (shift+tab to cycle)", MODES[self.mode].0);
            if self.shells > 0 {
                footer.push_str(&format!(" · {} shell", self.shells));
            }
            if self.on_the_count {
                footer.push_str(" · enter to view tasks");
            }
            if let Some(row) = self.row {
                footer = ["  ↑/↓ to select", "  enter to view · x to stop"][row.min(1)].into();
            }
            let files = [
                "    + seeds-1.txt".to_string(),
                "    + seeds-2.txt".to_string(),
            ];
            let lists = self.first == Some(First::Files);
            lines.push(String::new());
            if lists && !self.inline {
                lines.extend(files.clone());
            }
            lines.extend([top, format!("❯\u{A0}{hint}")]);
            if self.cut {
                return lines.join("\n");
            }
            lines.push(rule);
            match self.first {
                Some(First::Insert) => footer = format!("  -- INSERT --{}", &footer[1..]),
                Some(First::Shortcuts) => {
                    footer =
                        "  ! for shell mode     esc twice to clear input\n  / for commands".into();
                }
                _ => {}
            }
            if lists && self.inline {
                lines.extend(files);
            } else if self.low == 0 || self.low > 6 {
                lines.push(footer);
            }
            if self.agent_in_view || self.row.is_some() {
                lines.push(String::new());
                let rows = ["main", "seed-check  Check the seeds   12s", "guide"];
                let shown = match (self.agent_ended, self.agent_in_view) {
                    (true, viewed) => 1 + usize::from(viewed),
                    _ => 3,
                };
                for (at, row) in rows.iter().take(shown).enumerate() {
                    let chosen = if self.row == Some(at) { "❯" } else { " " };
                    let viewed = at == usize::from(self.agent_in_view);
                    let mark = if viewed { "●" } else { "◯" };
                    lines.push(format!("{chosen} {mark} {row}"));
                }
            }
        }
        lines.join("\n")
    }

    /// What `herdr` prints for `words`.
    fn answer(&mut self, words: &[&str]) -> String {
        let done = r#"{"id":"cli:agent","result":{"type":"ok"}}"#.to_string();
        match words {
            ["pane", "get", _] => {
                r#"{"result":{"pane":{"scroll":{"offset_from_bottom":0,"viewport_rows":40}}}}"#
                    .into()
            }
            ["agent", "read", _, options @ ..] => {
                let screen = self.screen();
                self.stuck = self.stuck.saturating_sub(1);
                if self.stuck == 0 {
                    for key in std::mem::take(&mut self.unread) {
                        self.take(&key, false);
                    }
                }
                if options.contains(&"ansi") {
                    screen
                } else {
                    ClaudeInputBox::plain_text(&screen)
                }
            }
            ["agent", "send-keys", _, keys @ ..] => {
                for key in keys {
                    self.press(key);
                    self.happen(When::Keys(self.keys.len()));
                }
                done
            }
            ["agent", "prompt", _, _] if self.called_blocked > 0 => {
                r#"{"error":{"code":"agent_blocked","message":"w1:p1 is blocked"}}"#.into()
            }
            ["agent", "prompt", _, text] => {
                self.typed(text);
                done
            }
            ["agent", "get", _] => {
                format!(
                    r#"{{"id":"cli:agent:get","result":{{"agent":{},"type":"agent_info"}}}}"#,
                    self.info()
                )
            }
            ["agent", "list"] => {
                format!(
                    r#"{{"id":"cli:agent:list","result":{{"agents":[{}],"type":"agent_list"}}}}"#,
                    self.info()
                )
            }
            other => panic!("herdr {other:?}"),
        }
    }

    fn info(&mut self) -> String {
        let status = match self.up {
            Some(Up::Permission | Up::Plan | Up::Exit) => "blocked",
            _ if self.called_blocked > 0 => {
                if self.up.is_none() {
                    self.called_blocked -= 1;
                }
                "blocked"
            }
            _ if self.working => "working",
            _ => "idle",
        };
        format!(r#"{{"agent":"claude","agent_status":"{status}","pane_id":"w1:p1"}}"#)
    }
}

struct Desk {
    pane: Arc<Mutex<Pane>>,
    shell: ShellDesk,
    /// Which commands find the server out of reach, by their number.
    lost: Vec<usize>,
    commands: AtomicUsize,
}

impl Desk {
    fn new(pane: Pane) -> (Arc<Desk>, AgentRemote) {
        Desk::losing(pane, &[])
    }

    fn losing(pane: Pane, lost: &[usize]) -> (Arc<Desk>, AgentRemote) {
        let pane = Arc::new(Mutex::new(pane));
        let on_screen = pane.clone();
        let desk = Arc::new(Desk {
            pane,
            shell: ShellDesk::new(move |words| on_screen.lock().unwrap().answer(words)),
            lost: lost.to_vec(),
            commands: AtomicUsize::new(0),
        });
        (desk.clone(), AgentRemote::new(desk))
    }

    fn pane(&self) -> Pane {
        self.pane.lock().unwrap().clone()
    }

    /// The keys pressed since the last time this was asked.
    fn keys(&self) -> String {
        std::mem::take(&mut self.pane.lock().unwrap().keys).join(" ")
    }
}

impl AgentHost for Desk {
    fn id(&self) -> String {
        // Each a server of its own.
        format!("scripted-switch-{:p}", Arc::as_ptr(&self.pane))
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
        let number = self.commands.fetch_add(1, Ordering::Relaxed) + 1;
        if self.lost.contains(&number) {
            return Err(AgentError::io("studio does not answer"));
        }
        let output = self.shell.exec(command);
        self.pane.lock().unwrap().happen(When::Commands(number));
        Ok(output)
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

fn agent() -> HerdrAgent {
    let mut agent = HerdrAgent::new("w1:p1");
    agent.agent = Some("claude".to_string());
    agent
}

fn done(effort: &str) -> ClaudeSwitchOutcome {
    ClaudeSwitchOutcome::Done {
        effort: Some(effort.to_string()),
    }
}

fn code<T: std::fmt::Debug>(outcome: Result<T>) -> String {
    match outcome.unwrap_err() {
        AgentError::Herdr(error) => error.code,
        other => panic!("{other:?}"),
    }
}

/// At rest and during a turn, whatever the box's edge says, with the
/// terminal's alternate screen or without.
#[test]
fn effort_and_ultracode_switch_each_on_its_own() {
    for (working, name, inline) in [
        (false, None, false),
        (true, None, false),
        (true, Some("red-kite"), false),
        (false, None, true),
        (true, None, true),
        (true, Some("red-kite"), true),
    ] {
        let (desk, remote) = Desk::new(Pane {
            working,
            name,
            inline,
            level: 1,
            ..Pane::default()
        });
        assert_eq!(
            done("medium"),
            remote.switch_ultracode(&agent(), true).unwrap()
        );
        assert_eq!("/effort tab s", desk.keys());
        assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
        assert_eq!("/effort right right right s", desk.keys());
        let pane = desk.pane();
        assert_eq!((4, true), (pane.level, pane.ultracode));
        assert_eq!(
            done("max"),
            remote.switch_ultracode(&agent(), false).unwrap()
        );
        assert_eq!("/effort tab s", desk.keys());
        // Already so, by the desk: the picker is closed again.
        assert_eq!(
            done("max"),
            remote.switch_ultracode(&agent(), false).unwrap()
        );
        assert_eq!("/effort esc", desk.keys());
        assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
        assert_eq!("/effort esc", desk.keys());
        let pane = desk.pane();
        assert_eq!(
            (4, false, false),
            (pane.level, pane.ultracode, pane.stopped)
        );
    }
}

#[test]
fn a_model_without_ultracode_says_so() {
    let (desk, remote) = Desk::new(Pane {
        without_ultracode: true,
        ..Pane::default()
    });
    let refused = code(remote.switch_ultracode(&agent(), true));
    assert_eq!(ClaudeLiveSwitch::CHOICE_MISSING, refused);
    assert_eq!("/effort esc", desk.keys());
    assert_eq!(
        done("high"),
        remote.switch_effort(&agent(), "high").unwrap()
    );
}

/// The person answers it; the turn goes on meanwhile.
#[test]
fn a_model_is_asked_about_during_a_turn_too() {
    for inline in [false, true] {
        a_model_is_asked_about(inline);
    }
}

fn a_model_is_asked_about(inline: bool) {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        cached: true,
        ultracode: true,
        inline,
        ..Pane::default()
    });
    let ask = || match remote.switch_model(&agent(), "haiku").unwrap() {
        ClaudeSwitchOutcome::Question { question, .. } => question,
        other => panic!("{other:?}"),
    };
    assert_eq!("Switch model?", ask().title);
    remote.answer(&agent(), "2").unwrap();
    assert_eq!("/model down down s 2 esc", desk.keys());
    let pane = desk.pane();
    assert_eq!((0, None, false), (pane.model, pane.up, pane.stopped));

    ask();
    remote.answer(&agent(), "1").unwrap();
    assert_eq!("/model down down s 1", desk.keys());
    assert_eq!((2, None), (desk.pane().model, desk.pane().up));

    // Answered at the desk meanwhile: a digit would be typed into the box.
    let gone = code(remote.answer(&agent(), "1"));
    assert_eq!(ClaudeLiveSwitch::MENU_MISSING, gone);
    assert_eq!("", desk.keys());
}

/// A permission the turn asks for while the picker is up shows as it closes.
/// It is the person's to answer: Esc would turn it down.
#[test]
fn what_the_turn_asks_meanwhile_is_left_alone() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        asks: true,
        ..Pane::default()
    });
    assert_eq!(
        done("high"),
        remote.switch_effort(&agent(), "high").unwrap()
    );
    let pane = desk.pane();
    assert_eq!(
        (2, Some(Up::Permission), false),
        (pane.level, pane.up, pane.declined)
    );
    assert_eq!("/effort right right s", desk.keys());
    // While it is up, nothing is switched, and nothing typed.
    let asked = code(remote.switch_effort(&agent(), "low"));
    assert_eq!(HerdrError::AGENT_BLOCKED, asked);
    assert_eq!("", desk.keys());
}

/// A panel left open at the desk takes every key, and Herdr reads it as idle:
/// a message went into the settings' search, or was lost. It is closed first,
/// and a turn that runs under it goes on.
#[test]
fn what_the_desk_left_open_is_closed_for_a_message_or_a_switch() {
    for (open, esc, working, inline) in [
        (WORKFLOWS, "esc", true, false),
        (WORKFLOWS, "esc", false, true),
        (WORKFLOWS, "esc", true, true),
        (SETTINGS, "esc esc esc", true, false),
        (TRANSCRIPT, "esc", true, false),
        (TRANSCRIPT, "esc", true, true),
        (Up::Model { at: 1 }, "esc", true, true),
    ] {
        let (desk, remote) = Desk::new(Pane {
            working,
            inline,
            up: Some(open.clone()),
            ..Pane::default()
        });
        remote.prompt(&agent(), "Water the beans").unwrap();
        assert_eq!(format!("{esc} Water the beans"), desk.keys());
        let after = desk.pane();
        assert_eq!(
            (vec!["Water the beans".to_string()], None, false),
            (after.messages, after.up, after.stopped),
            "{open:?} {working} {inline}"
        );
    }
    for inline in [false, true] {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            inline,
            up: Some(WORKFLOWS),
            ..Pane::default()
        });
        let switched = remote.switch_effort(&agent(), "medium").unwrap();
        assert_eq!(done("medium"), switched);
        assert_eq!("esc /effort right s", desk.keys());
        assert!(!desk.pane().stopped);
    }
    let (desk, remote) = Desk::new(Pane {
        up: Some(WORKFLOWS),
        ..Pane::default()
    });
    assert!(remote.switch_permission_mode(&agent(), "auto").unwrap());
    assert_eq!("esc", desk.keys());
}

/// herdr-core and Rex call a session blocked once something waits behind an
/// open panel. That asks nothing: it is closed all the same, and the message
/// goes once they have seen it gone.
#[test]
fn a_panel_called_blocked_is_closed_too() {
    let desk = || {
        Desk::new(Pane {
            called_blocked: 2,
            up: Some(WORKFLOWS),
            ..Pane::default()
        })
    };
    let blocked = agent().with_status(HerdrAgentStatus::Blocked);
    let (at_desk, remote) = desk();
    remote.prompt(&blocked, "Water the beans").unwrap();
    assert_eq!("esc Water the beans", at_desk.keys());
    assert_eq!(vec!["Water the beans"], at_desk.pane().messages);
    let (at_desk, remote) = desk();
    assert_eq!(done("max"), remote.switch_effort(&blocked, "max").unwrap());
    assert_eq!("esc /effort right right right right s", at_desk.keys());

    // What does ask is left alone, and the multiplexer turns the message away.
    let (at_desk, remote) = Desk::new(Pane {
        called_blocked: 1,
        up: Some(Up::Permission),
        ..Pane::default()
    });
    let asked = code(remote.prompt(&blocked, "Water the beans"));
    assert_eq!(HerdrError::AGENT_BLOCKED, asked);
    assert_eq!("", at_desk.keys());
}

/// Esc would turn it down: it is the person's to answer.
#[test]
fn what_asks_something_is_not_closed() {
    for (up, inline) in [
        (Up::Question { to: 1 }, false),
        (Up::Question { to: 1 }, true),
        (Up::Permission, false),
    ] {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            inline,
            up: Some(up.clone()),
            ..Pane::default()
        });
        let asked = HerdrError::AGENT_BLOCKED;
        assert_eq!(asked, code(remote.prompt(&agent(), "Water the beans")));
        assert_eq!(asked, code(remote.switch_effort(&agent(), "max")));
        assert_eq!(asked, code(remote.switch_model(&agent(), "haiku")));
        assert_eq!("", desk.keys(), "{up:?} {inline}");
        assert_eq!(Some(up), desk.pane().up);
    }
}

/// The permission a turn asked for under a panel shows as that one closes.
#[test]
fn what_a_panel_hid_is_not_turned_down() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        asks: true,
        up: Some(SETTINGS),
        ..Pane::default()
    });
    let asked = code(remote.prompt(&agent(), "Water the beans"));
    assert_eq!(HerdrError::AGENT_BLOCKED, asked);
    assert_eq!("esc esc esc", desk.keys());
    let pane = desk.pane();
    assert_eq!((Some(Up::Permission), false), (pane.up, pane.declined));
    assert!(pane.messages.is_empty());
}

/// An older Claude Code keeps the command for the turn's end. No picker is up
/// then, and Esc would stop the turn.
#[test]
fn a_picker_that_does_not_open_stops_nothing() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        queues: true,
        ..Pane::default()
    });
    let missing = code(remote.switch_effort(&agent(), "high"));
    assert_eq!(ClaudeLiveSwitch::MENU_MISSING, missing);
    assert_eq!("/effort", desk.keys());
    assert!(!desk.pane().stopped);
}

#[test]
fn a_draft_in_the_box_is_not_joined() {
    let (desk, remote) = Desk::new(Pane {
        draft: "Water the",
        ..Pane::default()
    });
    let held = code(remote.switch_ultracode(&agent(), true));
    assert_eq!(HerdrError::INPUT_NOT_EMPTY, held);
    assert_eq!("", desk.keys());
}

/// A message that a Stop brought back is in the client's box and in Claude
/// Code's: there it is in the way.
#[test]
fn a_message_taken_back_is_cleared_before_a_switch() {
    let (desk, remote) = Desk::new(Pane {
        draft: "Water the beans",
        ..Pane::default()
    });
    // Something else than what the client has.
    remote.took_back(&agent().id(), "Sow the peas");
    let held = code(remote.switch_effort(&agent(), "max"));
    assert_eq!(HerdrError::INPUT_NOT_EMPTY, held);
    remote.took_back(&agent().id(), "Water the beans");
    assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
    assert_eq!("", desk.pane().draft);
}

/// `/exit` would end the turn.
#[test]
fn a_restart_waits_for_the_turn() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        ..Pane::default()
    });
    let options = AgentStartOptions::default();
    let busy = code(remote.restart(&agent(), "0b8f7f1e", &options, "garden"));
    assert_eq!(ClaudeLiveSwitch::AGENT_BUSY, busy);
    assert_eq!("", desk.keys());
}

/// The row of an agent stays while the desk looks at it, and says nothing of
/// its end. The way leads back before `/exit`, which would go to that agent.
#[test]
fn a_restart_leaves_an_agent_that_ended_in_view() {
    let (desk, remote) = Desk::new(Pane {
        agent_in_view: true,
        agent_ended: true,
        jobs: 1,
        ..Pane::default()
    });
    let options = AgentStartOptions::default();
    let _ = remote.restart(&agent(), "0b8f7f1e", &options, "garden");
    assert!(desk.keys().starts_with("down enter /exit"));
    assert!(desk.pane().astray.is_empty());
}

/// One round of Shift+Tab goes through every mode and stops at the one wanted.
#[test]
fn the_mode_is_walked_to_on_the_server() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        bypass: true,
        ..Pane::default()
    });
    let switch = |mode: &str| remote.switch_permission_mode(&agent(), mode).unwrap();
    assert!(switch("plan"));
    assert_eq!("shift+tab shift+tab shift+tab", desk.keys());
    assert!(switch("plan"));
    assert_eq!("", desk.keys());
    assert!(switch("default"));
    assert_eq!("shift+tab shift+tab shift+tab", desk.keys());
    // One it is never at.
    assert!(!switch("dontAsk"));
    assert_eq!(1, desk.pane().mode);

    // Started without Bypass allowed, it comes round to where it was.
    let (desk, remote) = Desk::new(Pane {
        mode: 1,
        ..Pane::default()
    });
    let bypass = remote.switch_permission_mode(&agent(), "bypassPermissions");
    assert!(!bypass.unwrap());
    assert_eq!((1, 4), (desk.pane().mode, desk.pane().keys.len()));
}

/// Shift+Tab approves a plan, or an edit, that asks between two of them.
#[test]
fn a_plan_that_comes_up_on_the_way_is_not_approved() {
    let before_the_walk = [When::Commands(1), When::Commands(2)];
    for when in [When::Keys(1), When::Keys(2)]
        .into_iter()
        .chain(before_the_walk)
    {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            later: Some((when, |pane| pane.up = Some(Up::Plan))),
            ..Pane::default()
        });
        let asked = code(remote.switch_permission_mode(&agent(), "plan"));
        assert_eq!(HerdrError::AGENT_BLOCKED, asked, "{when:?}");
        let pane = desk.pane();
        assert!(!pane.approved && !pane.declined, "{when:?}");
    }
}

/// The desk closes the picker while a switch is on its way: its arrow would
/// open the list of sessions, its `s` would stay in the box, and Esc would stop
/// the turn.
#[test]
fn a_picker_closed_at_the_desk_gets_no_more_keys() {
    let switch = |commands: usize, level: usize| {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            level: 1,
            later: Some((When::Commands(commands), |pane| pane.up = None)),
            ..Pane::default()
        });
        let switched = remote.switch_effort(&agent(), LEVELS[level]);
        let pane = desk.pane();
        let had = format!("{commands} {}", pane.keys.join(" "));
        assert_eq!((None, ""), (pane.up, pane.draft), "{had}");
        assert!(!pane.stopped, "{had}");
        assert!(switched.is_err() || pane.level == level, "{had}");
    };
    // Each waits some seconds for the picker that is gone.
    std::thread::scope(|threads| {
        for commands in 3..=9 {
            for level in 0..3 {
                threads.spawn(move || switch(commands, level));
            }
        }
    });
}

/// A command that gets no answer is no reason to press a key again, or to leave
/// a picker up over what the turn may ask.
#[test]
fn a_look_that_fails_is_not_the_end() {
    let working = |up: Option<Up>| Pane {
        working: true,
        up,
        ..Pane::default()
    };
    let lose = |lost: usize| {
        let (desk, remote) = Desk::losing(working(Some(WORKFLOWS)), &[lost, lost + 1]);
        let sent = remote.prompt(&agent(), "Water the beans");
        let pane = desk.pane();
        assert!(!pane.stopped, "{lost}");
        assert_eq!(sent.is_ok(), !pane.messages.is_empty(), "{lost}");

        let (desk, remote) = Desk::losing(working(None), &[lost, lost + 1]);
        let switched = remote.switch_effort(&agent(), "high");
        let pane = desk.pane();
        assert!(!pane.stopped, "{lost}");
        assert_eq!((None, ""), (pane.up, pane.draft), "{lost}");
        assert!(switched.is_err() || pane.level == 2, "{lost}");
    };
    std::thread::scope(|threads| {
        for lost in 1..=8 {
            threads.spawn(move || lose(lost));
        }
    });
}

/// The desk went to look at one of the session's agents: a message typed there
/// is that agent's, and Esc stops it.
#[test]
fn a_message_goes_to_the_session_not_to_the_agent_in_view() {
    for (row, shells, way) in [
        (None, 0, "down enter"),
        (None, 1, "down down enter"),
        (Some(0), 0, "enter"),
        (Some(2), 0, "up up enter"),
    ] {
        let pane = Pane {
            working: true,
            agent_in_view: true,
            row,
            shells,
            ..Pane::default()
        };
        let (desk, remote) = Desk::new(pane.clone());
        remote.prompt(&agent(), "Water the beans").unwrap();
        assert_eq!(format!("{way} Water the beans"), desk.keys());
        let after = desk.pane();
        assert_eq!(vec!["Water the beans"], after.messages);
        assert!(!after.stopped && !after.agent_stopped && after.astray.is_empty());

        // It is on the session's row then, which Esc leaves first.
        let (desk, remote) = Desk::new(pane);
        remote.stop(&agent()).unwrap();
        assert_eq!(format!("{way} esc esc"), desk.keys());
        let after = desk.pane();
        assert!(after.stopped && !after.agent_stopped);
    }
    // A switch is for the whole session there too, and leaves the view alone.
    let (desk, remote) = Desk::new(Pane {
        agent_in_view: true,
        ..Pane::default()
    });
    assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
    assert!(remote.switch_permission_mode(&agent(), "plan").unwrap());
    assert!(desk.pane().agent_in_view);
}

/// Left in an empty box opens it at the desk. A message typed there starts
/// another session.
#[test]
fn the_list_of_sessions_is_left_for_a_message() {
    for (draft, way) in [("", "esc"), ("sow the peas", "esc esc esc")] {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            up: Some(Up::Sessions(draft)),
            ..Pane::default()
        });
        remote.prompt(&agent(), "Water the beans").unwrap();
        assert_eq!(format!("{way} Water the beans"), desk.keys());
        let pane = desk.pane();
        assert_eq!(vec!["Water the beans"], pane.messages);
        assert!(pane.astray.is_empty() && !pane.stopped);
    }
    // A switch throws nothing away that was typed at the desk.
    let (desk, remote) = Desk::new(Pane {
        up: Some(Up::Sessions("sow the peas")),
        ..Pane::default()
    });
    let held = HerdrError::INPUT_NOT_EMPTY;
    assert_eq!(held, code(remote.switch_effort(&agent(), "max")));
    assert_eq!(held, code(remote.switch_permission_mode(&agent(), "plan")));
    assert_eq!("", desk.keys());
}

/// The desk went down to the rows under the box, or to the count before them.
/// Esc only leaves those, and the footer names no mode meanwhile.
#[test]
fn the_rows_under_the_box_are_left_first() {
    for (agent_in_view, row, on_the_count) in [
        (false, Some(0), false),
        (false, Some(2), false),
        (false, None, true),
        (true, Some(1), false),
    ] {
        let pane = Pane {
            working: true,
            agent_in_view,
            row,
            shells: 1,
            on_the_count,
            ..Pane::default()
        };
        let (desk, remote) = Desk::new(pane.clone());
        assert!(remote.switch_permission_mode(&agent(), "default").unwrap());
        assert_eq!("esc shift+tab", desk.keys());
        let after = desk.pane();
        assert!(!after.stopped && !after.agent_stopped);
        assert_eq!(agent_in_view, after.agent_in_view);

        if !agent_in_view {
            let (desk, remote) = Desk::new(pane);
            remote.stop(&agent()).unwrap();
            assert_eq!("esc esc", desk.keys());
            assert!(desk.pane().stopped);
        }
    }
}

/// Esc only closes a panel that is open.
#[test]
fn a_turn_is_stopped_from_behind_a_panel_too() {
    for (up, way) in [
        (None, "esc"),
        (Some(WORKFLOWS), "esc esc"),
        (Some(SETTINGS), "esc esc esc esc"),
        (Some(Up::Sessions("")), "esc esc"),
    ] {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            up,
            ..Pane::default()
        });
        remote.stop(&agent()).unwrap();
        assert_eq!(way, desk.keys());
        assert!(desk.pane().stopped);
    }
}

/// So it is from a box that takes an Esc for something else first.
#[test]
fn a_turn_is_stopped_past_what_the_box_takes_esc_for() {
    for (first, inline) in [
        (First::Insert, false),
        (First::Files, false),
        (First::Files, true),
        (First::Shortcuts, false),
    ] {
        let (desk, remote) = Desk::new(Pane {
            working: true,
            first: Some(first),
            draft: if first == First::Files {
                "Sow @see"
            } else {
                ""
            },
            inline,
            ..Pane::default()
        });
        remote.stop(&agent()).unwrap();
        assert_eq!("esc esc", desk.keys(), "{first:?}");
        assert!(desk.pane().stopped);
    }
}

/// Esc would answer it, and the turn would go on.
#[test]
fn a_question_about_a_switch_is_not_answered_by_a_stop() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        up: Some(Up::Question { to: 1 }),
        ..Pane::default()
    });
    let missing = code(remote.stop(&agent()));
    assert_eq!(ClaudeLiveSwitch::MENU_MISSING, missing);
    assert_eq!("", desk.keys());
}

/// A Claude Code that is slow to read an Esc would read two, and the second
/// stops the turn.
#[test]
fn an_esc_is_not_sent_twice_to_a_slow_claude_code() {
    let (desk, remote) = Desk::new(Pane {
        working: true,
        up: Some(WORKFLOWS),
        stuck: 16,
        ..Pane::default()
    });
    remote.prompt(&agent(), "Water the beans").unwrap();
    assert_eq!("esc Water the beans", desk.keys());
    let pane = desk.pane();
    assert_eq!(vec!["Water the beans"], pane.messages);
    assert!(!pane.stopped);
}

/// The keys that clear it go to the row the desk is on, not to the box.
#[test]
fn a_draft_is_cleared_from_a_row_under_the_box_too() {
    for (row, on_the_count) in [(Some(1), false), (None, true)] {
        let (desk, remote) = Desk::new(Pane {
            draft: "Sow the peas",
            row,
            on_the_count,
            shells: 1,
            working: true,
            ..Pane::default()
        });
        remote.prompt(&agent(), "Water the beans").unwrap();
        let pane = desk.pane();
        assert_eq!(vec!["Water the beans"], pane.messages);
        assert!(!pane.stopped && desk.keys().starts_with("esc ctrl+"));
    }
}

/// The keys of two go one after the other: a message in the picker would be
/// lost, and its Enter would save what the picker stands at.
#[test]
fn a_message_waits_for_the_switch_under_way() {
    let (desk, remote) = Desk::new(Pane::default());
    std::thread::scope(|scope| {
        scope.spawn(|| remote.switch_effort(&agent(), "max").unwrap());
        while desk.pane().up.is_none() {
            std::thread::yield_now();
        }
        remote.prompt(&agent(), "Water the beans").unwrap();
    });
    assert_eq!(
        "/effort right right right right s Water the beans",
        desk.keys()
    );
    assert_eq!(vec!["Water the beans"], desk.pane().messages);
}

/// What the box held is cleared, a line that ran as a shell command would have
/// been among it.
#[test]
fn a_draft_is_cleared_before_a_message() {
    let (desk, remote) = Desk::new(Pane {
        draft: "Sow the peas",
        ..Pane::default()
    });
    remote.prompt(&agent(), "Water the beans").unwrap();
    assert_eq!(vec!["Water the beans"], desk.pane().messages);
}

/// Under eight lines Claude Code's box is cut off under its message.
#[test]
fn a_box_without_its_lower_edge_is_one() {
    for draft in ["", "Sow the peas"] {
        let (desk, remote) = Desk::new(Pane {
            cut: true,
            draft,
            ..Pane::default()
        });
        remote.prompt(&agent(), "Water the beans").unwrap();
        assert_eq!(vec!["Water the beans"], desk.pane().messages);
        assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
        assert!(desk.pane().astray.is_empty());
    }
}

/// The window a phone's terminal leaves behind is a few lines high.
#[test]
fn a_low_window_is_switched_in_too() {
    for low in [3, 4, 6, 7, 8, 9, 10, 11, 12] {
        let (desk, remote) = Desk::new(Pane {
            low,
            level: 1,
            ..Pane::default()
        });
        assert_eq!(done("max"), remote.switch_effort(&agent(), "max").unwrap());
        assert_eq!("/effort right right right s", desk.keys());
        assert_eq!(
            done("max"),
            remote.switch_ultracode(&agent(), true).unwrap()
        );
        assert_eq!(
            done("max"),
            remote.switch_ultracode(&agent(), true).unwrap()
        );
        let pane = desk.pane();
        assert_eq!(
            (4, true, None),
            (pane.level, pane.ultracode, pane.up),
            "{low}"
        );
    }
    let (desk, remote) = Desk::new(Pane {
        low: 6,
        ..Pane::default()
    });
    remote.switch_model(&agent(), "haiku").unwrap();
    assert_eq!(
        (2, "/model down down s"),
        (desk.pane().model, desk.keys().as_str())
    );
    remote.switch_model(&agent(), "opus").unwrap();
    assert_eq!(
        (0, "/model down s"),
        (desk.pane().model, desk.keys().as_str())
    );
    let missing = code(remote.switch_model(&agent(), "fable"));
    assert_eq!(ClaudeLiveSwitch::CHOICE_MISSING, missing);
    assert_eq!("/model down down down esc", desk.keys());
    assert_eq!((0, None), (desk.pane().model, desk.pane().up));
}

/// One of nine lines has no room for the answers to "Switch model?", nor for
/// the footer that names the mode.
#[test]
fn nothing_is_switched_blindly() {
    let menu_missing = ClaudeLiveSwitch::MENU_MISSING;
    let (desk, remote) = Desk::new(Pane {
        low: 6,
        cached: true,
        ..Pane::default()
    });
    assert_eq!(menu_missing, code(remote.switch_model(&agent(), "sonnet")));
    assert_eq!("/model down s esc esc", desk.keys());
    assert_eq!((0, None), (desk.pane().model, desk.pane().up));

    assert_eq!(None, remote.permission_mode(&agent()).unwrap());
    let plan = remote.switch_permission_mode(&agent(), "plan");
    assert_eq!(menu_missing, code(plan));
    assert_eq!("", desk.keys());
}

/// `/exit` would end what runs in the background, or ask about it.
#[test]
fn a_restart_leaves_the_background_work_alone() {
    let options = AgentStartOptions::default();
    let restart = |pane: Pane| {
        let (desk, remote) = Desk::new(pane);
        let refused = code(remote.restart(&agent(), "0b8f7f1e", &options, "garden"));
        (refused, desk.keys(), desk.pane().up)
    };
    let shell = Pane {
        shells: 1,
        ..Pane::default()
    };
    let busy = || ClaudeLiveSwitch::AGENT_BUSY.to_string();
    assert_eq!((busy(), String::new(), None), restart(shell));
    // Nothing on the screen tells of a job that is to run later.
    let job = Pane {
        jobs: 1,
        ..Pane::default()
    };
    assert_eq!((busy(), "/exit esc".to_string(), None), restart(job));
    // One that runs on without its terminal goes only to the list of sessions.
    let apart = Pane {
        apart: true,
        ..Pane::default()
    };
    let failed = ClaudeLiveSwitch::RESTART_FAILED.to_string();
    assert_eq!((failed, "/exit esc".to_string(), None), restart(apart));
}
