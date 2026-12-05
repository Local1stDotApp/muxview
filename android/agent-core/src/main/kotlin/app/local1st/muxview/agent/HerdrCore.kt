package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.util.Locale

/**
 * herdr-core (`hc`), Herdr's terminal runtime: the terminals of the Herdr
 * desktop app, and of `hc run` at the desk (herdr-core 0.1.23). The Swift
 * original is `apple/Sources/MuxviewCore/Agents/HerdrCore.swift`; the commands are
 * byte for byte alike.
 *
 * Core knows an agent by what the agent itself reports (OSC 7501: Claude
 * Code, Codex, Grok Build and the Antigravity CLI all do, once the terminal
 * answers their check), not by reading its screen, and it has no hooks: the
 * session a terminal runs is read off its process ([AgentProcessSession]).
 *
 * Its agents are [HerdrAgent]s of the session [SESSION], a name no Herdr
 * session can have, with the terminal's address (`t7`) as their pane.
 */
object HerdrCore {
    /** The session core agents carry. */
    const val SESSION = "@hc"

    /**
     * Where XFiles' own agents go in the Herdr app: one space, a tab each.
     * The app places a labelled terminal it does not show yet under the
     * label's id.
     */
    const val SPACE = "xfiles"

    /**
     * Finds core on the login PATH as `herdr-core`, the name every install
     * gives it (in `~/.local/bin`, which [AgentShell.PATH_EXPORT] adds). Its
     * short name `hc` is added only where no other `hc` is: some window
     * managers ship one.
     */
    internal val RESOLVE = $$"""hc=$(command -v herdr-core 2>/dev/null)"""

    internal const val MISSING = "xf-no-hc"
    internal const val STOPPED = "xf-core-stopped"
    internal const val LIST_MARKER = "xf-core"

    /**
     * `$hs`: the socket of a running core, where `hc` looks for it
     * (herdr-core's `paths.rs`): `HC_SOCKET`, else `socket` in its
     * config.toml, else its runtime folder. Every `hc` command starts a core
     * that is not running, so a look at the agents asks only a core that runs.
     */
    internal val SOCKET =
        $$"""hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi"""

    /**
     * After an `xf-core` line, `hc ls` and then each live terminal's own
     * record (`hc get`): the list keeps only a summary, without the program
     * in front, its process or the terminal's labels. `xf-no-hc` where core
     * is not installed, `xf-core-stopped` where it does not run. Part of
     * [HerdrCLI.liveAcrossSessions].
     */
    internal val LIST_LINES = listOf(
        RESOLVE,
        SOCKET,
        $$"""if [ -z "$hc" ]; then echo $$MISSING; elif [ -S "$hs" ]; then echo $$LIST_MARKER; l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo $$STOPPED; fi""",
    )

    private fun run(words: List<String>): String = AgentShell.login(
        listOf(
            RESOLVE,
            $$"""[ -n "$hc" ] || { echo $$MISSING; exit 0; }""",
            "\"\$hc\" " + words.joinToString(" ") { AgentShell.quote(it) } + " </dev/null 2>&1",
        ),
    )

    fun get(address: String): String = run(listOf("get", "--json", address))

    /**
     * The screen as plain text (core keeps no colours for a reader), with
     * [lines] of history above it.
     */
    fun read(address: String, lines: Int? = null): String =
        run(listOf("read", address) + (lines?.let { listOf("--lines", it.toString()) } ?: emptyList()))

    /**
     * Pastes [text] and presses Enter, once the screen settles. Refused while
     * the agent waits at a dialog (`blocked`); a draft the person is typing at
     * the desk holds it. Core types the words as they are: it tags only what
     * one agent sends another. A leading dash would be read as an option.
     */
    fun send(address: String, text: String): String =
        run(listOf("send", "--json", address, if (text.startsWith("-")) " $text" else text))

    fun keys(address: String, keys: List<String>): String = run(listOf("keys", "--json", address) + keys)

    /**
     * Ends the terminal's program and removes the terminal, for one XFiles
     * opened; succeeds once it is gone.
     */
    internal fun closeLine(address: String): String {
        val quoted = AgentShell.quote(address)
        return $$"""{ [ -n "$hc" ] && "$hc" kill --json $$quoted </dev/null >/dev/null 2>&1; i=0; while [ $i -lt 20 ]; do "$hc" rm --json $$quoted </dev/null >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done; [ $i -lt 20 ]; }"""
    }

