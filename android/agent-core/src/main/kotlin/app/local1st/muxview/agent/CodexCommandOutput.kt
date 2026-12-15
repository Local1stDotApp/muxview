package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexOutputIsCommand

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
    fun isCommand(text: String): Boolean = codexOutputIsCommand(text)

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

}
