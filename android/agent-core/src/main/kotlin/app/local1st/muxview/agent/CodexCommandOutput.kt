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
    /**
     * A slash command for Codex itself, typed on one line (`/status`, `/mcp
     * verbose`). `/new`, `/clear` and `/fork` start another conversation, which
     * XFiles follows instead.
     */
    fun isCommand(text: String): Boolean = codexOutputIsCommand(text)
}