    fun close(address: String): String = AgentShell.login(
        listOf(
            RESOLVE,
            $$"""[ -n "$hc" ] || { echo $$MISSING; exit 0; }""",
            closeLine(address) + " && echo xf-closed",
        ),
    )

    /**
     * A new terminal running the login shell, as one opened in the Herdr app:
     * the agent is typed into it, as Herdr types it into a pane, so it runs
     * with what the person's shell sets up, and the shell stays when the
     * agent quits. Labelled for the Herdr app's space and a tab of its own; no
     * parent to tell about it; recovered in place if core restarts.
     */
    fun openShell(name: String, cwd: String): String = run(
        listOf(
            "run", "--json", "--bg", "--keep", "--no-parent", "--no-notify",
            "--name", name, "--cwd", cwd,
            "--label", "herdr.space=$SPACE", "--label", "herdr.tab=$name",
        ),
    )

    /**
     * What is typed into the shell to start the agent, as Herdr types it into a pane: the command
     * bare, as a person types it (an alias of the person's for it applies in both), the arguments
     * quoted.
     */
    fun commandLine(kind: AgentKind, arguments: List<String>): String =
        (listOf(kind.binaryName) + arguments.map { AgentShell.quote(it) }).joinToString(" ")

    /** `@hc/t7`: the SSH terminal attaches to core terminal `t7`. */
    fun attachSession(address: String): String = "$SESSION/$address"

    /** The address in an [attachSession], or null for a Herdr session. */
    fun attachAddress(session: String?): String? {
        if (session == null || !session.startsWith("$SESSION/")) return null
        val address = session.substring(SESSION.length + 1).filter { it.code < 128 && it.isLetterOrDigit() }
        return address.ifEmpty { null }
    }

    // Replies

