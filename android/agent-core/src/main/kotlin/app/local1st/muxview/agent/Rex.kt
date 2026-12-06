package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal

/**
 * Rex, Superlogical's terminal and its server (`rex`, 1.0.1): the terminals
 * of Rex for Mac and of `rex` on any machine. The Swift original is
 * `apple/Sources/MuxviewCore/Agents/Rex.swift`; the commands are byte for
 * byte alike.
 *
 * Rex knows the program in each terminal by its process (`process`) and by
 * what the program reports itself (OSC 7501, `program_status`): Claude Code,
 * Codex, Grok Build and the Antigravity CLI all report, once the terminal
 * answers their check. It has no hooks: the session a terminal runs is read
 * off its process ([AgentProcessSession]), as for herdr-core.
 *
 * Its agents are [HerdrAgent]s of the session [SESSION], a name no Herdr
 * session can have, with the terminal block's ID as their pane. Rex has no
 * command that shows a block in a terminal from outside, so a Rex agent has
 * no terminal to open ([HerdrAgent.canOpenTerminal]).
 */
object Rex {
    /** The session Rex agents carry. */
    const val SESSION = "@rex"

    internal const val MISSING = "xf-no-rex"
    internal const val STOPPED = "xf-rex-stopped"
    internal const val LIST_MARKER = "xf-rex"
    internal const val FAILED = "xf-rex-error"

    /**
     * `$rx`: Superlogical's `rex`, on the login PATH, where its installs put
     * it (`~/.local/bin` for one without root, which Rex itself looks in over
     * SSH; `/usr/local/bin`; its packages' `/usr/bin`), or inside Rex for
     * Mac. Debian and Fedora ship another program named `rex`, a Perl script
     * that runs tasks, which may come first on the PATH: a candidate counts
     * only when it is no script and its `version` names Rex's API revision.
     * No single quote in it, so a script that is itself one single-quoted
     * argument (XFiles' terminal check) takes it as it is.
     */
    val RESOLVE = $$"""rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"""

    /**
     * `xf_rex <words>`: runs `rex` without starting a server (a look at a
     * server that is not running must not start an empty one), and prints
     * what it printed, or `xf-rex-error <exit status> <message>` where it
     * failed: 3 for a terminal that is gone, 4 for no server running.
     */
    internal val CALL = $$"""xf_rex() { xo=$(REX_AUTOSTART=0 "$rx" "$@" </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then [ -z "$xo" ] || printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi; return $xs; }"""

    /**
     * One terminal block as the clients read it: the process in front, the
     * status its programs reported, its title. Lua, for `rex do`, which runs
     * on the server's machine and returns its result as one line of JSON.
     */
    private const val BLOCK_FUNCTION = """local function xf_block(sid, b) local function m(name) return (rex.call("block.method", { session_id = sid, block_id = b.block_id, method = name })) end local p = m("process") or {} local t = m("title") or {} return { session = sid, block = b.block_id, label = b.label, window = b.window_id, foreground = p.foreground, status = m("program_status"), title = t.title } end"""

    /**
     * Every terminal of every session, on this machine: Rex reaches terminals
     * on other hosts too, whose processes and files are not here. A session's
     * blocks are listed only to a connection attached to it.
     */
    internal const val LIST_SCRIPT = BLOCK_FUNCTION + " " + """local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local out = {} for _, s in ipairs(list.sessions or {}) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.creator_name == "com.superlogical.terminal" and b.block_id ~= nil and (host == nil or b.host_id == nil or b.host_id == host) then out[#out + 1] = xf_block(sid, b) end end rex.call("session.detach", { session_id = sid }) end end return { rex = 1, blocks = out }"""

    /** The block `rex do -s <block> -b <block>` names. */
    internal const val GET_SCRIPT = BLOCK_FUNCTION + " " + """local sid, bid = rex.session_id, rex.block_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local got = rex.call("session.list_blocks", { session_id = sid }) local found for _, b in ipairs((got and got.blocks) or {}) do if b.block_id == bid then found = b end end if found == nil then return { error = { kind = "not_found", message = "The terminal is gone" } } end local r = xf_block(sid, found) rex.call("session.detach", { session_id = sid }) return { rex = 1, block = r }"""

