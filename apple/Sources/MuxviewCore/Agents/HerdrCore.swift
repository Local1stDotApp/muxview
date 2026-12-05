import Foundation

/// herdr-core (`hc`), Herdr's terminal runtime: the terminals of the Herdr
/// desktop app, and of `hc run` at the desk (herdr-core 0.1.23).
///
/// Core knows an agent by what the agent itself reports (OSC 7501: Claude
/// Code, Codex, Grok Build and the Antigravity CLI all do, once the terminal
/// answers their check), not by reading its screen, and it has no hooks: the
/// session a terminal runs is read off its process (`AgentProcessSession`).
///
/// Its agents are `HerdrAgent`s of the session `HerdrCore.session`, a name no
/// Herdr session can have, with the terminal's address (`t7`) as their pane.
public enum HerdrCore {
    /// The session core agents carry.
    public static let session = "@hc"

    /// Where XFiles' own agents go in the Herdr app: one space, a tab each.
    /// The app places a labelled terminal it does not show yet under the
    /// label's id.
    public static let space = "xfiles"

    /// Finds core on the login PATH as `herdr-core`, the name every install
    /// gives it (in `~/.local/bin`, which `AgentShell.pathExport` adds). Its
    /// short name `hc` is added only where no other `hc` is: some window
    /// managers ship one.
    static let resolve = #"hc=$(command -v herdr-core 2>/dev/null)"#

    static let missing = "xf-no-hc"
    static let stopped = "xf-core-stopped"
    static let listMarker = "xf-core"

    /// `$hs`: the socket of a running core, where `hc` looks for it
    /// (herdr-core's `paths.rs`): `HC_SOCKET`, else `socket` in its
    /// config.toml, else its runtime folder. Every `hc` command starts a core
    /// that is not running, so a look at the agents asks only a core that runs.
    static let socket = #"hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi"#

    /// After an `xf-core` line, `hc ls` and then each live terminal's own
    /// record (`hc get`): the list keeps only a summary, without the program
    /// in front, its process or the terminal's labels. `xf-no-hc` where core
    /// is not installed, `xf-core-stopped` where it does not run. Part of
    /// `HerdrCLI.liveAcrossSessions`.
    static let listLines = [
        resolve,
        socket,
        #"if [ -z "$hc" ]; then echo \#(missing); elif [ -S "$hs" ]; then echo \#(listMarker); l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo \#(stopped); fi"#,
    ]

    private static func run(_ words: [String]) -> String {
        AgentShell.login([
            resolve,
            #"[ -n "$hc" ] || { echo \#(missing); exit 0; }"#,
            #""$hc" "# + words.map(AgentShell.quote).joined(separator: " ") + " </dev/null 2>&1",
        ])
    }

    public static func get(_ address: String) -> String { run(["get", "--json", address]) }

    /// The screen as plain text (core keeps no colours for a reader), with
    /// `lines` of history above it.
    public static func read(_ address: String, lines: Int? = nil) -> String {
        run(["read", address] + (lines.map { ["--lines", String($0)] } ?? []))
    }

    /// Pastes `text` and presses Enter, once the screen settles. Refused
    /// while the agent waits at a dialog (`blocked`); a draft the person is
    /// typing at the desk holds it. Core types the words as they are: it
    /// tags only what one agent sends another.
    public static func send(_ address: String, text: String) -> String {
        // A leading dash would be read as an option.
        run(["send", "--json", address, text.hasPrefix("-") ? " " + text : text])
    }

    public static func keys(_ address: String, keys: [String]) -> String {
        run(["keys", "--json", address] + keys)
    }

    /// Ends the terminal's program and removes the terminal, for one XFiles
    /// opened; succeeds once it is gone.
    static func closeLine(_ address: String) -> String {
        let quoted = AgentShell.quote(address)
        return #"{ [ -n "$hc" ] && "$hc" kill --json \#(quoted) </dev/null >/dev/null 2>&1; i=0; while [ $i -lt 20 ]; do "$hc" rm --json \#(quoted) </dev/null >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done; [ $i -lt 20 ]; }"#
    }

    public static func close(_ address: String) -> String {
        AgentShell.login([
            resolve,
            #"[ -n "$hc" ] || { echo \#(missing); exit 0; }"#,
            closeLine(address) + " && echo xf-closed",
        ])
    }

    /// A new terminal running the login shell, as one opened in the Herdr
    /// app: the agent is typed into it, as Herdr types it into a pane, so
    /// it runs with what the person's shell sets up, and the shell stays
    /// when the agent quits. Labelled for the Herdr app's space and a tab
    /// of its own; no parent to tell about it; recovered in place if core
    /// restarts.
    public static func openShell(name: String, cwd: String) -> String {
        run([
            "run", "--json", "--bg", "--keep", "--no-parent", "--no-notify",
            "--name", name, "--cwd", cwd,
            "--label", "herdr.space=" + space, "--label", "herdr.tab=" + name,
        ])
    }

    /// What is typed into the shell to start the agent, as Herdr types it
    /// into a pane: the command bare, as a person types it (an alias of the
    /// person's for it applies in both), the arguments quoted.
    public static func commandLine(kind: AgentKind, arguments: [String]) -> String {
        ([kind.binaryName] + arguments.map(AgentShell.quote)).joined(separator: " ")
    }

    /// `@hc/t7`: the SSH terminal attaches to core terminal `t7`.
    public static func attachSession(_ address: String) -> String { session + "/" + address }

    /// The address in an `attachSession`, or nil for a Herdr session.
    public static func attachAddress(_ session: String?) -> String? {
        guard let session, session.hasPrefix(Self.session + "/") else { return nil }
        let address = session.dropFirst(Self.session.count + 1).filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        return address.isEmpty ? nil : String(address)
    }

