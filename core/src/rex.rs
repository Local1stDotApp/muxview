use crate::prelude::*;

/// Rex, Superlogical's terminal and its server (`rex`, 1.0.1): the terminals
/// of Rex for Mac and of `rex` on any machine.
///
/// Rex knows the program in each terminal by its process (`process`) and by
/// what the program reports itself (OSC 7501, `program_status`): Claude Code,
/// Codex, Grok Build and the Antigravity CLI all report, once the terminal
/// answers their check. It has no hooks: the session a terminal runs is read
/// off its process (`AgentProcessSession`), as for herdr-core.
///
/// Its agents are `HerdrAgent`s of the session `SESSION`, a name no Herdr
/// session can have, with the terminal block's ID as their pane. Rex has no
/// command that shows a block in a terminal from outside, so a Rex agent has
/// no terminal to open.
pub struct Rex;

/// `BLOCK_FUNCTION`, the Lua function the block scripts start with:
/// one terminal block as the clients read it, the process in front, the
/// status its programs reported, its title. Lua, for `rex do`, which runs on
/// the server's machine and returns its result as one line of JSON. A macro,
/// so that the scripts built on it stay constants (`concat!` takes only
/// literals).
macro_rules! rex_block_function {
    () => {
        r#"local function xf_block(sid, b) local function m(name) return (rex.call("block.method", { session_id = sid, block_id = b.block_id, method = name })) end local p = m("process") or {} local t = m("title") or {} return { session = sid, block = b.block_id, label = b.label, window = b.window_id, foreground = p.foreground, status = m("program_status"), title = t.title } end"#
    };
}

impl Rex {
    /// The session Rex agents carry.
    pub const SESSION: &str = "@rex";

    pub const MISSING: &str = "xf-no-rex";
    pub const STOPPED: &str = "xf-rex-stopped";
    pub const LIST_MARKER: &str = "xf-rex";
    pub const FAILED: &str = "xf-rex-error";

    /// `$rx`: Superlogical's `rex`, on the login PATH, where its installs put
    /// it (`~/.local/bin` for one without root, which Rex itself looks in over
    /// SSH; `/usr/local/bin`; its packages' `/usr/bin`), or inside Rex for
    /// Mac. Debian and Fedora ship another program named `rex`, a Perl script
    /// that runs tasks, which may come first on the PATH: a candidate counts
    /// only when it is no script and its `version` names Rex's API revision.
    /// No single quote in it, so a script that is itself one single-quoted
    /// argument (XFiles' terminal check) takes it as it is.
    pub const RESOLVE: &str = r##"rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"##;

    /// `xf_rex <words>`: runs `rex` without starting a server (a look at a
    /// server that is not running must not start an empty one), and prints
    /// what it printed, or `xf-rex-error <exit status> <message>` where it
    /// failed: 3 for a terminal that is gone, 4 for no server running.
    pub const CALL: &str = r#"xf_rex() { xo=$(REX_AUTOSTART=0 "$rx" "$@" </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then [ -z "$xo" ] || printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi; return $xs; }"#;

    /// Every terminal of every session, on this machine: Rex reaches terminals
    /// on other hosts too, whose processes and files are not here. A session's
    /// blocks are listed only to a connection attached to it.
    pub const LIST_SCRIPT: &str = concat!(
        rex_block_function!(),
        " ",
        r#"local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local out = {} for _, s in ipairs(list.sessions or {}) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.creator_name == "com.superlogical.terminal" and b.block_id ~= nil and (host == nil or b.host_id == nil or b.host_id == host) then out[#out + 1] = xf_block(sid, b) end end rex.call("session.detach", { session_id = sid }) end end return { rex = 1, blocks = out }"#
    );

