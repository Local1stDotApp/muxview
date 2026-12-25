use crate::prelude::*;

/// herdr-core (`hc`), Herdr's terminal runtime: the terminals of the Herdr
/// desktop app, and of `hc run` at the desk (herdr-core 0.1.23).
///
/// Core knows an agent by what the agent itself reports (OSC 7501: Claude
/// Code, Codex, Grok Build and the Antigravity CLI all do, once the terminal
/// answers their check), not by reading its screen, and it has no hooks: the
/// session a terminal runs is read off its process (`AgentProcessSession`).
///
/// Its agents are `HerdrAgent`s of the session `SESSION`, a name no Herdr
/// session can have, with the terminal's address (`t7`) as their pane.
pub struct HerdrCore;

impl HerdrCore {
    /// The session core agents carry.
    pub const SESSION: &str = "@hc";

    /// Where XFiles' own agents go in the Herdr app: one space, a tab each.
    /// The app places a labelled terminal it does not show yet under the
    /// label's id.
    pub const SPACE: &str = "xfiles";

    /// Finds core on the login PATH as `herdr-core`, the name every install
    /// gives it (in `~/.local/bin`, which `AgentShell::PATH_EXPORT` adds). Its
    /// short name `hc` is added only where no other `hc` is: some window
    /// managers ship one.
    pub const RESOLVE: &str = r"hc=$(command -v herdr-core 2>/dev/null)";

    pub const MISSING: &str = "xf-no-hc";
    pub const STOPPED: &str = "xf-core-stopped";
    pub const LIST_MARKER: &str = "xf-core";

    /// `$hs`: the socket of a running core, where `hc` looks for it
    /// (herdr-core's `paths.rs`): `HC_SOCKET`, else `socket` in its
    /// config.toml, else its runtime folder. Every `hc` command starts a core
    /// that is not running, so a look at the agents asks only a core that runs.
    pub const SOCKET: &str = r#"hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi"#;

    /// Program names that are shells, for `terminal_state`.
    const SHELLS: &[&str] = &[
        "sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "-sh", "-bash", "-zsh",
        "-fish",
    ];