    /**
     * Pastes `rex.args.text` into the block, as a paste: bracketed where the
     * program asked for it, so a message's lines stay one message. Refused
     * while the program in front waits at a dialog.
     */
    internal const val PASTE_SCRIPT = """local sid, bid = rex.session_id, rex.block_id local st = rex.call("block.method", { session_id = sid, block_id = bid, method = "program_status" }) for _, r in ipairs((st and st.records) or {}) do if r.id == nil and r.state == "blocked" then return { error = { kind = "blocked", message = "The agent is waiting at a dialog" } } end end local _, err = rex.call("block.event", { session_id = sid, block_id = bid, event = { type = "paste", payload = { text = rex.args.text } } }) if err ~= nil then error(err, 0) end return { rex = 1, ok = true }"""

    /**
     * A window with a new terminal in the server's first session, as a new
     * tab of Herdr's goes in its first workspace, or in a new session, which
     * Rex names, where there is none; a terminal already labelled
     * `rex.args.name`, in any session, is returned instead (`existing`). The
     * window does not take the session's focus.
     */
    internal const val OPEN_SCRIPT = """local a = rex.args local layout = { block = { flavor = "com.superlogical.terminal.shell", label = a.name, options = { cwd = a.cwd, initial_input = a.input } } } local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local sessions = list.sessions or {} for _, s in ipairs(sessions) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.label == a.name and b.creator_name == "com.superlogical.terminal" and (host == nil or b.host_id == nil or b.host_id == host) then return { rex = 1, session = sid, block = b.block_id, window = b.window_id, existing = true } end end rex.call("session.detach", { session_id = sid }) end end local first = sessions[1] if first == nil then local made, cerr = rex.call("session.create", { initial_windows = { { layout = layout, window_label = a.label } } }) if cerr ~= nil then error(cerr, 0) end local w = made.initial_windows[1] return { rex = 1, session = made.session_id, block = w.block_ids[1], window = w.window_id } end local sid = first.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local made, werr = rex.call("session.new_window", { session_id = sid, layout = layout, window_label = a.label, focus = false }) if werr ~= nil then error(werr, 0) end return { rex = 1, session = sid, block = made.block_ids[1], window = made.window_id }"""

    /**
     * After an `xf-rex` line, the terminals as [LIST_SCRIPT] returns them;
     * `xf-no-rex` where Rex is not installed, `xf-rex-stopped` where no
     * server runs. Part of [HerdrCLI.liveAcrossSessions].
     */
    internal val LIST_LINES = listOf(
        RESOLVE,
        CALL,
        $$"""if [ -z "$rx" ]; then echo $$MISSING; else xl=$(xf_rex do -e $${AgentShell.quote(LIST_SCRIPT)}); if [ $? -eq 4 ]; then echo $$STOPPED; else echo $$LIST_MARKER; printf '%s\n' "$xl"; fi; fi""",
    )

    private fun run(lines: List<String>): String =
        AgentShell.login(listOf(RESOLVE, $$"""[ -n "$rx" ] || { echo $$MISSING; exit 0; }""", CALL) + lines)

    /**
     * `--args`: one JSON object, its keys sorted, as the Swift client writes
     * it, so the commands are byte for byte alike.
     */
    internal fun args(fields: Map<String, String>): String =
        AgentShell.quote(Json.stringify(fields.toSortedMap()))

    fun get(block: String): String {
        val target = AgentShell.quote(block)
        return run(listOf("xf_rex do -s $target -b $target -e ${AgentShell.quote(GET_SCRIPT)}"))
    }