    /// The block `rex do -s <block> -b <block>` names.
    pub const GET_SCRIPT: &str = concat!(
        rex_block_function!(),
        " ",
        r#"local sid, bid = rex.session_id, rex.block_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local got = rex.call("session.list_blocks", { session_id = sid }) local found for _, b in ipairs((got and got.blocks) or {}) do if b.block_id == bid then found = b end end if found == nil then return { error = { kind = "not_found", message = "The terminal is gone" } } end local r = xf_block(sid, found) rex.call("session.detach", { session_id = sid }) return { rex = 1, block = r }"#
    );

    /// Pastes `rex.args.text` into the block, as a paste: bracketed where the
    /// program asked for it, so a message's lines stay one message. Refused
    /// while the program in front waits at a dialog.
    pub const PASTE_SCRIPT: &str = r#"local sid, bid = rex.session_id, rex.block_id local st = rex.call("block.method", { session_id = sid, block_id = bid, method = "program_status" }) for _, r in ipairs((st and st.records) or {}) do if r.id == nil and r.state == "blocked" then return { error = { kind = "blocked", message = "The agent is waiting at a dialog" } } end end local _, err = rex.call("block.event", { session_id = sid, block_id = bid, event = { type = "paste", payload = { text = rex.args.text } } }) if err ~= nil then error(err, 0) end return { rex = 1, ok = true }"#;

    /// A window with a new terminal in the server's first session, as a new
    /// tab of Herdr's goes in its first workspace, or in a new session, which
    /// Rex names, where there is none; a terminal already labelled
    /// `rex.args.name`, in any session, is returned instead (`existing`). The
    /// window does not take the session's focus.
    pub const OPEN_SCRIPT: &str = r#"local a = rex.args local layout = { block = { flavor = "com.superlogical.terminal.shell", label = a.name, options = { cwd = a.cwd, initial_input = a.input } } } local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local sessions = list.sessions or {} for _, s in ipairs(sessions) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.label == a.name and b.creator_name == "com.superlogical.terminal" and (host == nil or b.host_id == nil or b.host_id == host) then return { rex = 1, session = sid, block = b.block_id, window = b.window_id, existing = true } end end rex.call("session.detach", { session_id = sid }) end end local first = sessions[1] if first == nil then local made, cerr = rex.call("session.create", { initial_windows = { { layout = layout, window_label = a.label } } }) if cerr ~= nil then error(cerr, 0) end local w = made.initial_windows[1] return { rex = 1, session = made.session_id, block = w.block_ids[1], window = w.window_id } end local sid = first.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local made, werr = rex.call("session.new_window", { session_id = sid, layout = layout, window_label = a.label, focus = false }) if werr ~= nil then error(werr, 0) end return { rex = 1, session = sid, block = made.block_ids[1], window = made.window_id }"#;

    /// Program names that are shells, for `is_shell`.
    const SHELLS: &[&str] = &[
        "sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu",
    ];

    /// After an `xf-rex` line, the terminals as `LIST_SCRIPT` returns them;
    /// `xf-no-rex` where Rex is not installed, `xf-rex-stopped` where no
    /// server runs. Part of `HerdrCLI::live_across_sessions`. (A function,
    /// because it quotes a script.)
    pub fn list_lines() -> Vec<String> {
        vec![
            Self::RESOLVE.to_string(),
            Self::CALL.to_string(),
            [
                r#"if [ -z "$rx" ]; then echo "#,
                Self::MISSING,
                r"; else xl=$(xf_rex do -e ",
                AgentShell::quote(Self::LIST_SCRIPT).as_str(),
                r"); if [ $? -eq 4 ]; then echo ",
                Self::STOPPED,
                r"; else echo ",
                Self::LIST_MARKER,
                r#"; printf '%s\n' "$xl"; fi; fi"#,
            ]
            .concat(),
        ]
    }

