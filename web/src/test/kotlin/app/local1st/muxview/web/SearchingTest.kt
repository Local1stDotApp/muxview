package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchingTest {
    private fun session(id: String, vararg files: String) = AgentSession(
        id = id,
        agent = AgentKind.CODEX,
        path = files.last(),
        mtime = 0.0,
        size = 10,
        earlierParts = files.dropLast(1),
    )

    @Test
    fun eachAnswerIsOneLineOfJson() {
        val lines = listOf(
            SessionSearchLines.progress(0, 8),
            // A snippet's own line break stays inside its JSON string.
            SessionSearchLines.progress(3, 8, listOf(mapOf("id" to "a1", "snippet" to "two\nlines"))),
            SessionSearchLines.done(),
            SessionSearchLines.failed("No route to host"),
        )
        for (line in lines) {
            assertTrue(line, line.endsWith("\n"))
            assertEquals(line, 1, line.count { it == '\n' })
        }
        val progress = Json.parse(lines[1])
        assertEquals(3L, progress["searched"]?.long())
        assertEquals(8L, progress["total"]?.long())
        assertEquals("a1", progress["hits"]?.arr()?.single()?.get("id")?.str())
        assertEquals("two\nlines", progress["hits"]?.arr()?.single()?.get("snippet")?.str())
        assertTrue(Json.parse(lines[2])["done"]!!.bool())
        assertEquals("No route to host", Json.parse(lines[3])["error"]?.str())
    }

    @Test
    fun aSessionShowsOnceWithTheWordsOfItsNewestFile() {
        val thread = session("t1", "/logs/t1-older.jsonl", "/logs/t1-newer.jsonl")
        val other = session("s2", "/logs/s2.jsonl")
        val byPath = mapOf("/logs/t1-older.jsonl" to thread, "/logs/t1-newer.jsonl" to thread, "/logs/s2.jsonl" to other)
        val seen = HashSet<String>()
        // The newest file is searched first; a log no session lists is left out.
        val first = SessionSearchLines.hits(
            listOf("/logs/t1-newer.jsonl" to "newer words", "/logs/s2.jsonl" to "other words", "/logs/gone.jsonl" to "lost words"),
            byPath,
            seen,
        )
        assertEquals(listOf("t1" to "newer words", "s2" to "other words"), first.map { it["id"] to it["snippet"] })
        // The thread's older file, in a later batch, adds nothing.
        assertEquals(emptyList<Map<String, Any?>>(), SessionSearchLines.hits(listOf("/logs/t1-older.jsonl" to "older words"), byPath, seen))
    }
}
