package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.ssh.KnownHostsFile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class SessionStreamsTest {
    // Connects only when asked to run something, which these tests never do.
    private val host = Host(
        HostConfig(id = "desk", name = "Desk", address = "127.0.0.1", port = 1, user = "sam", password = "x"),
        KnownHostsFile(Files.createTempDirectory("muxview").resolve("known_hosts").toFile()),
    )
    private val home = AgentHome(AgentKind.CLAUDE, "/home/sam/.claude", binaryInstalled = true)
    private val session = "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"

    @Test
    fun aBrowserThatConnectsAgainTakesUpItsStream() {
        val streams = SessionStreams()
        val (first, firstConnection) = streams.open(host, home, session)
        streams.close(first, firstConnection)
        val (again, connection) = streams.open(host, home, session, resume = first.id)
        assertSame(first, again)
        assertNotEquals(firstConnection, connection)
        // The page shows it again.
        assertEquals(setOf(session), streams.shown("desk", AgentKind.CLAUDE))
    }

    @Test
    fun aStreamIsTakenUpOnlyForItsOwnSession() {
        val streams = SessionStreams()
        val (first, _) = streams.open(host, home, session)
        val (other, _) = streams.open(host, home, "8b2d3f01-4c5e-4a7b-8d2f-3e4a5b6c7d02", resume = first.id)
        assertNotEquals(first.id, other.id)
        val (unknown, _) = streams.open(host, home, session, resume = "no-such-stream")
        assertNotEquals(first.id, unknown.id)
    }

    @Test
    fun anOlderConnectionStopsLookingOnceANewerOneTookTheStream() {
        val streams = SessionStreams()
        val (stream, older) = streams.open(host, home, session)
        val (_, newer) = streams.open(host, home, session, resume = stream.id)
        // Answered before anything is read on the host.
        assertNull(stream.look(older))
        // The older connection closing leaves the stream open for the newer one.
        streams.close(stream, older)
        assertNull(stream.closedAt)
        streams.close(stream, newer)
        assertTrue(stream.closedAt != null)
        assertEquals(emptySet<String>(), streams.shown("desk", AgentKind.CLAUDE))
    }

    @Test
    fun eachChangeToTheOutboxCounts() {
        val (stream, _) = SessionStreams().open(host, home, session)
        val (first, firstRevision) = stream.add("Run the tests", nonce = "a1")
        val (second, secondRevision) = stream.add("Then the docs", nonce = "b2")
        assertEquals(firstRevision + 1, secondRevision)
        assertNotEquals(first, second)
        stream.sent(first)
        stream.unsent(second)
        assertEquals(SessionStream.FAST_LOOK, stream.pause)
    }

    @Test
    fun theQueueShowsOnlyWhatWasNotSentFromThePage() {
        val transcript = SessionTranscript(
            agent = SessionTranscript.Agent.CLAUDE_CODE,
            title = null,
            entries = emptyList(),
            queued = listOf("typed  at\nthe desk", "Run the tests"),
        )
        val outbox = listOf(mapOf("id" to 1, "text" to "Run the   tests", "state" to "queued"))
        assertEquals(listOf("typed  at\nthe desk"), SessionStream.deskQueued(transcript, outbox))
        // A message on its way but not read off the queue yet keeps the queue as it is.
        val sending = listOf(mapOf("id" to 1, "text" to "Run the tests", "state" to "sending"))
        assertEquals(transcript.queued, SessionStream.deskQueued(transcript, sending))
        // The log keeps the start of a long message, cut with an ellipsis.
        val long = transcript.copy(queued = listOf("Please read the whole design doc and…"))
        val typed = listOf(mapOf("id" to 2, "text" to "Please read the whole design doc and tell me what is missing", "state" to "queued"))
        assertEquals(emptyList<String>(), SessionStream.deskQueued(long, typed))
    }

    @Test
    fun theHelloEventNamesItsStream() {
        assertEquals("id: s1\nevent: hello\ndata: {}\n\n", SseEvent("hello", "{}", id = "s1").text)
        assertEquals("event: live\ndata: {}\n\n", SseEvent("live", "{}").text)
    }
}