    fn run(lines: &[String]) -> String {
        let mut script = vec![
            Self::RESOLVE.to_string(),
            format!(r#"[ -n "$rx" ] || {{ echo {}; exit 0; }}"#, Self::MISSING),
            Self::CALL.to_string(),
        ];
        script.extend_from_slice(lines);
        AgentShell::login(&script)
    }

    /// `--args`: one JSON object, its keys sorted, so the same fields give
    /// the same command byte for byte.
    pub fn args(fields: &IndexMap<String, String>) -> String {
        let mut sorted: Vec<(&String, &String)> = fields.iter().collect();
        sorted.sort();
        let object: JsonObject = sorted
            .into_iter()
            .map(|(key, value)| (key.clone(), value.into()))
            .collect();
        AgentShell::quote(&Json::Object(object).to_string())
    }

    pub fn get(block: &str) -> String {
        let target = AgentShell::quote(block);
        Self::run(&[format!(
            "xf_rex do -s {target} -b {target} -e {}",
            AgentShell::quote(Self::GET_SCRIPT)
        )])
    }

    /// The bottom of the block's capture, as many lines as the terminal has
    /// rows, with its colours and styles as escape sequences: Rex keeps them
    /// for a reader, as Herdr's TUI does. With `lines`, that many lines of
    /// history above it too, as plain text with the lines the terminal
    /// wrapped joined. A capture holds all of the scrollback; it is cut on
    /// the server.
    pub fn read(block: &str, lines: Option<i32>) -> String {
        let target = AgentShell::quote(block);
        let capture = match lines {
            Some(lines) => format!(
                r#"REX_AUTOSTART=0 "$rx" capture -b {target} --unwrap </dev/null 2>/dev/null | tail -n "$(( ${{n:-40}} + {lines} ))""#
            ),
            None => format!(
                r#"REX_AUTOSTART=0 "$rx" capture -b {target} --format vt </dev/null 2>/dev/null | tail -n "${{n:-40}}""#
            ),
        };
        Self::run(&[format!(
            r#"xz=$(xf_rex block call -b {target} size) && {{ n=$(printf '%s' "$xz" | tr ',{{' '\n\n' | sed -n 's/^ *"rows": *\([0-9]*\).*/\1/p' | head -n 1); {capture}; }} || printf '%s\n' "$xz""#
        )])
    }

    /// Pastes `text` and presses Enter. Refused while the agent waits at a
    /// dialog (`blocked`). Rex types the words as they are.
    pub fn send(block: &str, text: &str) -> String {
        let target = AgentShell::quote(block);
        let arguments = Self::args(&IndexMap::from([("text".to_string(), text.to_string())]));
        Self::run(&[
            format!(
                r#"xp=$(xf_rex do -s {target} -b {target} -e {} --args {arguments}); xq=$?; printf '%s\n' "$xp""#,
                AgentShell::quote(Self::PASTE_SCRIPT)
            ),
            // The program takes in the paste before the Enter that sends it.
            format!(
                r#"if [ $xq -eq 0 ]; then case $xp in *'"error"'*) ;; *) sleep 0.3; xf_rex send-key -b {target} enter ;; esac; fi"#
            ),
        ])
    }

    /// Presses `keys`, named as Herdr names them (`esc`, `shift+tab`,
    /// `ctrl+u`): Rex's key names are the same.
    pub fn keys(block: &str, keys: &[String]) -> String {
        let target = AgentShell::quote(block);
        let keys = keys
            .iter()
            .map(|key| AgentShell::quote(key))
            .collect::<Vec<_>>()
            .join(" ");
        Self::run(&[format!(
            r#"xf_rex send-key -b {target} {keys} >/dev/null && echo '{{"rex":1,"ok":true}}'"#
        )])
    }

    /// Closes the block and ends its program, for one a client opened; its
    /// window goes with it when it was the window's only block.
    pub fn close_line(block: &str) -> String {
        format!("xf_rex block close {} >/dev/null", AgentShell::quote(block))
    }

    pub fn close(block: &str) -> String {
        Self::run(&[Self::close_line(block) + " && echo xf-closed"])
    }

    /// A new terminal for an agent, `name`d, in its own window labelled
    /// `label` in the first Rex session (`session.list`'s order, which the
    /// person can change), running the login shell in `cwd`, as one opened
    /// in Rex; `input` is typed into it once it starts, as Herdr types the
    /// agent's command into a pane. So the agent runs with what the person's
    /// shell sets up, and the shell stays when the agent quits. A server that
    /// is not running is started where `rex` starts one.
    pub fn open(name: &str, label: &str, cwd: &str, input: &str) -> String {
        let arguments = Self::args(&IndexMap::from([
            ("name".to_string(), name.to_string()),
            ("label".to_string(), label.to_string()),
            ("cwd".to_string(), cwd.to_string()),
            ("input".to_string(), input.to_string()),
        ]));
        Self::run(&[format!(
            r#"xo=$("$rx" do -e {} --args {arguments} </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi"#,
            AgentShell::quote(Self::OPEN_SCRIPT)
        )])
    }

    // Replies

    /// The JSON object `rex` printed. A
    /// failed `rex` prints `xf-rex-error <exit status> <message>`; a script's
    /// own errors come as `{"error":{"kind":…,"message":…}}`.
    pub fn json_object(output: &str) -> Result<JsonObject> {
        let mut saw_missing = false;
        let mut found: Option<JsonObject> = None;
        let failed = format!("{} ", Self::FAILED);
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if line == Self::MISSING {
                saw_missing = true;
                continue;
            }
            if line.starts_with(&failed) {
                return Err(Self::failure(line).into());
            }
            if found.is_some() || !line.starts_with('{') {
                continue;
            }
            let Some(reply) = parse_object(line) else {
                continue;
            };
            if let Some(error) = object_of(reply.get("error")) {
                return Err(AgentError::herdr(
                    Self::code(string(error.get("kind"))),
                    string(error.get("message")).unwrap_or(""),
                ));
            }
            found = Some(reply);
        }
        found.ok_or_else(|| {
            AgentError::herdr(
                HerdrError::NO_REPLY,
                if saw_missing {
                    "Rex is not installed"
                } else {
                    "no reply from Rex"
                },
            )
        })
    }

