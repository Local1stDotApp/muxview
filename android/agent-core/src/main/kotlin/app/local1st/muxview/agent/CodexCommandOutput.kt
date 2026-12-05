package app.local1st.muxview.agent

/**
 * What a slash command sent to Codex printed. Codex CLI (0.169) handles
 * `/status`, `/ps`, `/mcp`, `/diff` and the like itself and writes nothing of
 * them to its log, so XFiles reads them off Codex's screen, the way the person
 * would read them at the desk. Mirrors `CodexCommandOutput` on iOS.
 *
 * - Most print a block into the conversation over the input box (`/ps`:
 *   "Background terminals" and a line per command). What is new since the read
 *   before the command is the output.
 * - `/diff` opens a full-screen view: a spaced title (`/ D I F F / / …`), the
 *   text, a rule ending in how far down it is (`── 31% ─`), and its keys
 *   (`↑/↓ to scroll · pgup/pgdn to page · home/end to jump`, `q close`).
 *
 * Commands that open a picker (`/model`) are left to the screen's own handling,
 * and ones that start a turn (`/review`) to the log.
 */
object CodexCommandOutput {
    /** Output past this is cut: a phone screen of a huge diff helps no one. */
    const val LINE_LIMIT = 2000

    /**
     * A slash command for Codex itself, typed on one line (`/status`, `/mcp
     * verbose`). `/new`, `/clear` and `/fork` start another conversation, which
     * XFiles follows instead.
     */
    fun isCommand(text: String): Boolean {
        val trimmed = text.trim()
        if (!trimmed.startsWith("/") || trimmed.contains('\n')) return false
        val word = trimmed.drop(1).takeWhile { !it.isWhitespace() }
        val first = word.firstOrNull() ?: return false
        if (!(first in 'a'..'z' || first in 'A'..'Z')) return false
        if (!word.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' || it == '_' }) return false
        return !CodexNewSession.starts(trimmed)
    }

    /**
     * What came into the conversation between two reads of it
     * ([CodexScreens.conversation]), without the command's own echo. The
     * conversation only grows at its end, while a read of its last lines starts
     * further down each time: [after] is [before] less some lines at the top,
     * plus what is new. Null when the reads do not line up that way or nothing
     * is new.
     */
    fun printed(before: List<String>, after: List<String>, command: String): String? {
        newLinesStart(before, after)?.let { return cleaned(after.subList(it, after.size), command) }
        // The end of the conversation changed too (a line Codex redrew): what
        // follows the command's echo, where Codex writes one.
        val typed = command.trim()
        val echo = after.indexOfLast { it.trim() == typed }
        if (echo < 0) return null
        return cleaned(after.subList(echo + 1, after.size), command)
    }

    internal fun newLinesStart(before: List<String>, after: List<String>): Int? {
        // Blank lines at the end of `before` may fill up later; compare without them.
        var end = before.size
        while (end > 0 && before[end - 1].isEmpty()) end--
        if (end == 0) return null
        val old = before.subList(0, end)
        for (dropped in old.indices) {
            val kept = old.subList(dropped, old.size)
            if (kept.size > after.size) continue
            if (after.subList(0, kept.size) == kept) return kept.size
        }
        return null
    }

    /** The lines as the output to show: no blank lines around it, no echo of the command, no indent they all share. */
    internal fun cleaned(raw: List<String>, command: String): String? {
        var lines = raw
        fun trimBlanks() {
            lines = lines.dropWhile { it.isBlank() }.dropLastWhile { it.isBlank() }
        }
        trimBlanks()
        val typed = command.trim()
        val first = lines.firstOrNull()?.trim()
        if (first != null && (first == typed || first == "› $typed")) {
            lines = lines.drop(1)
            trimBlanks()
        }
        if (lines.isEmpty()) return null
        val indent = lines.filter { it.isNotBlank() }.minOfOrNull { line -> line.takeWhile { it == ' ' }.length } ?: 0
        var out = lines.map { line -> line.drop(minOf(indent, line.takeWhile { it == ' ' }.length)) }
        if (out.size > LINE_LIMIT) out = out.take(LINE_LIMIT) + "…"
        return out.joinToString("\n")
    }

    /** The commands `/ps` lists ("Background terminals", then `• sleep 240` per command); empty when none run, null for other output. */
    fun backgroundCommands(output: String): List<String>? {
        val lines = output.split("\n").map { it.trim() }
        if (lines.firstOrNull() != "Background terminals") return null
        return lines.drop(1).mapNotNull { line ->
            if (!line.startsWith("• ")) return@mapNotNull null
            line.drop(2).takeUnless { it.startsWith("No background terminals") }
        }
    }

    // ---- Full-screen views ----

    /** One screen of a full-screen view such as `/diff`'s. */
    data class Page(
        /** "DIFF", from the spaced title. */
        val title: String,
        /** The text lines on screen, without the `~` under its end. */
        val lines: List<String>,
        /** How far down the view is; 100 at its end. */
        val percent: Int,
    )

    /** The full-screen view on screen; null when there is none. */
    fun page(screen: String): Page? {
        val lines = screen.split("\n").map { it.replace("\r", "").trimEnd(' ') }
        val last = lines.indexOfLast { it.isNotEmpty() }
        if (last < 2 || lines[last].trim() != "q close" || !lines[last - 1].contains("to scroll")) return null
        val rule = last - 2
        val percent = percent(lines[rule]) ?: return null
        val top = lines.subList(0, rule).indexOfFirst(::isSpacedTitle)
        if (top < 0) return null
        val body = lines.subList(top + 1, rule).toMutableList()
        while (body.isNotEmpty() && (body.last() == "~" || body.last().isEmpty())) body.removeAt(body.size - 1)
        val title = lines[top].split("/").map { it.replace(" ", "") }.firstOrNull { it.isNotEmpty() }.orEmpty()
        return Page(title, body, percent)
    }

    /** `/ D I F F / / / …` */
    private fun isSpacedTitle(line: String): Boolean {
        if (!line.startsWith("/ ")) return false
        val word = line.split("/").map { it.trim() }.firstOrNull { it.isNotEmpty() } ?: return false
        return word.split(" ").all { it.length == 1 }
    }

    /** `──── 31% ─` → 31. */
    private fun percent(line: String): Int? {
        if (!line.startsWith("─") || !line.endsWith("─")) return null
        val sign = line.lastIndexOf('%')
        if (sign < 0) return null
        return line.substring(0, sign).takeLastWhile { it.isDigit() }.toIntOrNull()
    }

    /** The pages read so far with the next one after them: a page scrolled down by fewer lines than it shows starts with lines already read. */
    fun appending(page: List<String>, read: List<String>): List<String> {
        val most = minOf(read.size, page.size)
        for (overlap in most downTo 1) {
            if (read.takeLast(overlap) == page.take(overlap)) return read + page.drop(overlap)
        }
        return read + page
    }

    /** The text of a whole view, as read page by page. */
    fun viewText(lines: List<String>): String? = cleaned(lines, "")
}
