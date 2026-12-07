package app.local1st.muxview.web

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class ViewsTest {
    private val entries = listOf(
        Entry(Kind.User, "Why does the map stutter?"),
        Entry(Kind.Thinking, "The tiles load on the main thread."),
        Entry(Kind.Tool("Bash"), "git status"),
        Entry(Kind.ToolResult(failed = false), "nothing to commit"),
        Entry(Kind.Tool("Read"), "MapView.kt"),
        Entry(Kind.ToolResult(failed = true), "File does not exist."),
        Entry(Kind.Assistant, "**Found it.** See [the docs](https://example.com) and `loadTiles`.", reply = Entry.Reply(1_000L, "claude-opus-5-5")),
        Entry(Kind.Turn(2_000L), "Cogitated for 12s"),
    )

    @Test
    fun aRunOfToolCallsIsOneRowWithClaudeCodesSummary() {
        val items = Views.items(entries)
        assertEquals(listOf("user", "thinking", "tools", "assistant", "turn"), items.map { it["t"] })
        val tools = items[2]
        assertEquals("Bash · Read", tools["summary"])
        assertEquals(1, tools["failed"])
        @Suppress("UNCHECKED_CAST")
        val steps = tools["steps"] as List<Map<String, Any?>>
        assertEquals(listOf("call", "result", "call", "result"), steps.map { it["t"] })
        // Every step keeps its whole text: nothing is cut on the way.
        assertEquals("File does not exist.", steps[3]["text"])
        assertEquals(true, steps[3]["failed"])
        assertNull(steps[1]["failed"])
    }

    @Test
    fun oneCallIsSummedUpWithWhatItRan() {
        val items = Views.items(listOf(Entry(Kind.Tool("Bash"), "git status"), Entry(Kind.ToolResult(false), "clean")))
        assertEquals("Bash  git status", items.single()["summary"])
    }

    @Test
    fun anAnswerIsSentAsMarkdownBlocksWithItsTimeAndModel() {
        val answer = Views.items(entries)[3]
        assertEquals(1_000L, answer["at"])
        // Named as the header names it.
        assertEquals("Opus 5.5", answer["model"])
        @Suppress("UNCHECKED_CAST")
        val runs = (answer["blocks"] as List<Map<String, Any?>>).single()["runs"] as List<Map<String, Any?>>
        assertEquals(mapOf("text" to "Found it.", "s" to true), runs[0])
        assertEquals(mapOf("text" to "the docs", "href" to "https://example.com"), runs[2])
        assertEquals(mapOf("text" to "loadTiles", "c" to true), runs[4])
    }

    @Test
    fun onlyWebAndMailLinksCanBeOpened() {
        val runs = Views.runs("[run me](javascript:alert(1)) and [mail](mailto:sam@example.com)")
        assertFalse(runs.any { it["href"] == "javascript:alert(1)" })
        assertEquals("mailto:sam@example.com", runs.last()["href"])
    }

    @Test
    fun theTurnLineKeepsWhenTheTurnEnded() {
        assertEquals(mapOf("t" to "turn", "at" to 2_000L, "text" to "Cogitated for 12s"), Views.items(entries).last())
    }

    @Test
    fun theRunIsNamedTheWayXFilesAppsNameIt() {
        fun label(run: SessionTranscript.Run) =
            Views.run(SessionTranscript(SessionTranscript.Agent.CLAUDE_CODE, null, emptyList(), run))["label"]
        assertEquals("Opus 5.5 · Effort: High · Manual", label(SessionTranscript.Run("claude-opus-5-5", "high", "default")))
        assertEquals("gpt-5-codex · Plan", label(SessionTranscript.Run("gpt-5-codex", null, "plan")))
        assertNull(label(SessionTranscript.Run()))
    }

    @Test
    fun rowsAfterTheFirstChangeAreSentAgain() {
        assertEquals(2, ItemDiff.firstChange(listOf("a", "b", "c"), listOf("a", "b", "c2", "d")))
        assertEquals(3, ItemDiff.firstChange(listOf("a", "b", "c"), listOf("a", "b", "c", "d")))
        assertEquals(0, ItemDiff.firstChange(emptyList(), listOf("a")))
        assertEquals(1, ItemDiff.firstChange(listOf("a", "b"), listOf("a")))
    }

    /** Codex's commands show where they were sent, in order, even two in a row. */
    @Test
    fun commandOutputsGoWhereTheyWereSent() {
        val log = listOf(Entry(Kind.User, "Plant the beans"), Entry(Kind.Assistant, "Planted."), Entry(Kind.User, "Water them"))
        val outputs = listOf(
            Views.CommandOutput(2, "/status", "Model: lantern-2"),
            Views.CommandOutput(2, "/ps", "Background terminals"),
            Views.CommandOutput(9, "/pwd", "~/garden"),
        )
        val shown = Views.withCommandOutputs(log, outputs)
        assertEquals(
            listOf("Plant the beans", "Planted.", "/status", "Model: lantern-2", "/ps", "Background terminals", "Water them", "/pwd", "~/garden"),
            shown.map { it.text },
        )
        assertEquals(Kind.User, shown[2].kind)
        assertEquals(Kind.Note, shown[3].kind)
        assertEquals(listOf("user", "assistant", "user", "note", "user", "note", "user", "user", "note"), Views.items(shown).map { it["t"] })
        assertEquals(log, Views.withCommandOutputs(log, emptyList()))
    }
}
