import Foundation

/// Rex, Superlogical's terminal and its server (`rex`, 1.0.1): the
/// terminals of Rex for Mac and of `rex` on any machine.
///
/// Rex knows the program in each terminal by its process (`process`) and by
/// what the program reports itself (OSC 7501, `program_status`): Claude
/// Code, Codex, Grok Build and the Antigravity CLI all report, once the
/// terminal answers their check. It has no hooks: the session a terminal
/// runs is read off its process (`AgentProcessSession`), as for herdr-core.
///
/// Its agents are `HerdrAgent`s of the session `Rex.session`, a name no
/// Herdr session can have, with the terminal block's ID as their pane. Rex
/// has no command that shows a block in a terminal from outside, so a Rex
/// agent has no terminal to open (`HerdrAgent.canOpenTerminal`).
public enum Rex {
    /// The session Rex agents carry.
    public static let session = "@rex"

    static let missing = "xf-no-rex"
    static let stopped = "xf-rex-stopped"
    static let listMarker = "xf-rex"
    static let failed = "xf-rex-error"

    /// `$rx`: Superlogical's `rex`, on the login PATH, where its installs put
    /// it (`~/.local/bin` for one without root, which Rex itself looks in
    /// over SSH; `/usr/local/bin`; its packages' `/usr/bin`), or inside Rex
    /// for Mac. Debian and Fedora ship another program named `rex`, a Perl
    /// script that runs tasks, which may come first on the PATH: a candidate
    /// counts only when it is no script and its `version` names Rex's API
    /// revision. No single quote in it, so a script that is itself one
    /// single-quoted argument (XFiles' terminal check) takes it as it is.
    public static let resolve = ##"rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"##

    /// `xf_rex <words>`: runs `rex` without starting a server (a look at a
    /// server that is not running must not start an empty one), and prints
    /// what it printed, or `xf-rex-error <exit status> <message>` where it
    /// failed: 3 for a terminal that is gone, 4 for no server running.
    static let call = #"xf_rex() { xo=$(REX_AUTOSTART=0 "$rx" "$@" </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then [ -z "$xo" ] || printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi; return $xs; }"#

    /// One terminal block as the clients read it: the process in front, the
    /// status its programs reported, its title. Lua, for `rex do`, which runs
    /// on the server's machine and returns its result as one line of JSON.
    static let blockFunction = #"local function xf_block(sid, b) local function m(name) return (rex.call("block.method", { session_id = sid, block_id = b.block_id, method = name })) end local p = m("process") or {} local t = m("title") or {} return { session = sid, block = b.block_id, label = b.label, window = b.window_id, foreground = p.foreground, status = m("program_status"), title = t.title } end"#

    /// Every terminal of every session, on this machine: Rex reaches
    /// terminals on other hosts too, whose processes and files are not here.
    /// A session's blocks are listed only to a connection attached to it.
    static let listScript = blockFunction + " " + #"local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local out = {} for _, s in ipairs(list.sessions or {}) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.creator_name == "com.superlogical.terminal" and b.block_id ~= nil and (host == nil or b.host_id == nil or b.host_id == host) then out[#out + 1] = xf_block(sid, b) end end rex.call("session.detach", { session_id = sid }) end end return { rex = 1, blocks = out }"#

    /// The block `rex do -s <block> -b <block>` names.
    static let getScript = blockFunction + " " + #"local sid, bid = rex.session_id, rex.block_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local got = rex.call("session.list_blocks", { session_id = sid }) local found for _, b in ipairs((got and got.blocks) or {}) do if b.block_id == bid then found = b end end if found == nil then return { error = { kind = "not_found", message = "The terminal is gone" } } end local r = xf_block(sid, found) rex.call("session.detach", { session_id = sid }) return { rex = 1, block = r }"#

    /// Pastes `rex.args.text` into the block, as a paste: bracketed where
    /// the program asked for it, so a message's lines stay one message.
    /// Refused while the program in front waits at a dialog.
    static let pasteScript = #"local sid, bid = rex.session_id, rex.block_id local st = rex.call("block.method", { session_id = sid, block_id = bid, method = "program_status" }) for _, r in ipairs((st and st.records) or {}) do if r.id == nil and r.state == "blocked" then return { error = { kind = "blocked", message = "The agent is waiting at a dialog" } } end end local _, err = rex.call("block.event", { session_id = sid, block_id = bid, event = { type = "paste", payload = { text = rex.args.text } } }) if err ~= nil then error(err, 0) end return { rex = 1, ok = true }"#

