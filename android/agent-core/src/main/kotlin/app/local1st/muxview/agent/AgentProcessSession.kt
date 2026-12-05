package app.local1st.muxview.agent

/**
 * Which session a running agent writes, read off its process: the record
 * Claude Code keeps of its running processes (`~/.claude/sessions/<pid>.json`),
 * Grok Build's (`~/.grok/active_sessions.json`), or the conversation the
 * Antigravity CLI holds open (`presence/<id>.lock`). The Swift original is
 * `apple/Sources/MuxviewCore/Agents/AgentProcessSession.swift`.
 *
 * It only reads. It stands in for the agent's Herdr integration hook, which a
 * pane started without it lacks, and serves herdr-core, which has no hooks at
 * all. Codex keeps no such record; its log is found by its folder and time.
 */
object AgentProcessSession {
    /** The agents whose process says which session it runs. */
    fun reads(kind: AgentKind): Boolean = kind != AgentKind.CODEX

    /**
     * The agents whose own `/new` Herdr does not follow: Herdr goes on naming
     * the session it first saw for the process, so the process is asked again
     * now and then. Grok Build keeps the old session open beside the new one;
     * the Antigravity CLI's `/new` (its `/clear`) holds a new conversation
     * open in place of the old. A Claude Code's `/clear` is followed through
     * its logs instead ([AgentRemote.followClears]): its record has been seen
     * still naming the session before (2.1.337).
     */
    fun movesOn(kind: AgentKind): Boolean = kind == AgentKind.GROK || kind == AgentKind.AGY

    /**
     * Whether a message starts a new session in the same process, as the agent
     * reads it: the first word is its `/new` (Grok Build 1.0.92), or `/new` or
     * `/clear` (the Antigravity CLI 1.5.22, one an alias of the other).
     */
    fun startsNew(text: String, kind: AgentKind): Boolean {
        val commands = when (kind) {
            AgentKind.GROK -> setOf("/new")
            AgentKind.AGY -> setOf("/new", "/clear")
            AgentKind.CLAUDE, AgentKind.CODEX -> return false
        }
        val first = text.trim().split(Regex("\\s+")).firstOrNull()?.takeIf { it.isNotEmpty() } ?: return false
        return first in commands
    }

    /**
     * `xf_sid <kind> <pid>`: the session id the process runs, or nothing.
     * Grok Build lists every session a process has open, the one its `/new`
     * began last: the latest `opened_at` is the one it runs. For the
     * Antigravity CLI the open files are read: `/proc` on Linux, `lsof` on a
     * Mac. No globs: zsh, a common login shell, stops at one that matches
     * nothing; and `${p}`, as zsh reads `$p[…]` as a subscript.
     */
    internal val LOOKUP = listOf(
        $$"""xf_sid() { k=$1; p=$2; i=; case $k in""",
        $$"""claude) f="$HOME/.claude/sessions/$p.json"; [ -f "$f" ] && i=$(grep -o '"sessionId": *"[0-9a-fA-F-]*"' "$f" | head -n 1 | grep -o '[0-9a-fA-F-]\{36\}') ;;""",
        $$"""grok) f="$HOME/.grok/active_sessions.json"; [ -f "$f" ] && i=$(tr -d '\n\r' < "$f" | tr '}' '\n' | grep "\"pid\": *${p}[^0-9]" | while IFS= read -r l; do s=$(printf '%s\n' "$l" | grep -o '"session_id": *"[0-9a-fA-F-]*"' | grep -o '[0-9a-fA-F-]\{36\}'); t=$(printf '%s\n' "$l" | grep -o '"opened_at": *"[^"]*"' | cut -d'"' -f4); [ -n "$s" ] && printf '%s %s\n' "$t" "$s"; done | sort | tail -n 1 | grep -o '[0-9a-fA-F-]\{36\}$') ;;""",
        $$"""agy) if [ -d "/proc/$p/fd" ]; then o=$(ls -l "/proc/$p/fd" 2>/dev/null); else o=$(lsof -p "$p" -Fn 2>/dev/null); fi; i=$(printf '%s\n' "$o" | grep -o 'antigravity-cli/presence/[0-9a-fA-F-]*\.lock' | head -n 1 | grep -o '[0-9a-fA-F-]\{36\}') ;;""",
        $$"""esac; [ -n "$i" ] && printf '%s\n' "$i"; }""",
    ).joinToString(" ")

