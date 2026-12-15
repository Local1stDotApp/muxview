package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexNewSessionStarts
import app.local1st.muxview.ffi.codexNewSessionStartsFresh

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

    /** Whether a message is one of the commands: its first word. */
    fun starts(text: String): Boolean = codexNewSessionStarts(text)

    /**
     * Whether answering [dialog] with [key] (a choice's number) starts a new
     * conversation: "2. Yes, clear context and implement  Start a fresh thread"
     * under Codex's plan. Codex words its choices in English.
     */
    fun startsFresh(dialog: String, key: String): Boolean = codexNewSessionStartsFresh(dialog, key)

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

    /** `2026-11-15T04:03:31.123Z` in seconds. */
    internal fun time(text: String): Double? =
        runCatching { java.time.Instant.parse(text).toEpochMilli() / 1000.0 }.getOrNull()
}