    pub fn check(output: &str) -> Result<()> {
        Self::json_object(output).map(|_| ())
    }

    /// What a failed `rex` said, by its exit status.
    pub fn failure(line: &str) -> HerdrError {
        let words = line.get(Self::FAILED.len() + 1..).unwrap_or("");
        let status = words.split_once(' ').map_or(words, |(before, _)| before);
        let mut message = if words.contains(' ') {
            AgentText::trim_spaces(words.split_once(' ').map_or(words, |(_, after)| after))
        } else {
            ""
        };
        message = message.strip_prefix("Error: ").unwrap_or(message);
        match status.parse::<i32>() {
            Ok(3) => HerdrError::new(HerdrError::AGENT_GONE, message),
            Ok(4) => HerdrError::new(HerdrError::SERVER_NOT_RUNNING, message),
            _ => HerdrError::new(
                "error",
                if message.is_empty() {
                    "Rex failed"
                } else {
                    message
                },
            ),
        }
    }

    pub fn code(kind: Option<&str>) -> String {
        match kind {
            Some("blocked") => HerdrError::AGENT_BLOCKED.to_string(),
            Some("not_found") => HerdrError::AGENT_GONE.to_string(),
            None => "error".to_string(),
            Some(kind) => kind.to_string(),
        }
    }

