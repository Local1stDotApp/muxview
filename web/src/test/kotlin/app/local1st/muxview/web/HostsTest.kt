package app.local1st.muxview.web

import app.local1st.muxview.ssh.KnownHostsFile
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.file.Files

class HostsTest {
    // Connects only when asked to run something, which these tests never do.
    private val host = Host(
        HostConfig(id = "desk", name = "Desk", address = "127.0.0.1", port = 1, user = "sam", password = "x"),
        KnownHostsFile(Files.createTempDirectory("muxview").resolve("known_hosts").toFile()),
    )
    private val session = "019a7c20-1f2e-7d3c-8b4a-5e6f7a8b9c01"

    private fun codex(pane: String, sessionId: String? = null) =
        HerdrAgent(paneId = pane, agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = sessionId, session = "@hc")

    @Test
    fun anAgentHerdrNamesASessionForRunsIt() {
        val agent = codex("t1", sessionId = session.uppercase())
        assertEquals(agent, host.bySession(AgentKind.CODEX, listOf(agent))[session])
    }

    @Test
    fun aTerminalOpenedHereRunsItsSessionWhileHerdrNamesNone() {
        val started = codex("t2")
        assertNull(host.bySession(AgentKind.CODEX, listOf(started))[session])
        host.opened(AgentKind.CODEX, session, started)
        assertEquals(started, host.bySession(AgentKind.CODEX, listOf(started))[session])
        // Another kind's sessions are not this terminal's.
        assertNull(host.bySession(AgentKind.CLAUDE, listOf(started))[session])
        // Once Herdr names another session for it, that one is what it runs.
        val moved = codex("t2", sessionId = "11111111-2222-3333-4444-555555555555")
        assertNull(host.bySession(AgentKind.CODEX, listOf(moved))[session])
    }

    @Test
    fun aClosedTerminalIsForgotten() {
        val started = codex("t3")
        host.opened(AgentKind.CODEX, session, started)
        assertEquals(emptyMap<String, HerdrAgent>(), host.bySession(AgentKind.CODEX, emptyList()))
        // A new terminal that happens to get the same id later is not taken for it.
        assertNull(host.bySession(AgentKind.CODEX, listOf(codex("t3")))[session])
    }
}