    /**
     * The bottom of the block's capture, as many lines as the terminal has
     * rows, with its colours and styles as escape sequences: Rex keeps them
     * for a reader, as Herdr's TUI does. With [lines], that many lines of
     * history above it too, as plain text with the lines the terminal
     * wrapped joined. A capture holds all of the scrollback; it is cut on the
     * server.
     */
    fun read(block: String, lines: Int? = null): String {
        val target = AgentShell.quote(block)
        val capture = if (lines != null) {
            $$"""REX_AUTOSTART=0 "$rx" capture -b $$target --unwrap </dev/null 2>/dev/null | tail -n "$(( ${n:-40} + $$lines ))""""
        } else {
            $$"""REX_AUTOSTART=0 "$rx" capture -b $$target --format vt </dev/null 2>/dev/null | tail -n "${n:-40}""""
        }
        return run(
            listOf(
                $$"""xz=$(xf_rex block call -b $$target size) && { n=$(printf '%s' "$xz" | tr ',{' '\n\n' | sed -n 's/^ *"rows": *\([0-9]*\).*/\1/p' | head -n 1); $$capture; } || printf '%s\n' "$xz"""",
            ),
        )
    }

    /**
     * Pastes [text] and presses Enter. Refused while the agent waits at a
     * dialog (`blocked`). Rex types the words as they are.
     */
    fun send(block: String, text: String): String {
        val target = AgentShell.quote(block)
        return run(
            listOf(
                $$"""xp=$(xf_rex do -s $$target -b $$target -e $${AgentShell.quote(PASTE_SCRIPT)} --args $${args(mapOf("text" to text))}); xq=$?; printf '%s\n' "$xp"""",
                // The program takes in the paste before the Enter that sends it.
                $$"""if [ $xq -eq 0 ]; then case $xp in *'"error"'*) ;; *) sleep 0.3; xf_rex send-key -b $$target enter ;; esac; fi""",
            ),
        )
    }

    /**
     * Presses [keys], named as Herdr names them (`esc`, `shift+tab`,
     * `ctrl+u`): Rex's key names are the same.
     */
    fun keys(block: String, keys: List<String>): String {
        val target = AgentShell.quote(block)
        return run(
            listOf(
                "xf_rex send-key -b $target " + keys.joinToString(" ") { AgentShell.quote(it) } +
                    """ >/dev/null && echo '{"rex":1,"ok":true}'""",
            ),
        )
    }

    /**
     * Closes the block and ends its program, for one a client opened; its
     * window goes with it when it was the window's only block.
     */
    internal fun closeLine(block: String): String = "xf_rex block close ${AgentShell.quote(block)} >/dev/null"

    fun close(block: String): String = run(listOf(closeLine(block) + " && echo xf-closed"))

    /**
     * A new terminal for an agent, [name]d, in its own window labelled
     * [label] in the first Rex session (`session.list`'s order, which the
     * person can change), running the login shell in [cwd], as one opened
     * in Rex; [input] is typed into it once it starts, as Herdr
     * types the agent's command into a pane. So the agent runs with what the
     * person's shell sets up, and the shell stays when the agent quits. A
     * server that is not running is started where `rex` starts one.
     */
    fun open(name: String, label: String, cwd: String, input: String): String {
        val arguments = args(mapOf("name" to name, "label" to label, "cwd" to cwd, "input" to input))
        return run(
            listOf(
                $$"""xo=$("$rx" do -e $${AgentShell.quote(OPEN_SCRIPT)} --args $$arguments </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi""",
            ),
        )
    }

    // Replies

