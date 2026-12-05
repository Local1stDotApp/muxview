package app.local1st.muxview.agent

import java.util.UUID

/**
 * Images and files the person adds to a message. The agent runs on the server
 * and cannot see the phone's clipboard, so each file is uploaded to the
 * server's `/tmp` (`xfiles-<token>-<name>`, 0600, as the iOS terminal's paste
 * does) and the message names it. Claude Code takes an `@/path` mention as the
 * file itself, an image included, without asking to read outside the project;
 * Codex is given the path. Mirrors `AgentAttachments` on iOS.
 */
object AgentAttachments {
    const val DIRECTORY = "/tmp"

    /** `/tmp` is shared; what was on the phone must not be world-readable. */
    const val FILE_MODE = 0b110_000_000 // 0600

    /** Each file is read into memory before it uploads. */
    const val MAX_BYTES = 32 * 1024 * 1024

    /** A name with no blanks or separators, so the mention ends where the path does. */
    fun remoteName(preferred: String): String {
        val last = preferred.substringAfterLast('/')
        val cleaned = last.replace('\u0000', '_').replace(':', '-')
            .split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString("_")
        return if (cleaned.isEmpty() || cleaned == "." || cleaned == "..") "paste" else cleaned.take(180)
    }

    fun token(): String = UUID.randomUUID().toString().replace("-", "")

    /** Where each file goes: unique without listing the folder. */
    fun plan(directory: String, names: List<String>, token: String = token()): List<String> {
        val base = directory.trimEnd('/').ifEmpty { "" }
        return names.mapIndexed { index, name ->
            val stem = remoteName(name)
            val unique = if (names.count { remoteName(it) == stem } > 1) "$index-$stem" else stem
            "$base/xfiles-$token-$unique"
        }
    }

    /** What goes into the message for a file at [path]. */
    fun reference(path: String, kind: AgentKind): String {
        val blank = path.any { it.isWhitespace() }
        return when (kind) {
            AgentKind.CLAUDE -> if (blank) "@\"$path\"" else "@$path"
            // The others take a path in the message as one; the model reads it.
            AgentKind.CODEX, AgentKind.GROK, AgentKind.AGY -> if (blank) "\"$path\"" else path
        }
    }

    /** [reference] placed between `start` and `end` of [text], set apart from the words around it. */
    fun inserting(reference: String, text: String, start: Int = text.length, end: Int = start): Pair<String, Int> {
        val from = start.coerceIn(0, text.length)
        val to = end.coerceIn(from, text.length)
        val before = text.substring(0, from)
        val after = text.substring(to)
        val lead = if (before.isEmpty() || before.last().isWhitespace()) "" else " "
        val trail = if (after.firstOrNull()?.isWhitespace() == true) "" else " "
        val inserted = lead + reference + trail
        return (before + inserted + after) to (before.length + inserted.length)
    }
}
