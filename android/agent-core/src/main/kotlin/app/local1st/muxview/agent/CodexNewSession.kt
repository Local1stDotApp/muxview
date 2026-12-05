package app.local1st.muxview.agent

/**
 * A running Codex moving on to a new conversation in the same process and the
 * same Herdr tab, as at the desk. Mirrors `CodexNewSession` on iOS.
 *
 * Codex 0.169 starts one with `/new` ("start a new chat during a
 * conversation"), `/clear` (the same, after clearing the terminal) and `/fork`
 * (a copy of this one), and with "Yes, clear context and implement" ("Start a
 * fresh thread") under a plan. Unlike Claude Code it writes the new log only
 * once the new conversation has its first message, and the log names no
 * conversation before it. Without Herdr's hook, Herdr goes on reporting the old
 * session for the pane.
 */
object CodexNewSession {
    val COMMANDS = setOf("/new", "/clear", "/fork")

    /** Whether a message is one of the commands: its first word. */
    fun starts(text: String): Boolean {
        val first = text.trim().split(Regex("\\s+")).firstOrNull() ?: return false
        return first in COMMANDS
    }

    /**
     * Whether answering [dialog] with [key] (a choice's number) starts a new
     * conversation: "2. Yes, clear context and implement  Start a fresh thread"
     * under Codex's plan. Codex words its choices in English.
     */
    fun startsFresh(dialog: String, key: String): Boolean {
        val number = key.toIntOrNull() ?: return false
        for (raw in dialog.split('\n')) {
            var line = raw.trim()
            if (line.startsWith("›")) line = line.substring(1).trim()
            if (!line.startsWith("$number. ")) continue
            val words = line.lowercase()
            return words.contains("clear context") || words.contains("fresh thread")
        }
        return false
    }

    /**
     * When a Codex thread began (Unix seconds), from its id: Codex 0.16x names
     * threads with UUIDv7, whose first 48 bits are the Unix time in
     * milliseconds. Null for an id of another kind.
     */
    fun startTime(threadId: String): Double? {
        val hex = threadId.lowercase().filter { it in '0'..'9' || it in 'a'..'f' }
        if (hex.length != 32 || hex[12] != '7') return null
        val millis = hex.substring(0, 12).toLongOrNull(16) ?: return null
        return millis / 1000.0
    }

    // ---- A message that went to another conversation ----

    /**
     * A piece of [text] to look for in a log as Codex writes it (JSON, with `"`
     * and `\` escaped): its first line up to either of those, at most 80
     * characters. Null when that leaves too little to tell one message from
     * another.
     */
    fun needle(text: String): String? {
        val firstLine = text.lineSequence().firstOrNull().orEmpty()
        val piece = firstLine.takeWhile { it != '"' && it != '\\' }.take(80).trim(' ')
        return if (piece.length >= 12) piece else null
    }

    /**
     * The Codex logs changed in the last [minutes] that hold [needle]: for each,
     * `==> path <==`, the timestamp of the last line that holds it, and its
     * working folder, after the server's own time (`xf-now <seconds>`). A
     * message sent from here goes to whatever conversation the pane runs; after
     * a `/new` at the desk Herdr still names the one before, and the message is
     * found here instead.
     */
    fun holdingCommand(home: AgentHome, needle: String, minutes: Int): String {
        val string = """"(\\.|[^"\\])*""""
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo ${AgentSessionScan.DONE_MARKER}; exit 0; }",
                $$"""echo "xf-now $(date +%s)"""",
                $$"""for f in $(find sessions -type f -name 'rollout-*.jsonl' -mmin -$${maxOf(1, minutes)} 2>/dev/null); do """ +
                    "t=\$(LC_ALL=C grep -F -- ${AgentShell.quote(needle)} \"\$f\" | tail -n 1 | LC_ALL=C grep -o '\"timestamp\":\"[^\"]*\"' | head -n 1); " +
                    $$"""[ -n "$t" ] || continue; echo "==> $f <=="; echo "$t"; """ +
                    $$"""head -n 1 "$f" | LC_ALL=C grep -E -o '"cwd": ?$${string}|"source": ?\{"subagent"' | head -n 2; done""",
                "echo ${AgentSessionScan.DONE_MARKER}",
            ),
        )
    }

    /**
     * The conversation in [cwd] whose log took the message, from what
     * [holdingCommand] printed: written no earlier than the message was sent
     * ([sentSecondsAgo], against the server's clock), not one of [excluding],
     * not a subagent's. The newest such log.
     */
    fun parseHolding(output: String, cwd: String, excluding: Set<String>, sentSecondsAgo: Double): String? {
        val index = AgentSessionScan.parseCodexIndex(output) ?: return null
        val now = AgentSessionScan.serverNow(output) ?: return null
        val stamps = HashMap<String, Double>()
        var current: String? = null
        for (line in AgentText.lines(output)) {
            if (line.startsWith("==> ") && line.endsWith(" <==")) {
                current = line.substring(4, line.length - 4)
            } else if (current != null && line.startsWith("\"timestamp\":\"")) {
                time(line.removePrefix("\"timestamp\":\"").removeSuffix("\""))?.let { stamps[current!!] = it }
            }
        }
        val earliest = now - sentSecondsAgo - 10
        fun folder(path: String) = if (path.length > 1 && path.endsWith("/")) path.dropLast(1) else path
        return index.cwd.mapNotNull { (path, logCwd) ->
            if (folder(logCwd) != folder(cwd) || path in index.subagents) return@mapNotNull null
            val stamp = stamps[path] ?: return@mapNotNull null
            if (stamp < earliest) return@mapNotNull null
            val name = path.substringAfterLast('/')
            val id = AgentSessionScan.sessionId(name) ?: return@mapNotNull null
            if (id in excluding) null else name to id
        }.maxByOrNull { it.first }?.second
    }

    /** `2026-11-15T04:03:31.123Z` in seconds. */
    internal fun time(text: String): Double? =
        runCatching { java.time.Instant.parse(text).toEpochMilli() / 1000.0 }.getOrNull()
}