    // MARK: - Replies

    /// The JSON object core printed. Its errors come as
    /// `{"error":{"kind":…,"message":…}}`.
    public static func object(_ output: String) throws -> [String: Any] {
        var sawMissing = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line == missing { sawMissing = true }
            guard line.hasPrefix("{"),
                  let data = line.data(using: .utf8),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { continue }
            if let error = object["error"] as? [String: Any] {
                throw HerdrError(code: code(error["kind"] as? String), message: error["message"] as? String ?? "")
            }
            return object
        }
        throw HerdrError(
            code: HerdrError.noReply,
            message: sawMissing ? "herdr-core is not installed" : "no reply from herdr-core"
        )
    }

    public static func check(_ output: String) throws { _ = try object(output) }

    /// Core's error kinds, in Herdr's words where XFiles acts on them.
    static func code(_ kind: String?) -> String {
        switch kind {
        case "blocked": return HerdrError.agentBlocked
        case "finished", "not_found": return HerdrError.agentGone
        case nil: return "error"
        case let kind?: return kind
        }
    }

    /// A `read` prints text; only an error is JSON.
    static func screen(_ output: String) throws -> String {
        if output.hasPrefix("{"), output.contains("\"error\"") { try check(output) }
        if output.trimmingCharacters(in: .whitespacesAndNewlines) == missing {
            throw HerdrError(code: HerdrError.noReply, message: "herdr-core is not installed")
        }
        return output
    }

    /// The agents among core's terminals, from what `listLines` printed: live
    /// ones running one of the agents XFiles knows, here (not on another
    /// machine core reaches). Throws unless `hc ls` answered as herdr-core
    /// does; a terminal whose `get` failed (it ended meanwhile) is left out.
    public static func agents(_ output: String) throws -> [HerdrAgent] {
        var listed = false
        var agents: [HerdrAgent] = []
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("{"), let data = line.data(using: .utf8),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { continue }
            if !listed {
                if let error = object["error"] as? [String: Any] {
                    throw HerdrError(code: code(error["kind"] as? String), message: error["message"] as? String ?? "")
                }
                guard object["terminals"] is [Any] else { break }
                listed = true
                continue
            }
            if let agent = agent(from: object) { agents.append(agent) }
        }
        guard listed else { throw HerdrError(code: HerdrError.noReply, message: "no terminals in reply") }
        return agents
    }

    /// The agent in a `get` reply; nil when the terminal runs no agent (a
    /// shell the agent quit to) or has finished.
    public static func agent(_ output: String) throws -> HerdrAgent? {
        agent(from: try object(output))
    }

    /// What a `get` says of a terminal beside its agent: whether it has
    /// finished, and whether only its shell runs in it.
    static func terminalState(_ output: String) -> (finished: Bool, shellOnly: Bool)? {
        guard let terminal = try? object(output) else { return nil }
        let finished = (terminal["state"] as? String) == "finished"
        let foreground = terminal["foreground"] as? [String: Any]
        let name = ((foreground?["name"] as? String) ?? "").lowercased()
        let shells = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "-sh", "-bash", "-zsh", "-fish"]
        return (finished, !finished && agent(from: terminal) == nil && shells.contains(name))
    }

    static func agent(from terminal: [String: Any]) -> HerdrAgent? {
        guard let address = terminal["address"] as? String, !address.isEmpty, !address.contains("/"),
              (terminal["state"] as? String ?? "live") == "live"
        else { return nil }
        let status = terminal["status"] as? [String: Any]
        let foreground = terminal["foreground"] as? [String: Any]
        guard let kind = kind(app: status?["app"] as? String, foreground: foreground) else { return nil }
        let labels = terminal["labels"] as? [String: Any] ?? [:]
        let said = (status?["title"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        return HerdrAgent(
            paneId: address,
            name: terminal["name"] as? String,
            agent: kind.rawValue,
            status: self.status(status?["state"] as? String),
            cwd: (foreground?["cwd"] as? String) ?? (terminal["cwd"] as? String),
            title: said ?? (terminal["title"] as? String),
            session: session,
            tabId: (labels["herdr.tab"] as? String).flatMap { $0.isEmpty ? nil : $0 },
            processId: (foreground?["pid"] as? NSNumber)?.intValue
        )
    }

    /// Which agent a terminal runs: by the name it reports itself under
    /// (`claude-code`, `codex`), or else by the program in front. A
    /// terminal whose agent quit to its shell runs none.
    static func kind(app: String?, foreground: [String: Any]?) -> AgentKind? {
        if let app = app?.lowercased(), !app.isEmpty {
            if app.contains("claude") { return .claude }
            if app.contains("codex") { return .codex }
            if app.contains("grok") { return .grok }
            if app == "agy" || app.contains("antigravity") { return .agy }
        }
        guard let foreground else { return nil }
        var names: [String] = []
        if let name = foreground["name"] as? String { names.append(name) }
        // A Node launcher: `node …/bin/claude`.
        names += (foreground["argv"] as? [String] ?? []).prefix(2)
        for name in names {
            let program = (name as NSString).lastPathComponent
            if let kind = AgentKind.allCases.first(where: { $0.binaryName == program }) { return kind }
        }
        return nil
    }

    /// Core's states. An `error` is an agent back at its prompt; its screen
    /// says what went wrong. A terminal that never said is unknown.
    static func status(_ state: String?) -> HerdrAgentStatus {
        switch state {
        case "idle", "error": return .idle
        case "working": return .working
        case "blocked": return .blocked
        case "done": return .done
        default: return .unknown
        }
    }
}