    /// A window with a new terminal in the server's first session, as a new
    /// tab of Herdr's goes in its first workspace, or in a new session, which
    /// Rex names, where there is none; a terminal already labelled
    /// `rex.args.name`, in any session, is returned instead (`existing`).
    /// The window does not take the session's focus.
    static let openScript = #"local a = rex.args local layout = { block = { flavor = "com.superlogical.terminal.shell", label = a.name, options = { cwd = a.cwd, initial_input = a.input } } } local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local sessions = list.sessions or {} for _, s in ipairs(sessions) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.label == a.name and b.creator_name == "com.superlogical.terminal" and (host == nil or b.host_id == nil or b.host_id == host) then return { rex = 1, session = sid, block = b.block_id, window = b.window_id, existing = true } end end rex.call("session.detach", { session_id = sid }) end end local first = sessions[1] if first == nil then local made, cerr = rex.call("session.create", { initial_windows = { { layout = layout, window_label = a.label } } }) if cerr ~= nil then error(cerr, 0) end local w = made.initial_windows[1] return { rex = 1, session = made.session_id, block = w.block_ids[1], window = w.window_id } end local sid = first.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local made, werr = rex.call("session.new_window", { session_id = sid, layout = layout, window_label = a.label, focus = false }) if werr ~= nil then error(werr, 0) end return { rex = 1, session = sid, block = made.block_ids[1], window = made.window_id }"#

    /// After an `xf-rex` line, the terminals as `listScript` returns them;
    /// `xf-no-rex` where Rex is not installed, `xf-rex-stopped` where no
    /// server runs. Part of `HerdrCLI.liveAcrossSessions`.
    static let listLines = [
        resolve,
        call,
        #"if [ -z "$rx" ]; then echo \#(missing); else xl=$(xf_rex do -e \#(AgentShell.quote(listScript))); if [ $? -eq 4 ]; then echo \#(stopped); else echo \#(listMarker); printf '%s\n' "$xl"; fi; fi"#,
    ]

