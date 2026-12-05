package app.local1st.muxview.agent

/**
 * `/new` in a running Claude Code: its own way to start over, in the same
 * process and the same Herdr tab. Mirrors `ClaudeNewSession` on iOS.
 *
 * Claude Code 2.1.3xx takes `/new`, `/clear` and `/reset` (one command and its
 * two aliases, with an optional name after it). It ends the conversation,
 * leaves its log on disk, and at once begins a new log in the same project
 * folder, which starts with the command (`<command-name>/clear</command-name>`,
 * whichever alias was typed). Without Herdr's hook, Herdr goes on reporting the
 * old session for the pane.
 */
object ClaudeNewSession {
    val commands = setOf("/new", "/clear", "/reset")

    const val DONE_MARKER = "xf-done"

    /** Whether a message is one of the commands, as Claude Code reads it: the first word, anything after it a name. */
    fun starts(text: String): Boolean {
        val first = text.trim().split(Regex("\\s+")).firstOrNull() ?: return false
        return first in commands
    }

    /**
     * The logs in [logPath]'s folder changed in the last [minutes] that begin
     * with the command: `xf-new <birth> <mtime> <file>` each (birth 0 where the
     * file system does not keep it), after the server's own time.
     */
    fun findCommand(logPath: String, minutes: Int): String {
        val folder = logPath.substringBeforeLast('/', "")
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(folder)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
                $$"""echo "xf-now $(date +%s)"""",
                $$"""for f in $(find . -maxdepth 1 -type f -name '*.jsonl' -mmin -$${maxOf(1, minutes)} 2>/dev/null); do """ +
                    $$"""head -n 12 "$f" | grep -q '<command-name>/clear</command-name>' || continue; """ +
                    $$"""if stat -c %Y . >/dev/null 2>&1; then t=$(stat -c '%W %Y' "$f"); else t=$(stat -f '%B %m' "$f"); fi; """ +
                    $$"""echo "xf-new $t ${f#./}"; done""",
                "echo $DONE_MARKER",
            ),
        )
    }

    /**
     * The session the command started: the newest such log no other agent
     * runs, begun no earlier than the command was sent ([sentSecondsAgo],
     * timed on this device, against the server's clock so the two clocks need
     * not agree). A file system that keeps no birth time falls back to the
     * change time.
     */
    fun parse(output: String, excluding: Set<String>, sentSecondsAgo: Double): String? {
        var serverNow: Long? = null
        var complete = false
        val found = ArrayList<Triple<Long, Long, String>>()
        for (raw in AgentText.lines(output)) {
            val line = raw.trim(' ', '\r')
            when {
                line == DONE_MARKER -> complete = true
                line.startsWith("xf-now ") -> serverNow = line.removePrefix("xf-now ").toLongOrNull()
                line.startsWith("xf-new ") -> {
                    val parts = line.removePrefix("xf-new ").split(' ', limit = 3)
                    val changed = parts.getOrNull(1)?.toLongOrNull()
                    if (parts.size != 3 || changed == null) continue
                    val id = AgentSessionScan.sessionId(parts[2]) ?: continue
                    if (id in excluding) continue
                    val born = parts[0].toLongOrNull()?.takeIf { it > 0 } ?: changed
                    found += Triple(born, changed, id)
                }
            }
        }
        val now = serverNow ?: return null
        if (!complete) return null
        // A little slack for the time the command took to arrive.
        val earliest = now - sentSecondsAgo - 5
        return found.filter { it.first >= earliest }
            .maxWithOrNull(compareBy<Triple<Long, Long, String>> { it.first }.thenBy { it.second })?.third
    }
}
