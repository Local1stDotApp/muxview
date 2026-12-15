package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.ffi.transcriptOneLine
import app.local1st.muxview.ffi.transcriptParse
import app.local1st.muxview.ffi.transcriptStepHeadings

/**
 * A coding agent's session log (Claude Code, Codex) read as a conversation.
 * These are JSON Lines files, often tens of megabytes, where most bytes are
 * bookkeeping; only the turns are kept, with tool output cut short.
 *
 * Kotlin port of `apple/Sources/MuxviewCore/Transcript/SessionTranscript.swift`; keep the
 * two in step.
 */
data class SessionTranscript(
    val agent: Agent,
    val title: String?,
    val entries: List<Entry>,
    /** What the log says about the run itself, as of its last line. */
    val run: Run = Run(),
    /**
     * Messages sent while the agent was busy that it holds for later, oldest
     * first. Claude Code logs them as they arrive and writes them into the
     * conversation once it reads them.
     */
    val queued: List<String> = emptyList(),
    /**
     * The person's messages Claude Code took back so far (stopped before an
     * answer, or rewound), which are no longer in [entries]. A message that
     * replaces one sits where the taken-back one was.
     */
    val takenBackMessages: Int = 0,
    /**
     * Background work started and not yet reported back, oldest first. The
     * log cannot tell a task that died with an earlier process from one that
     * runs; Claude Code's screen can (`ClaudeScreens.background`).
     */
    val background: List<BackgroundTask> = emptyList(),
    /**
     * The calls the log holds without their result, by id: under way, or cut
     * off with the process that made them. Claude Code writes most calls when
     * they end, with their result (2.1.333), and some as they start
     * (2.1.334). They tell a run of steps still going from one that is done.
     */
    val openCalls: Set<String> = emptySet(),
) {
    enum class Agent {
        CLAUDE_CODE,
        CODEX,
        GROK,
        ANTIGRAVITY,
        ;

        /**
         * Its screen heads each tool call on a line of its own (Codex's "• Ran git status", Grok
         * Build's "◈ Ran …", the Antigravity CLI's "● Ran (ls -la)"), where Claude Code folds a run
         * into one line.
         */
        val headsEachStep: Boolean get() = this != CLAUDE_CODE

        /** The app's kind of agent that writes such logs. */
        val kind: AgentKind
            get() = when (this) {
                CLAUDE_CODE -> AgentKind.CLAUDE
                CODEX -> AgentKind.CODEX
                GROK -> AgentKind.GROK
                ANTIGRAVITY -> AgentKind.AGY
            }

        companion object {
            fun of(kind: AgentKind): Agent = when (kind) {
                AgentKind.CLAUDE -> CLAUDE_CODE
                AgentKind.CODEX -> CODEX
                AgentKind.GROK -> GROK
                AgentKind.AGY -> ANTIGRAVITY
            }
        }
    }

    /** Work Claude Code started in the background (a shell command, an agent) that has not reported back yet. */
    data class BackgroundTask(
        val id: String,
        val kind: Kind,
        /** The call's own description ("Run the full test suite"); may be empty. */
        val title: String,
    ) {
        enum class Kind { SHELL, AGENT }
    }

    data class Run(
        /** The model of the latest answer, as the API names it (`claude-opus-5-5`). */
        val model: String? = null,
        /** The effort the latest answer ran at (`low` … `max`). */
        val effort: String? = null,
        /** Claude Code's permission mode (`default`, `bypassPermissions`…). */
        val permissionMode: String? = null,
        /** When the latest message was typed, in ms since 1970: the start of the turn in progress. */
        val promptAtMillis: Long? = null,
    )

    data class Entry(
        val kind: Kind,
        val text: String,
        /**
         * When an answer was given and by which model, as Claude Code's
         * detailed view (ctrl+o) heads each one ("06:00 PM claude-opus-5-5").
         * Not part of what the entry is: equality ignores it.
         */
        val reply: Reply? = null,
        /**
         * The mark the terminal puts before a note, where it sets it in the
         * conversation: "⎿" under the line before, "●", "◯", "›", "※",
         * Codex's "■", "•", "⚠". Equality ignores it too.
         */
        val mark: String? = null,
        /**
         * The id the log gives a call (a tool entry), which its result names:
         * what tells a call still under way from one that has come back
         * ([SessionTranscript.openCalls]). Equality ignores it too.
         */
        val call: String? = null,
    ) {
        data class Reply(val atMillis: Long?, val model: String?)

        override fun equals(other: Any?): Boolean = other is Entry && other.kind == kind && other.text == text

        override fun hashCode(): Int = 31 * kind.hashCode() + text.hashCode()

        sealed interface Kind {
            data object User : Kind
            data object Assistant : Kind

            /**
             * What the agent thought on the way, as its log keeps it: Claude
             * Code's thinking, Codex's reasoning summary. The desktop shows
             * it, so the session screen does too.
             */
            data object Thinking : Kind

            /** A tool call; the text is the argument worth showing (a command, a path). */
            data class Tool(val name: String) : Kind
            data class ToolResult(val failed: Boolean) : Kind

            /** What a command typed in the session printed ("Fast mode OFF"). */
            data object Note : Kind

            /**
             * The conversation above was compacted; the text is the summary
             * that replaced it, and [automatic] says no one asked for it.
             */
            data class Compacted(val automatic: Boolean) : Kind

            /**
             * The line Claude Code prints as a turn ends, "✻ Cogitated for
             * 1m 2s · done 6:05 PM": the text is its words before the dot,
             * [atMillis] when the turn ended (the screen writes the clock time).
             */
            data class Turn(val atMillis: Long?) : Kind
        }
    }

    companion object {
        /** A whole session log's conversation; null when [text] holds none. */
        fun parse(text: String): SessionTranscript? = transcriptParse(text)?.toTranscript()

        /**
         * Each call in a run on a line of its own, as Codex heads its steps
         * ("Ran  git status", "Explored  Read README.md"), cut to one line.
         */
        fun stepHeadings(run: List<Entry>): List<String> = transcriptStepHeadings(run.toFfi())

        /** The text on one line, as the screens head a call with it. */
        fun oneLine(text: String): String = transcriptOneLine(text)
    }
}