    /**
     * The JSON object core printed (`object(_:)` in the Swift original). Its
     * errors come as `{"error":{"kind":…,"message":…}}`.
     */
    @Throws(HerdrError::class)
    fun jsonObject(output: String): Map<String, JsonVal> {
        var sawMissing = false
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (line == MISSING) sawMissing = true
            if (!line.startsWith("{")) continue
            val reply = parseObject(line) ?: continue
            (reply["error"] as? JsonVal.Obj)?.let { throw error(it) }
            return reply
        }
        throw HerdrError(
            HerdrError.NO_REPLY,
            if (sawMissing) "herdr-core is not installed" else "no reply from herdr-core",
        )
    }

    @Throws(HerdrError::class)
    fun check(output: String) {
        jsonObject(output)
    }

    /** Core's error kinds, in Herdr's words where XFiles acts on them. */
    internal fun code(kind: String?): String = when (kind) {
        "blocked" -> HerdrError.AGENT_BLOCKED
        "finished", "not_found" -> HerdrError.AGENT_GONE
        null -> "error"
        else -> kind
    }

    private fun error(error: JsonVal.Obj): HerdrError =
        HerdrError(code(error.map["kind"].string()), error.map["message"].string() ?: "")

    /** A `read` prints text; only an error is JSON. */
    @Throws(HerdrError::class)
    internal fun screen(output: String): String {
        if (output.startsWith("{") && output.contains("\"error\"")) check(output)
        if (output.trim() == MISSING) {
            throw HerdrError(HerdrError.NO_REPLY, "herdr-core is not installed")
        }
        return output
    }

    /**
     * The agents among core's terminals, from what [LIST_LINES] printed: live
     * ones running one of the agents XFiles knows, here (not on another
     * machine core reaches). Throws unless `hc ls` answered as herdr-core
     * does; a terminal whose `get` failed (it ended meanwhile) is left out.
     */
    @Throws(HerdrError::class)
    fun agents(output: String): List<HerdrAgent> {
        var listed = false
        val agents = ArrayList<HerdrAgent>()
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (!line.startsWith("{")) continue
            val reply = parseObject(line) ?: continue
            if (!listed) {
                (reply["error"] as? JsonVal.Obj)?.let { throw error(it) }
                if (reply["terminals"] !is JsonVal.Arr) break
                listed = true
                continue
            }
            agentFrom(reply)?.let { agents += it }
        }
        if (!listed) throw HerdrError(HerdrError.NO_REPLY, "no terminals in reply")
        return agents
    }

    /**
     * The agent in a `get` reply; null when the terminal runs no agent (a
     * shell the agent quit to) or has finished.
     */
    @Throws(HerdrError::class)
    fun agent(output: String): HerdrAgent? = agentFrom(jsonObject(output))

    /** What a `get` says of a terminal beside its agent. */
    data class TerminalState(
        /** The terminal's program ended. */
        val finished: Boolean,
        /** Only its shell runs in it: the agent quit, or was not typed yet. */
        val shellOnly: Boolean,
    )

    private val SHELLS = setOf("sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "-sh", "-bash", "-zsh", "-fish")

    internal fun terminalState(output: String): TerminalState? {
        val terminal = try {
            jsonObject(output)
        } catch (_: HerdrError) {
            return null
        }
        val finished = terminal["state"].string() == "finished"
        val name = (objectOf(terminal["foreground"])?.get("name").string() ?: "").lowercase(Locale.ROOT)
        return TerminalState(finished, !finished && agentFrom(terminal) == null && name in SHELLS)
    }

    internal fun agentFrom(terminal: Map<String, JsonVal>): HerdrAgent? {
        val address = terminal["address"].string()
        if (address.isNullOrEmpty() || address.contains("/")) return null
        if ((terminal["state"].string() ?: "live") != "live") return null
        val status = objectOf(terminal["status"])
        val foreground = objectOf(terminal["foreground"])
        val kind = kind(status?.get("app").string(), foreground) ?: return null
        val labels = objectOf(terminal["labels"]) ?: emptyMap()
        val said = status?.get("title").string()?.ifEmpty { null }
        return HerdrAgent(
            paneId = address,
            name = terminal["name"].string(),
            agent = kind.rawValue,
            status = status(status?.get("state").string()),
            cwd = foreground?.get("cwd").string() ?: terminal["cwd"].string(),
            title = said ?: terminal["title"].string(),
            session = SESSION,
            tabId = labels["herdr.tab"].string()?.ifEmpty { null },
            processId = (foreground?.get("pid") as? JsonVal.Num)?.value?.toInt(),
        )
    }

    /**
     * Which agent a terminal runs: by the name it reports itself under
     * (`claude-code`, `codex`), or else by the program in front. A terminal
     * whose agent quit to its shell runs none.
     */
    internal fun kind(app: String?, foreground: Map<String, JsonVal>?): AgentKind? {
        val reported = app?.lowercase(Locale.ROOT)
        if (!reported.isNullOrEmpty()) {
            if ("claude" in reported) return AgentKind.CLAUDE
            if ("codex" in reported) return AgentKind.CODEX
            if ("grok" in reported) return AgentKind.GROK
            if (reported == "agy" || "antigravity" in reported) return AgentKind.AGY
        }
        if (foreground == null) return null
        val names = ArrayList<String>()
        foreground["name"].string()?.let { names += it }
        // A Node launcher: `node …/bin/claude`.
        names += strings(foreground["argv"]).take(2)
        for (name in names) {
            val program = name.substringAfterLast('/')
            AgentKind.entries.firstOrNull { it.binaryName == program }?.let { return it }
        }
        return null
    }

    /**
     * Core's states. An `error` is an agent back at its prompt; its screen
     * says what went wrong. A terminal that never said is unknown.
     */
    internal fun status(state: String?): HerdrAgentStatus = when (state) {
        "idle", "error" -> HerdrAgentStatus.IDLE
        "working" -> HerdrAgentStatus.WORKING
        "blocked" -> HerdrAgentStatus.BLOCKED
        "done" -> HerdrAgentStatus.DONE
        else -> HerdrAgentStatus.UNKNOWN
    }

    private fun parseObject(line: String): Map<String, JsonVal>? = try {
        (Json.parse(line) as? JsonVal.Obj)?.map
    } catch (_: Exception) {
        // A line that is not JSON is only a banner.
        null
    }

    private fun objectOf(value: JsonVal?): Map<String, JsonVal>? = (value as? JsonVal.Obj)?.map

    /** Swift's `as? String`: a string and nothing coerced into one. */
    private fun JsonVal?.string(): String? = (this as? JsonVal.Str)?.value

    /** Swift's `as? [String] ?? []`: one element of another type voids the list. */
    private fun strings(value: JsonVal?): List<String> {
        val items = (value as? JsonVal.Arr)?.items ?: return emptyList()
        if (items.any { it !is JsonVal.Str }) return emptyList()
        return items.map { (it as JsonVal.Str).value }
    }
}