    /// A `read`'s screen: with its escape sequences, or else as plain text.
    /// Rex ends its lines with CR LF; only the LF is kept. Where a program
    /// left cells as they were, Rex moves the cursor over them (`ESC[2C`),
    /// and Claude Code skips the spaces between words so: they are put back.
    pub fn screen(output: &str, ansi: bool) -> Result<String> {
        let trimmed = output.trim();
        if trimmed == Self::MISSING {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "Rex is not installed",
            ));
        }
        if trimmed.starts_with(&format!("{} ", Self::FAILED)) && !trimmed.contains('\n') {
            return Err(Self::failure(trimmed).into());
        }
        let text = output.replace("\r\n", "\n").replace('\r', "");
        let text = SKIPPED_CELLS.replace_all(&text, |moved: &Captures| {
            // Never further than a screen is wide.
            " ".repeat(moved[1].parse().unwrap_or(1).min(1000))
        });
        Ok(if ansi {
            text.into_owned()
        } else {
            ClaudeInputBox::plain_text(&text)
        })
    }

    /// The agents among Rex's terminals, from what `LIST_SCRIPT` returned:
    /// those running one of the agents the clients know. Fails unless Rex
    /// answered.
    pub fn agents(output: &str) -> Result<Vec<HerdrAgent>> {
        let reply = Self::json_object(output)?;
        if reply.get("rex").is_none() {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "no terminals in reply",
            ));
        }
        Ok(Self::list(reply.get("blocks"))
            .into_iter()
            .filter_map(Self::agent_from)
            .collect())
    }

    /// The agent in a `get` reply; `None` when the terminal runs no agent (a
    /// shell the agent quit to).
    pub fn agent(output: &str) -> Result<Option<HerdrAgent>> {
        let reply = Self::json_object(output)?;
        let block = object_of(reply.get("block"))
            .ok_or_else(|| AgentError::herdr(HerdrError::NO_REPLY, "no terminal in reply"))?;
        Ok(Self::agent_from(block))
    }

    /// See `TerminalRuntime::names_question`.
    pub fn names_question(output: &str) -> bool {
        Self::json_object(output).is_ok_and(|reply| {
            let status = object_of(reply.get("block")).and_then(|block| block.get("status"));
            Self::root_record(status).is_some_and(HerdrCore::has_question)
        })
    }

    /// What a `get` says of a terminal beside its agent: whether it is gone
    /// (its program ended and took the terminal along), and whether only its
    /// shell runs in it.
    pub fn terminal_state(output: &str) -> Option<HerdrCoreTerminalState> {
        let reply = match Self::json_object(output) {
            Ok(reply) => reply,
            Err(error) => {
                return (error.herdr_code() == Some(HerdrError::AGENT_GONE)).then_some(
                    HerdrCoreTerminalState {
                        finished: true,
                        shell_only: false,
                    },
                );
            }
        };
        let block = object_of(reply.get("block"))?;
        let foreground = object_of(block.get("foreground"));
        Some(HerdrCoreTerminalState {
            finished: false,
            shell_only: Self::agent_from(block).is_none() && foreground.is_some_and(Self::is_shell),
        })
    }

    /// A JSON list as Lua returns it: an empty one comes as `{}`. (Borrows
    /// the objects rather than copying them.)
    pub fn list(value: Option<&Json>) -> Vec<&JsonObject> {
        let Some(items) = value.and_then(Json::as_array) else {
            return Vec::new();
        };
        items
            .iter()
            .map(Json::as_object)
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
    }

    pub fn agent_from(block: &JsonObject) -> Option<HerdrAgent> {
        let id = string(block.get("block")).filter(|id| !id.is_empty())?;
        let foreground = object_of(block.get("foreground"));
        let record = Self::root_record(block.get("status"));
        let kind = Self::kind(record, foreground)?;
        let said = record
            .and_then(|r| string(r.get("title")))
            .filter(|title| !title.is_empty());
        let title = string(block.get("title")).filter(|title| !title.is_empty());
        Some(HerdrAgent {
            name: string(block.get("label"))
                .filter(|label| !label.is_empty())
                .map(str::to_string),
            agent: Some(kind.raw_value().to_string()),
            status: Self::status(record, kind),
            cwd: foreground
                .and_then(|f| string(f.get("cwd")))
                .map(str::to_string),
            title: said.or(title).map(str::to_string),
            session: Some(Self::SESSION.to_string()),
            tab_id: string(block.get("window"))
                .filter(|window| !window.is_empty())
                .map(str::to_string),
            process_id: foreground
                .and_then(|f| f.get("pid"))
                .and_then(Json::as_f64)
                .map(|pid| pid as i32),
            ..HerdrAgent::new(id)
        })
    }

    /// The record a program reports without an id, its own state; others are
    /// its workers'.
    pub fn root_record(status: Option<&Json>) -> Option<&JsonObject> {
        let map = object_of(status)?;
        Self::list(map.get("records"))
            .into_iter()
            .find(|record| record.get("id").is_none())
    }

    /// Which agent a terminal runs: by the program in front, or else by the
    /// name the program in front reports itself under (`claude-code`): a
    /// script's interpreter is all Rex names for a program run by `bash`.
    /// Only a record of the program in front itself counts: Rex keeps a
    /// `done` or `error` record after its program exits, and a shell at its
    /// prompt runs no agent.
    pub fn kind(record: Option<&JsonObject>, foreground: Option<&JsonObject>) -> Option<AgentKind> {
        let foreground = foreground?;
        if let Some(kind) = Self::program_kind(foreground) {
            return Some(kind);
        }
        let record = record?;
        let app = string(record.get("effective_app").or_else(|| record.get("app")))?;
        let owner = object_of(record.get("owner"))
            .and_then(|owner| owner.get("pid"))
            .and_then(Json::as_f64)?;
        let pid = foreground.get("pid").and_then(Json::as_f64)?;
        if owner as i32 != pid as i32 {
            return None;
        }
        HerdrCore::kind(Some(app), None)
    }

    /// The agent the program in front is, by its file names: the script an
    /// interpreter runs (`node …/bin/claude`), the name it was started under
    /// (a Claude Code is a file named for its version), its executable.
    pub fn program_kind(foreground: &JsonObject) -> Option<AgentKind> {
        for key in ["script", "argv0", "name", "invoked_path", "path"] {
            let Some(value) = string(foreground.get(key)).filter(|value| !value.is_empty()) else {
                continue;
            };
            let file = AgentPath::name(value);
            for name in [file, without_extension(file)] {
                if let Some(kind) = AgentKind::ALL
                    .into_iter()
                    .find(|kind| kind.binary_name() == name)
                {
                    return Some(kind);
                }
            }
        }
        None
    }

    /// A shell, as far as Rex tells: it names the script an interpreter such
    /// as `node` runs, but not one `bash` runs, which reads as a shell too.
    /// For a terminal whose agent is not found.
    pub fn is_shell(foreground: &JsonObject) -> bool {
        if foreground.get("script").is_some() {
            return false;
        }
        [foreground.get("name"), foreground.get("argv0")]
            .into_iter()
            .any(|value| {
                string(value).is_some_and(|value| {
                    let file = AgentPath::name(value);
                    Self::SHELLS.contains(&file.strip_prefix('-').unwrap_or(file))
                })
            })
    }

    /// What the agent's own record says it does; a record of another
    /// program's says nothing of it.
    pub fn status(record: Option<&JsonObject>, kind: AgentKind) -> HerdrAgentStatus {
        let Some(record) = record else {
            return HerdrAgentStatus::Unknown;
        };
        let app = string(record.get("effective_app").or_else(|| record.get("app")));
        if let Some(app) = app
            && HerdrCore::kind(Some(app), None) != Some(kind)
        {
            return HerdrAgentStatus::Unknown;
        }
        HerdrCore::status(string(record.get("state")))
    }
}

/// The cursor moved to the right, over cells the program left as they were.
static SKIPPED_CELLS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("\u{1B}\\[([0-9]*)C").expect("SKIPPED_CELLS is a valid pattern"));

/// Foundation's `deletingPathExtension`: a leading dot names no extension.
fn without_extension(file: &str) -> &str {
    match file.rfind('.') {
        Some(dot) if dot > 0 => &file[..dot],
        _ => file,
    }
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