    /// After an `xf-core` line, `hc ls` and then each live terminal's own
    /// record (`hc get`): the list keeps only a summary, without the program
    /// in front, its process or the terminal's labels. `xf-no-hc` where core
    /// is not installed, `xf-core-stopped` where it does not run. Part of
    /// `HerdrCLI::live_across_sessions`.
    pub fn list_lines() -> Vec<String> {
        vec![
            Self::RESOLVE.to_string(),
            Self::SOCKET.to_string(),
            [r#"if [ -z "$hc" ]; then echo "#, Self::MISSING, r#"; elif [ -S "$hs" ]; then echo "#, Self::LIST_MARKER, r#"; l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo "#, Self::STOPPED, r"; fi"].concat(),
        ]
    }

    fn run(words: &[&str]) -> String {
        AgentShell::login(&[
            Self::RESOLVE.to_string(),
            format!(r#"[ -n "$hc" ] || {{ echo {}; exit 0; }}"#, Self::MISSING),
            format!(r#""$hc" {} </dev/null 2>&1"#, quoted(words)),
        ])
    }

    pub fn get(address: &str) -> String {
        Self::run(&["get", "--json", address])
    }

    /// The screen as plain text (core keeps no colours for a reader), with
    /// `lines` of history above it.
    pub fn read(address: &str, lines: Option<i32>) -> String {
        match lines {
            Some(lines) => Self::run(&["read", address, "--lines", &lines.to_string()]),
            None => Self::run(&["read", address]),
        }
    }

    /// Pastes `text` and presses Enter, once the screen settles. Refused while
    /// the agent waits at a dialog (`blocked`); a draft the person is typing
    /// at the desk holds it. Core types the words as they are: it tags only
    /// what one agent sends another. A leading dash would be read as an
    /// option.
    pub fn send(address: &str, text: &str) -> String {
        let safe = if text.starts_with('-') {
            format!(" {text}")
        } else {
            text.to_string()
        };
        Self::run(&["send", "--json", address, &safe])
    }

    pub fn keys(address: &str, keys: &[String]) -> String {
        let mut words = vec!["keys", "--json", address];
        words.extend(keys.iter().map(String::as_str));
        Self::run(&words)
    }

    /// Ends the terminal's program and removes the terminal, for one XFiles
    /// opened; succeeds once it is gone.
    pub fn close_line(address: &str) -> String {
        let quoted = AgentShell::quote(address);
        format!(
            r#"{{ [ -n "$hc" ] && "$hc" kill --json {quoted} </dev/null >/dev/null 2>&1; i=0; while [ $i -lt 20 ]; do "$hc" rm --json {quoted} </dev/null >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done; [ $i -lt 20 ]; }}"#
        )
    }

    pub fn close(address: &str) -> String {
        AgentShell::login(&[
            Self::RESOLVE.to_string(),
            format!(r#"[ -n "$hc" ] || {{ echo {}; exit 0; }}"#, Self::MISSING),
            Self::close_line(address) + " && echo xf-closed",
        ])
    }

    /// A new terminal running the login shell, as one opened in the Herdr
    /// app: the agent is typed into it, as Herdr types it into a pane, so it
    /// runs with what the person's shell sets up, and the shell stays when
    /// the agent quits. Labelled for the Herdr app's space and a tab of its
    /// own; no parent to tell about it; recovered in place if core restarts.
    pub fn open_shell(name: &str, cwd: &str) -> String {
        let space = format!("herdr.space={}", Self::SPACE);
        let tab = format!("herdr.tab={name}");
        Self::run(&[
            "run",
            "--json",
            "--bg",
            "--keep",
            "--no-parent",
            "--no-notify",
            "--name",
            name,
            "--cwd",
            cwd,
            "--label",
            &space,
            "--label",
            &tab,
        ])
    }

    /// What is typed into the shell to start the agent, as Herdr types it
    /// into a pane: the command bare, as a person types it (an alias of the
    /// person's for it applies in both), the arguments quoted.
    pub fn command_line(kind: AgentKind, arguments: &[String]) -> String {
        let mut words = vec![kind.binary_name().to_string()];
        words.extend(arguments.iter().map(|argument| AgentShell::quote(argument)));
        words.join(" ")
    }

    /// `@hc/t7`: the SSH terminal attaches to core terminal `t7`.
    pub fn attach_session(address: &str) -> String {
        format!("{}/{address}", Self::SESSION)
    }

    /// The address in an `attach_session`, or `None` for a Herdr session.
    pub fn attach_address(session: Option<&str>) -> Option<String> {
        let rest = session?
            .strip_prefix(Self::SESSION)
            .and_then(|rest| rest.strip_prefix('/'))?;
        let address: String = rest.chars().filter(char::is_ascii_alphanumeric).collect();
        (!address.is_empty()).then_some(address)
    }

    // Replies

    /// The JSON object core printed.
    /// Its errors come as `{"error":{"kind":…,"message":…}}`.
    pub fn json_object(output: &str) -> Result<JsonObject> {
        let mut saw_missing = false;
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if line == Self::MISSING {
                saw_missing = true;
            }
            if !line.starts_with('{') {
                continue;
            }
            let Some(reply) = parse_object(line) else {
                continue;
            };
            if let Some(error) = object_of(reply.get("error")) {
                return Err(Self::error(error));
            }
            return Ok(reply);
        }
        Err(AgentError::herdr(
            HerdrError::NO_REPLY,
            if saw_missing {
                "herdr-core is not installed"
            } else {
                "no reply from herdr-core"
            },
        ))
    }

    pub fn check(output: &str) -> Result<()> {
        Self::json_object(output).map(|_| ())
    }

    /// Core's error kinds, in Herdr's words where XFiles acts on them.
    pub fn code(kind: Option<&str>) -> String {
        match kind {
            Some("blocked") => HerdrError::AGENT_BLOCKED.to_string(),
            Some("finished") | Some("not_found") => HerdrError::AGENT_GONE.to_string(),
            None => "error".to_string(),
            Some(kind) => kind.to_string(),
        }
    }

    fn error(error: &JsonObject) -> AgentError {
        AgentError::herdr(
            Self::code(string(error.get("kind"))),
            string(error.get("message")).unwrap_or(""),
        )
    }

    /// A `read` prints text; only an error is JSON.
    pub fn screen(output: &str) -> Result<String> {
        if let Some(error) = HerdrReply::failed_read(output) {
            Self::check(error)?;
        }
        if output.trim() == Self::MISSING {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "herdr-core is not installed",
            ));
        }
        Ok(output.to_string())
    }

    /// The agents among core's terminals, from what `list_lines` printed:
    /// live ones running one of the agents XFiles knows, here (not on another
    /// machine core reaches). Fails unless `hc ls` answered as herdr-core
    /// does; a terminal whose `get` failed (it ended meanwhile) is left out.
    pub fn agents(output: &str) -> Result<Vec<HerdrAgent>> {
        let mut listed = false;
        let mut agents = Vec::new();
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if !line.starts_with('{') {
                continue;
            }
            let Some(reply) = parse_object(line) else {
                continue;
            };
            if !listed {
                if let Some(error) = object_of(reply.get("error")) {
                    return Err(Self::error(error));
                }
                if reply.get("terminals").and_then(Json::as_array).is_none() {
                    break;
                }
                listed = true;
                continue;
            }
            if let Some(agent) = Self::agent_from(&reply) {
                agents.push(agent);
            }
        }
        if !listed {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "no terminals in reply",
            ));
        }
        Ok(agents)
    }

    /// The agent in a `get` reply; `None` when the terminal runs no agent (a
    /// shell the agent quit to) or has finished.
    pub fn agent(output: &str) -> Result<Option<HerdrAgent>> {
        Ok(Self::agent_from(&Self::json_object(output)?))
    }

    /// See `TerminalRuntime::names_question`.
    pub fn names_question(output: &str) -> bool {
        Self::json_object(output)
            .is_ok_and(|terminal| object_of(terminal.get("status")).is_some_and(Self::has_question))
    }

    /// Whether an agent's own word on its state names a question.
    pub(crate) fn has_question(status: &JsonObject) -> bool {
        string(status.get("state")) == Some("blocked") && string(status.get("kind")).is_some()
    }

    pub fn terminal_state(output: &str) -> Option<HerdrCoreTerminalState> {
        let terminal = Self::json_object(output).ok()?;
        let finished = string(terminal.get("state")) == Some("finished");
        let name = object_of(terminal.get("foreground"))
            .and_then(|foreground| string(foreground.get("name")))
            .unwrap_or("")
            .to_lowercase();
        Some(HerdrCoreTerminalState {
            finished,
            shell_only: !finished
                && Self::agent_from(&terminal).is_none()
                && Self::SHELLS.contains(&name.as_str()),
        })
    }

    pub fn agent_from(terminal: &JsonObject) -> Option<HerdrAgent> {
        let address = string(terminal.get("address"))?;
        if address.is_empty() || address.contains('/') {
            return None;
        }
        if string(terminal.get("state")).unwrap_or("live") != "live" {
            return None;
        }
        let status = object_of(terminal.get("status"));
        let foreground = object_of(terminal.get("foreground"));
        let kind = Self::kind(status.and_then(|s| string(s.get("app"))), foreground)?;
        let labels = object_of(terminal.get("labels"));
        let said = status
            .and_then(|s| string(s.get("title")))
            .filter(|title| !title.is_empty());
        Some(HerdrAgent {
            name: string(terminal.get("name")).map(str::to_string),
            agent: Some(kind.raw_value().to_string()),
            status: Self::status(status.and_then(|s| string(s.get("state")))),
            cwd: foreground
                .and_then(|f| string(f.get("cwd")))
                .or_else(|| string(terminal.get("cwd")))
                .map(str::to_string),
            title: said
                .or_else(|| string(terminal.get("title")))
                .map(str::to_string),
            session: Some(Self::SESSION.to_string()),
            tab_id: labels
                .and_then(|l| string(l.get("herdr.tab")))
                .filter(|tab| !tab.is_empty())
                .map(str::to_string),
            process_id: foreground
                .and_then(|f| f.get("pid"))
                .and_then(Json::as_f64)
                .map(|pid| pid as i32),
            ..HerdrAgent::new(address)
        })
    }

    /// Which agent a terminal runs: by the name it reports itself under
    /// (`claude-code`, `codex`), or else by the program in front. A terminal
    /// whose agent quit to its shell runs none.
    pub fn kind(app: Option<&str>, foreground: Option<&JsonObject>) -> Option<AgentKind> {
        if let Some(reported) = app.map(str::to_lowercase).filter(|r| !r.is_empty()) {
            if reported.contains("claude") {
                return Some(AgentKind::Claude);
            }
            if reported.contains("codex") {
                return Some(AgentKind::Codex);
            }
            if reported.contains("grok") {
                return Some(AgentKind::Grok);
            }
            if reported == "agy" || reported.contains("antigravity") {
                return Some(AgentKind::Agy);
            }
        }
        let foreground = foreground?;
        let mut names = Vec::new();
        if let Some(name) = string(foreground.get("name")) {
            names.push(name);
        }
        // A Node launcher: `node …/bin/claude`.
        names.extend(strings(foreground.get("argv")).into_iter().take(2));
        names.into_iter().find_map(|name| {
            let program = AgentPath::name(name);
            AgentKind::ALL
                .into_iter()
                .find(|kind| kind.binary_name() == program)
        })
    }

    /// Core's states. An `error` is an agent back at its prompt; its screen
    /// says what went wrong. A terminal that never said is unknown.
    pub fn status(state: Option<&str>) -> HerdrAgentStatus {
        match state {
            Some("idle") | Some("error") => HerdrAgentStatus::Idle,
            Some("working") => HerdrAgentStatus::Working,
            Some("blocked") => HerdrAgentStatus::Blocked,
            Some("done") => HerdrAgentStatus::Done,
            _ => HerdrAgentStatus::Unknown,
        }
    }
}

/// Each word as one quoted `sh` word, joined by spaces.
fn quoted(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| AgentShell::quote(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The line as a JSON object; `None` for a line that is not JSON, which is
/// only a banner.
fn parse_object(line: &str) -> Option<JsonObject> {
    Json::parse(line).ok().and_then(Json::into_object)
}

fn object_of(value: Option<&Json>) -> Option<&JsonObject> {
    value.and_then(Json::as_object)
}

/// A string and nothing coerced into one.
fn string(value: Option<&Json>) -> Option<&str> {
    value.and_then(Json::as_str)
}

/// The strings of an array, or none: one element of another type voids the
/// list.
fn strings(value: Option<&Json>) -> Vec<&str> {
    let Some(items) = value.and_then(Json::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(Json::as_str)
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// What a `get` says of a terminal beside its agent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HerdrCoreTerminalState {
    /// The terminal's program ended.
    pub finished: bool,
    /// Only its shell runs in it: the agent quit, or was not typed yet.
    pub shell_only: bool,
}
