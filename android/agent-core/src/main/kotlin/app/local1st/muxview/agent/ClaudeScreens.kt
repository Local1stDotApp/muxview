package app.local1st.muxview.agent

import app.local1st.muxview.ffi.claudeActivityLine
import app.local1st.muxview.ffi.claudeActivityParenthetical
import app.local1st.muxview.ffi.claudeIsSideQuestion

/**
 * Claude Code's own screens for changing a running session, read off its
 * terminal: the permission mode in its footer, the `/model` picker, the
 * `/effort` slider, and the question it may ask before a switch. Mirrors
 * `ClaudeScreens` on iOS.
 *
 * XFiles changes a running session the way a person does at the desk, with
 * Claude Code's own keys: Shift+Tab steps through the permission modes, and
 * the pickers' `s` key applies a model or an effort to this session only.
 * Neither writes a settings file. Enter would save the pick as the default
 * for new sessions, and a digit picks a row the same way; neither is sent.
 *
 * Checked against Claude Code 2.1.325 (2026-11-14).
 */
object ClaudeScreens {
    // ---- Background work ----

    /**
     * What Claude Code runs in the background, as its footer and the list
     * under it show: `· 2 shells ·`, then `⏺ main` and a row per agent
     * (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`).
     */
    data class Background(val shells: Int, val agents: List<Agent>) {
        data class Agent(
            /** The agent's type, as Claude Code names it (`general-purpose`). */
            val name: String,
            /** What it is doing, in its own words; may be empty. */
            val activity: String,
            /** How long it has run (`6s`, `33m 25s`). */
            val elapsed: String?,
        )

        val count: Int get() = shells + agents.size

        companion object {
            val NONE = Background(0, emptyList())
        }
    }

    // ---- Working line ----

    /**
     * The line Claude Code draws over its input box while it works, which
     * its log never holds: `✽ Processing… (25m 7s · ↓ 105.6k tokens ·
     * thinking with xhigh effort)`, and the lines under it down to the box
     * (`⎿ Tip: …`, a notice).
     */
    data class Activity(
        /** `✽ Processing…`. */
        val verb: String,
        /** The time it shows, in seconds; null when it shows none. */
        val elapsed: Int?,
        /** The rest of the parentheses, in its order (`↓ 105.6k tokens`). */
        val details: List<String>,
        /** The lines under it, trimmed. */
        val notes: List<String>,
        /**
         * Codex's way: "1m 05s" and " • " in the parentheses
         * (`• Working (1m 05s • esc to interrupt)`), and words after them.
         */
        val codex: Boolean = false,
        val trailing: String? = null,
        /**
         * What the terminal draws under the call in progress, over the
         * working line: a subagent's latest steps ("+12 more tool uses"), a
         * command's output as it comes. Read off a screen without colours;
         * one with them gives [steps] instead.
         */
        val progress: List<String> = emptyList(),
        /**
         * The steps the terminal draws as under way over the working line,
         * top first, from a screen read with its colours ([activityFromAnsi]).
         */
        val steps: List<Step> = emptyList(),
    ) {
        /** The line as the terminal shows it, [seconds] later than it was read. */
        fun line(seconds: Int = 0): String = claudeActivityLine(toFfi(), seconds)

        /** `(25m 9s · ↓ 105.6k tokens)`, [seconds] later than it was read. */
        fun parenthetical(seconds: Int = 0): String? = claudeActivityParenthetical(toFfi(), seconds)
    }

    // ---- Steps under way ----

    /**
     * A step Claude Code draws as under way over its working line: what a
     * call is doing, and the call under it.
     *
     * ```
     * ● Downloading four screenshots · 6s
     *   ⎿  $ curl -sO https://example.com/a.png (7s)
     *      (ctrl+b to run in background)
     *
     * ✽ Processing… (2m 5s · ↓ 9.2k tokens)
     * ```
     *
     * The screen is the only place sure to have it while the call runs:
     * Claude Code 2.1.333 writes a call to its log when the call ends, with
     * its result, 2.1.334 writes some calls as they start and others later,
     * and 2.1.335 wrote a web-fetch agent and a shell command made together a
     * second or two after both had started. The step stays drawn after its
     * call has ended, its dot still grey, until words or another step follow
     * it. As the Feishu bridge reads it (`claude_screens::Step`).
     */
    data class Step(
        /** The step's own line, as the terminal words it, its line breaks undone. */
        val title: String,
        /** The lines under it, each as the terminal words it, from its `⎿` on. */
        val under: List<String>,
    )

    // ---- Confirmation ----

    /** A question Claude Code asks before it switches ("Switch model? … full history gets re-read"), with its numbered answers. */
    data class Question(val title: String, val message: String, val choices: List<Choice>) {
        data class Choice(
            /** The digit that picks it. */
            val key: String,
            val label: String,
        )
    }

    // ---- Side question ----

    /**
     * Claude Code's `/btw` panel. It takes the input box's place until Esc
     * (or Enter, or Space) closes it: the side questions asked so far, the
     * answer to the one shown, and a footer of keys. Claude Code asks with
     * `skipTranscript`, so none of it reaches the log; the screen is the only
     * place it shows. While it is up, the panel takes every key, and a message
     * typed then is lost: Esc goes first (`AgentRemote.prompt`).
     *
     * Port of the Swift `ClaudeScreens.SideQuestion`; checked against Claude
     * Code 2.1.329 (2026-11-20).
     */
    data class SideQuestion(
        /** The panel as the card shows it: the questions, the answer with the terminal's own line breaks undone, and the footer. */
        val text: String,
        /** The question shown: the last `/btw` line. */
        val question: String,
        /** The answer the panel shows; empty while it is being worked out. */
        val answer: String,
        /** The answer runs on past what the panel shows (`↑/↓ to scroll`). */
        val scrolls: Boolean,
        /** The keys the footer offers, in its order. */
        val keys: List<Key>,
    ) {
        /** [label] reads on the phone, [key] is what Herdr sends ([COPY_KEY] is done on the phone), [action] the footer's words. */
        data class Key(val label: String, val key: String, val action: String)

        companion object {
            /** The phone's copy key: Claude Code's `c` copies to the clipboard of the computer Herdr runs on. */
            const val COPY_KEY = "copy"
        }
    }

    /** `/btw why?`: a message that opens the panel instead of a turn. */
    fun isSideQuestion(text: String): Boolean = claudeIsSideQuestion(text)
}