    /**
     * The JSON object `rex` printed (`object(_:)` in the Swift original). A
     * failed `rex` prints `xf-rex-error <exit status> <message>`; a script's
     * own errors come as `{"error":{"kind":…,"message":…}}`.
     */
    @Throws(HerdrError::class)
    fun jsonObject(output: String): Map<String, JsonVal> {
        var sawMissing = false
        var found: Map<String, JsonVal>? = null
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (line == MISSING) {
                sawMissing = true
                continue
            }
            if (line.startsWith("$FAILED ")) throw failure(line)
            if (found != null || !line.startsWith("{")) continue
            val reply = parseObject(line) ?: continue
            (reply["error"] as? JsonVal.Obj)?.let { error ->
                throw HerdrError(code(error.map["kind"].string()), error.map["message"].string() ?: "")
            }
            found = reply
        }
        found?.let { return it }
        throw HerdrError(HerdrError.NO_REPLY, if (sawMissing) "Rex is not installed" else "no reply from Rex")
    }

    @Throws(HerdrError::class)
    fun check(output: String) {
        jsonObject(output)
    }

    /** What a failed `rex` said, by its exit status. */
    internal fun failure(line: String): HerdrError {
        val words = line.substring(FAILED.length + 1)
        val status = words.substringBefore(' ')
        var message = if (words.contains(' ')) AgentText.trimSpaces(words.substringAfter(' ')) else ""
        if (message.startsWith("Error: ")) message = message.removePrefix("Error: ")
        return when (status.toIntOrNull()) {
            3 -> HerdrError(HerdrError.AGENT_GONE, message)
            4 -> HerdrError(HerdrError.SERVER_NOT_RUNNING, message)
            else -> HerdrError("error", message.ifEmpty { "Rex failed" })
        }
    }

    internal fun code(kind: String?): String = when (kind) {
        "blocked" -> HerdrError.AGENT_BLOCKED
        "not_found" -> HerdrError.AGENT_GONE
        null -> "error"
        else -> kind
    }

    /**
     * A [read]'s screen: with its escape sequences, or else as plain text.
     * Rex ends its lines with CR LF; only the LF is kept.
     */
    @Throws(HerdrError::class)
    internal fun screen(output: String, ansi: Boolean = true): String {
        val trimmed = output.trim()
        if (trimmed == MISSING) throw HerdrError(HerdrError.NO_REPLY, "Rex is not installed")
        if (trimmed.startsWith("$FAILED ") && !trimmed.contains('\n')) throw failure(trimmed)
        val text = output.replace("\r\n", "\n").replace("\r", "")
        return if (ansi) text else ClaudeInputBox.plainText(text)
    }

    /**
     * The agents among Rex's terminals, from what [LIST_SCRIPT] returned:
     * those running one of the agents the clients know. Throws unless Rex
     * answered.
     */
    @Throws(HerdrError::class)
    fun agents(output: String): List<HerdrAgent> {
        val reply = jsonObject(output)
        if (reply["rex"] == null) throw HerdrError(HerdrError.NO_REPLY, "no terminals in reply")
        return list(reply["blocks"]).mapNotNull { agentFrom(it) }
    }

    /**
     * The agent in a [get] reply; null when the terminal runs no agent (a
     * shell the agent quit to).
     */
    @Throws(HerdrError::class)
    fun agent(output: String): HerdrAgent? {
        val block = objectOf(jsonObject(output)["block"])
            ?: throw HerdrError(HerdrError.NO_REPLY, "no terminal in reply")
        return agentFrom(block)
    }

    /**
     * What a [get] says of a terminal beside its agent: whether it is gone
     * (its program ended and took the terminal along), and whether only its
     * shell runs in it.
     */
    internal fun terminalState(output: String): HerdrCore.TerminalState? {
        val reply = try {
            jsonObject(output)
        } catch (error: HerdrError) {
            return if (error.code == HerdrError.AGENT_GONE) HerdrCore.TerminalState(finished = true, shellOnly = false) else null
        }
        val block = objectOf(reply["block"]) ?: return null
        val foreground = objectOf(block["foreground"])
        return HerdrCore.TerminalState(false, agentFrom(block) == null && foreground?.let { isShell(it) } == true)
    }

    /** A JSON list as Lua returns it: an empty one comes as `{}`. */
    internal fun list(value: JsonVal?): List<Map<String, JsonVal>> {
        val items = (value as? JsonVal.Arr)?.items ?: return emptyList()
        if (items.any { it !is JsonVal.Obj }) return emptyList()
        return items.map { (it as JsonVal.Obj).map }
    }

    internal fun agentFrom(block: Map<String, JsonVal>): HerdrAgent? {
        val id = block["block"].string()
        if (id.isNullOrEmpty()) return null
        val foreground = objectOf(block["foreground"])
        val record = rootRecord(block["status"])
        val kind = kind(record, foreground) ?: return null
        val said = record?.get("title").string()?.ifEmpty { null }
        val title = block["title"].string()?.ifEmpty { null }
        return HerdrAgent(
            paneId = id,
            name = block["label"].string()?.ifEmpty { null },
            agent = kind.rawValue,
            status = status(record, kind),
            cwd = foreground?.get("cwd").string(),
            title = said ?: title,
            session = SESSION,
            tabId = block["window"].string()?.ifEmpty { null },
            processId = (foreground?.get("pid") as? JsonVal.Num)?.value?.toInt(),
        )
    }

    /** The record a program reports without an id, its own state; others are its workers'. */
    internal fun rootRecord(status: JsonVal?): Map<String, JsonVal>? {
        val map = objectOf(status) ?: return null
        return list(map["records"]).firstOrNull { it["id"] == null }
    }

    /**
     * Which agent a terminal runs: by the program in front, or else by the
     * name the program in front reports itself under (`claude-code`): a
     * script's interpreter is all Rex names for a program run by `bash`.
     * Only a record of the program in front itself counts: Rex keeps a
     * `done` or `error` record after its program exits, and a shell at its
     * prompt runs no agent.
     */
    internal fun kind(record: Map<String, JsonVal>?, foreground: Map<String, JsonVal>?): AgentKind? {
        if (foreground == null) return null
        programKind(foreground)?.let { return it }
        if (record == null) return null
        val app = (record["effective_app"] ?: record["app"]).string() ?: return null
        val owner = (objectOf(record["owner"])?.get("pid") as? JsonVal.Num)?.value ?: return null
        val pid = (foreground["pid"] as? JsonVal.Num)?.value ?: return null
        if (owner.toInt() != pid.toInt()) return null
        return HerdrCore.kind(app, null)
    }

    /**
     * The agent the program in front is, by its file names: the script an
     * interpreter runs (`node …/bin/claude`), the name it was started under
     * (a Claude Code is a file named for its version), its executable.
     */
    internal fun programKind(foreground: Map<String, JsonVal>): AgentKind? {
        for (key in listOf("script", "argv0", "name", "invoked_path", "path")) {
            val value = foreground[key].string()
            if (value.isNullOrEmpty()) continue
            val file = value.substringAfterLast('/')
            for (name in listOf(file, withoutExtension(file))) {
                AgentKind.entries.firstOrNull { it.binaryName == name }?.let { return it }
            }
        }
        return null
    }

    /** Foundation's `deletingPathExtension`: a leading dot names no extension. */
    private fun withoutExtension(file: String): String {
        val dot = file.lastIndexOf('.')
        return if (dot > 0) file.substring(0, dot) else file
    }

    private val SHELLS = setOf("sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu")

    /**
     * A shell, as far as Rex tells: it names the script an interpreter such
     * as `node` runs, but not one `bash` runs, which reads as a shell too.
     * For a terminal whose agent is not found.
     */
    internal fun isShell(foreground: Map<String, JsonVal>): Boolean {
        if (foreground["script"] != null) return false
        return listOf(foreground["name"], foreground["argv0"]).any { value ->
            val file = value.string()?.substringAfterLast('/') ?: return@any false
            file.removePrefix("-") in SHELLS
        }
    }

    /** What the agent's own record says it does; a record of another program's says nothing of it. */
    internal fun status(record: Map<String, JsonVal>?, kind: AgentKind): HerdrAgentStatus {
        if (record == null) return HerdrAgentStatus.UNKNOWN
        val app = (record["effective_app"] ?: record["app"]).string()
        if (app != null && HerdrCore.kind(app, null) != kind) return HerdrAgentStatus.UNKNOWN
        return HerdrCore.status(record["state"].string())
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
}