    private static func run(_ lines: [String]) -> String {
        AgentShell.login([resolve, #"[ -n "$rx" ] || { echo \#(missing); exit 0; }"#, call] + lines)
    }

    /// `--args`: one JSON object, its keys sorted, written as the Kotlin
    /// client's `Json.stringify` writes it, so the commands are byte for
    /// byte alike.
    static func args(_ object: [String: String]) -> String {
        let fields = object.keys.sorted().map { jsonString($0) + ":" + jsonString(object[$0] ?? "") }
        return AgentShell.quote("{" + fields.joined(separator: ",") + "}")
    }

    static func jsonString(_ text: String) -> String {
        var out = "\""
        for scalar in text.unicodeScalars {
            switch scalar {
            case "\\": out += "\\\\"
            case "\"": out += "\\\""
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case _ where scalar.value < 0x20: out += String(format: "\\u%04x", scalar.value)
            default: out.unicodeScalars.append(scalar)
            }
        }
        return out + "\""
    }

    public static func get(_ block: String) -> String {
        let target = AgentShell.quote(block)
        return run(["xf_rex do -s \(target) -b \(target) -e \(AgentShell.quote(getScript))"])
    }

    /// The bottom of the block's capture, as many lines as the terminal has
    /// rows, with its colours and styles as escape sequences: Rex keeps them
    /// for a reader, as Herdr's TUI does. With `lines`, that many lines of
    /// history above it too, as plain text with the lines the terminal
    /// wrapped joined. A capture holds all of the scrollback; it is cut on
    /// the server.
    public static func read(_ block: String, lines: Int? = nil) -> String {
        let target = AgentShell.quote(block)
        let capture = lines.map {
            #"REX_AUTOSTART=0 "$rx" capture -b \#(target) --unwrap </dev/null 2>/dev/null | tail -n "$(( ${n:-40} + \#($0) ))""#
        } ?? #"REX_AUTOSTART=0 "$rx" capture -b \#(target) --format vt </dev/null 2>/dev/null | tail -n "${n:-40}""#
        return run([
            #"xz=$(xf_rex block call -b \#(target) size) && { n=$(printf '%s' "$xz" | tr ',{' '\n\n' | sed -n 's/^ *"rows": *\([0-9]*\).*/\1/p' | head -n 1); \#(capture); } || printf '%s\n' "$xz""#,
        ])
    }

    /// Pastes `text` and presses Enter. Refused while the agent waits at a
    /// dialog (`blocked`). Rex types the words as they are.
    public static func send(_ block: String, text: String) -> String {
        let target = AgentShell.quote(block)
        return run([
            #"xp=$(xf_rex do -s \#(target) -b \#(target) -e \#(AgentShell.quote(pasteScript)) --args \#(args(["text": text]))); xq=$?; printf '%s\n' "$xp""#,
            // The program takes in the paste before the Enter that sends it.
            #"if [ $xq -eq 0 ]; then case $xp in *'"error"'*) ;; *) sleep 0.3; xf_rex send-key -b \#(target) enter ;; esac; fi"#,
        ])
    }

    /// Presses `keys`, named as Herdr names them (`esc`, `shift+tab`,
    /// `ctrl+u`): Rex's key names are the same.
    public static func keys(_ block: String, keys: [String]) -> String {
        let target = AgentShell.quote(block)
        return run([
            "xf_rex send-key -b \(target) " + keys.map(AgentShell.quote).joined(separator: " ")
                + #" >/dev/null && echo '{"rex":1,"ok":true}'"#,
        ])
    }

    /// Closes the block and ends its program, for one a client opened; its
    /// window goes with it when it was the window's only block.
    static func closeLine(_ block: String) -> String {
        "xf_rex block close \(AgentShell.quote(block)) >/dev/null"
    }

    public static func close(_ block: String) -> String {
        run([closeLine(block) + " && echo xf-closed"])
    }

    /// A new terminal for an agent, `name`d, in its own window labelled
    /// `label` in the first Rex session (`session.list`'s order, which the
    /// person can change), running the login shell in `cwd`, as
    /// one opened in Rex; `input` is typed into it once it starts, as Herdr
    /// types the agent's command into a pane. So the agent runs with what
    /// the person's shell sets up, and the shell stays when the agent quits.
    /// A server that is not running is started where `rex` starts one.
    public static func open(name: String, label: String, cwd: String, input: String) -> String {
        let arguments = args(["name": name, "label": label, "cwd": cwd, "input": input])
        return run([
            #"xo=$("$rx" do -e \#(AgentShell.quote(openScript)) --args \#(arguments) </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi"#,
        ])
    }

    // MARK: - Replies

    /// The JSON object `rex` printed. A failed `rex` prints
    /// `xf-rex-error <exit status> <message>`; a script's own errors come as
    /// `{"error":{"kind":…,"message":…}}`.
    public static func object(_ output: String) throws -> [String: Any] {
        var sawMissing = false
        var found: [String: Any]?
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line == missing {
                sawMissing = true
                continue
            }
            if line.hasPrefix(failed + " ") { throw failure(line) }
            guard found == nil, line.hasPrefix("{"),
                  let data = line.data(using: .utf8),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { continue }
            if let error = object["error"] as? [String: Any] {
                throw HerdrError(code: code(error["kind"] as? String), message: error["message"] as? String ?? "")
            }
            found = object
        }
        if let found { return found }
        throw HerdrError(code: HerdrError.noReply, message: sawMissing ? "Rex is not installed" : "no reply from Rex")
    }

    public static func check(_ output: String) throws { _ = try object(output) }

    /// What a failed `rex` said, by its exit status.
    static func failure(_ line: String) -> HerdrError {
        let parts = line.dropFirst(failed.count + 1).split(separator: " ", maxSplits: 1)
        var message = parts.count > 1 ? parts[1].trimmingCharacters(in: .whitespaces) : ""
        if message.hasPrefix("Error: ") { message = String(message.dropFirst("Error: ".count)) }
        switch parts.first.flatMap({ Int($0) }) {
        case 3: return HerdrError(code: HerdrError.agentGone, message: message)
        case 4: return HerdrError(code: HerdrError.serverNotRunning, message: message)
        default: return HerdrError(code: "error", message: message.isEmpty ? "Rex failed" : message)
        }
    }

    static func code(_ kind: String?) -> String {
        switch kind {
        case "blocked": return HerdrError.agentBlocked
        case "not_found": return HerdrError.agentGone
        case nil: return "error"
        case let kind?: return kind
        }
    }

    /// A `read`'s screen: with its escape sequences, or else as plain text.
    /// Rex ends its lines with CR LF; only the LF is kept.
    static func screen(_ output: String, ansi: Bool = true) throws -> String {
        let trimmed = output.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed == missing { throw HerdrError(code: HerdrError.noReply, message: "Rex is not installed") }
        if trimmed.hasPrefix(failed + " "), !trimmed.contains(where: \.isNewline) { throw failure(trimmed) }
        let text = output.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "")
        return ansi ? text : ClaudeInputBox.plainText(screen: text)
    }

    /// The agents among Rex's terminals, from what `listScript` returned:
    /// those running one of the agents the clients know. Throws unless Rex
    /// answered.
    public static func agents(_ output: String) throws -> [HerdrAgent] {
        let reply = try object(output)
        guard reply["rex"] != nil else { throw HerdrError(code: HerdrError.noReply, message: "no terminals in reply") }
        return list(reply["blocks"]).compactMap(agent(from:))
    }

