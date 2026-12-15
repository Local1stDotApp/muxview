package app.local1st.muxview.agent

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
    /**
     * Whether answering [dialog] with [key] (a choice's number) starts a new
     * conversation: "2. Yes, clear context and implement  Start a fresh thread"
     * under Codex's plan. Codex words its choices in English.
     */
    fun startsFresh(dialog: String, key: String): Boolean = codexNewSessionStartsFresh(dialog, key)
}