    /**
     * For Herdr's panes, in one round trip: each pane's foreground processes
     * (`herdr pane process-info`), and the session the first of them that has
     * one runs. Prints `xf-ps <agent id> <session id>`.
     */
    fun herdrCommand(agents: List<HerdrAgent>): String {
        val lines = mutableListOf("command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }", LOOKUP)
        for (agent in agents) {
            val kind = agent.kind ?: continue
            if (!reads(kind)) continue
            val cli = HerdrCLI(agent.session ?: HerdrCLI.HERDR_DEFAULT_SESSION)
            val info = (cli.program + listOf("pane", "process-info", "--pane", agent.paneId))
                .joinToString(" ") { AgentShell.quote(it) }
            lines += info + $$""" </dev/null 2>/dev/null | grep -o '"pid": *[0-9]*' | grep -o '[0-9]*$' | """ +
                $$"""while IFS= read -r p; do i=$(xf_sid $${kind.rawValue} "$p"); """ +
                $$"""[ -n "$i" ] && { echo $${AgentShell.quote(MARKER + agent.id)} "$i"; break; }; done"""
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.login(lines)
    }

    /** A process whose id is known: herdr-core reports each terminal's foreground process. */
    data class Process(val id: String, val kind: AgentKind, val pid: Int)

    /** For processes whose ids are known: `xf-ps <id> <session id>` each. */
    fun pidCommand(processes: List<Process>): String {
        val lines = mutableListOf(LOOKUP)
        for (process in processes) {
            if (!reads(process.kind) || process.pid <= 0) continue
            lines += $$"""i=$(xf_sid $${process.kind.rawValue} $${process.pid}); [ -n "$i" ] && echo $${AgentShell.quote(MARKER + process.id)} "$i""""
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    internal const val MARKER = "xf-ps "
    const val DONE_MARKER = "xf-done"

    /** Session ids by agent (or terminal) id, lower-cased. */
    fun parse(output: String): Map<String, String> {
        val found = HashMap<String, String>()
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (!line.startsWith(MARKER)) continue
            val space = line.lastIndexOf(' ')
            if (space < MARKER.length) continue
            val id = AgentText.trimSpaces(line.substring(MARKER.length, space))
            val session = line.substring(space + 1).lowercase()
            if (id.isEmpty() || session.length != 36 || !session.all { it.isHex() || it == '-' }) continue
            found[id] = session
        }
        return found
    }

    private fun Char.isHex(): Boolean = this in '0'..'9' || this in 'a'..'f' || this in 'A'..'F'
}

/**
 * When each agent without a session was last looked up, so a list that
 * polls Herdr reads the processes now and then, not on every poll.
 */
internal class ProcessSessionClock {
    private val asked = HashMap<String, Long>()

    /** Whether [agent] on [connection] is due a look at [nowMillis]; marks it asked. */
    @Synchronized
    fun claim(connection: String, agent: String, nowMillis: Long): Boolean {
        val key = "$connection|$agent"
        val last = asked[key]
        if (last != null && nowMillis - last < RETRY_AFTER_MILLIS) return false
        asked[key] = nowMillis
        return true
    }

    companion object {
        val shared = ProcessSessionClock()

        /**
         * A process that named no session yet (an Antigravity CLI before its
         * first message) is asked again after this long.
         */
        const val RETRY_AFTER_MILLIS = 20_000L
    }
}

/**
 * The session each herdr-core terminal's agent runs, once found: core keeps
 * none (Herdr keeps what it is told). By location and terminal, for the
 * process it was found in; a new process in the terminal starts over.
 */
internal class CoreSessionMemory {
    private data class Entry(val pid: Int?, val session: String)

    private val known = HashMap<String, Entry>()

    private fun key(connection: String, agent: HerdrAgent): String = "$connection|${agent.id}"

    @Synchronized
    fun session(connection: String, agent: HerdrAgent): String? {
        val stored = key(connection, agent)
        val entry = known[stored] ?: return null
        // Found before core named the process (a moment after start): this one.
        if (entry.pid == null && agent.processId != null) known[stored] = Entry(agent.processId, entry.session)
        if (entry.pid != null && agent.processId != null && entry.pid != agent.processId) return null
        return entry.session
    }

    @Synchronized
    fun remember(connection: String, agent: HerdrAgent, session: String) {
        known[key(connection, agent)] = Entry(agent.processId, session)
    }

    /** Drops the terminals of [connection] that are gone. */
    @Synchronized
    fun forget(connection: String, except: List<HerdrAgent>) {
        val keep = except.map { key(connection, it) }.toSet()
        known.keys.removeAll { it.startsWith("$connection|") && it !in keep }
    }

    companion object {
        val shared = CoreSessionMemory()
    }
}

/**
 * The session a Herdr pane's agent moved on to with its own `/new` while Herdr
 * goes on naming the one before (Grok Build takes no report of it; a Claude
 * Code's, followed through its logs, stays here until Herdr takes the report).
 * By location and pane, for as long as Herdr names the same session as when
 * the move was found; once Herdr names another (it took the report, or the
 * pane runs a new process), Herdr is right again.
 */
internal class PaneSessionMemory {
    /** [named]: what Herdr named when the move was found; null until the next list says. */
    private data class Entry(val named: String?, val session: String)

    private val known = HashMap<String, Entry>()

    private fun key(connection: String, agent: HerdrAgent): String = "$connection|${agent.id}"

    /** The session [agent] runs now, Herdr's list as it came; null when Herdr is right. */
    @Synchronized
    fun session(connection: String, agent: HerdrAgent): String? {
        val stored = key(connection, agent)
        val entry = known[stored] ?: return null
        val named = agent.sessionId?.lowercase()
        val basis = entry.named
        if (basis == null) {
            known[stored] = Entry(named, entry.session)
            return if (entry.session == named) null else entry.session
        }
        if (basis != named || entry.session == named) {
            known.remove(stored)
            return null
        }
        return entry.session
    }

    @Synchronized
    fun remember(connection: String, agent: HerdrAgent, named: String?, session: String) {
        known[key(connection, agent)] = Entry(named?.lowercase(), session.lowercase())
    }

    @Synchronized
    fun drop(connection: String, agent: HerdrAgent) {
        known.remove(key(connection, agent))
    }

    /** Drops the panes of [connection] that are gone. */
    @Synchronized
    fun forget(connection: String, except: List<HerdrAgent>) {
        val keep = except.map { key(connection, it) }.toSet()
        known.keys.removeAll { it.startsWith("$connection|") && it !in keep }
    }

    companion object {
        val shared = PaneSessionMemory()
    }
}