    /// The agent in a `get` reply; nil when the terminal runs no agent (a
    /// shell the agent quit to).
    public static func agent(_ output: String) throws -> HerdrAgent? {
        guard let block = try object(output)["block"] as? [String: Any] else {
            throw HerdrError(code: HerdrError.noReply, message: "no terminal in reply")
        }
        return agent(from: block)
    }

    /// What a `get` says of a terminal beside its agent: whether it is gone
    /// (its program ended and took the terminal along), and whether only its
    /// shell runs in it.
    static func terminalState(_ output: String) -> (finished: Bool, shellOnly: Bool)? {
        let reply: [String: Any]
        do {
            reply = try object(output)
        } catch let error as HerdrError where error.code == HerdrError.agentGone {
            return (true, false)
        } catch {
            return nil
        }
        guard let block = reply["block"] as? [String: Any] else { return nil }
        let foreground = block["foreground"] as? [String: Any]
        return (false, agent(from: block) == nil && foreground.map(isShell) == true)
    }

    /// A JSON list as Lua returns it: an empty one comes as `{}`.
    static func list(_ value: Any?) -> [[String: Any]] {
        value as? [[String: Any]] ?? []
    }

    static func agent(from block: [String: Any]) -> HerdrAgent? {
        guard let id = block["block"] as? String, !id.isEmpty else { return nil }
        let foreground = block["foreground"] as? [String: Any]
        let record = rootRecord(block["status"])
        guard let kind = kind(record: record, foreground: foreground) else { return nil }
        let said = (record?["title"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        let title = (block["title"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        return HerdrAgent(
            paneId: id,
            name: (block["label"] as? String).flatMap { $0.isEmpty ? nil : $0 },
            agent: kind.rawValue,
            status: status(record, kind: kind),
            cwd: foreground?["cwd"] as? String,
            title: said ?? title,
            session: session,
            tabId: (block["window"] as? String).flatMap { $0.isEmpty ? nil : $0 },
            processId: (foreground?["pid"] as? NSNumber)?.intValue
        )
    }

    /// The record a program reports without an id, its own state; others
    /// are its workers'.
    static func rootRecord(_ status: Any?) -> [String: Any]? {
        guard let status = status as? [String: Any] else { return nil }
        return list(status["records"]).first { $0["id"] == nil }
    }

    /// Which agent a terminal runs: by the program in front, or else by the
    /// name the program in front reports itself under (`claude-code`): a
    /// script's interpreter is all Rex names for a program run by `bash`.
    /// Only a record of the program in front itself counts: Rex keeps a
    /// `done` or `error` record after its program exits, and a shell at its
    /// prompt runs no agent.
    static func kind(record: [String: Any]?, foreground: [String: Any]?) -> AgentKind? {
        guard let foreground else { return nil }
        if let named = programKind(foreground) { return named }
        guard let record, let app = (record["effective_app"] ?? record["app"]) as? String,
              let owner = (record["owner"] as? [String: Any])?["pid"] as? NSNumber,
              let pid = foreground["pid"] as? NSNumber, owner.intValue == pid.intValue
        else { return nil }
        return HerdrCore.kind(app: app, foreground: nil)
    }

    /// The agent the program in front is, by its file names: the script an
    /// interpreter runs (`node …/bin/claude`), the name it was started under
    /// (a Claude Code is a file named for its version), its executable.
    static func programKind(_ foreground: [String: Any]) -> AgentKind? {
        for key in ["script", "argv0", "name", "invoked_path", "path"] {
            guard let value = foreground[key] as? String, !value.isEmpty else { continue }
            let file = (value as NSString).lastPathComponent
            for name in [file, (file as NSString).deletingPathExtension] {
                if let kind = AgentKind.allCases.first(where: { $0.binaryName == name }) { return kind }
            }
        }
        return nil
    }

    /// A shell, as far as Rex tells: it names the script an interpreter such
    /// as `node` runs, but not one `bash` runs, which reads as a shell too.
    /// For a terminal whose agent is not found.
    static func isShell(_ foreground: [String: Any]) -> Bool {
        guard foreground["script"] == nil else { return false }
        let shells: Set<String> = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu"]
        return [foreground["name"], foreground["argv0"]].contains { value in
            guard let value = value as? String else { return false }
            let file = (value as NSString).lastPathComponent
            return shells.contains(file.hasPrefix("-") ? String(file.dropFirst()) : file)
        }
    }

    /// What the agent's own record says it does; a record of another
    /// program's says nothing of it.
    static func status(_ record: [String: Any]?, kind: AgentKind) -> HerdrAgentStatus {
        guard let record else { return .unknown }
        if let app = (record["effective_app"] ?? record["app"]) as? String,
           HerdrCore.kind(app: app, foreground: nil) != kind {
            return .unknown
        }
        return HerdrCore.status(record["state"] as? String)
    }
}
