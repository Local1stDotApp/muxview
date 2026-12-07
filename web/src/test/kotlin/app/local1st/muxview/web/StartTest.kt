package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.ssh.KnownHostsFile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class StartTest {
    @Test
    fun claudeCodeOffersItsModesModelsAndEfforts() {
        val choices = Views.startChoices(AgentKind.CLAUDE, codex = null)
        assertEquals(AgentStartOptions.MODES, choices["modes"])
        @Suppress("UNCHECKED_CAST")
        val models = choices["models"] as List<Map<String, Any?>>
        assertEquals(AgentStartOptions.MODELS, models.map { it["id"] })
        // The page names Claude Code's models itself.
        assertNull(models.first()["title"])
        @Suppress("UNCHECKED_CAST")
        val efforts = choices["efforts"] as Map<String, List<String>>
        assertEquals(AgentStartOptions.EFFORTS, efforts[""])
    }

    @Test
    fun codexWithoutItsListOffersNoModelAndItsOwnEfforts() {
        val choices = Views.startChoices(AgentKind.CODEX, codex = null)
        assertEquals(AgentStartOptions.CODEX_MODES, choices["modes"])
        assertEquals(emptyList<Any>(), choices["models"])
        @Suppress("UNCHECKED_CAST")
        assertEquals(AgentStartOptions.CODEX_EFFORTS, (choices["efforts"] as Map<String, List<String>>)[""])
    }

    @Test
    fun aTerminalStartedHereIsNamedByItsAgentId() {
        assertEquals("default/w1:p6", terminalId("agent:default/w1:p6"))
        assertNull(terminalId("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"))
        assertNull(terminalId("agent:"))
    }

    @Test
    fun aStreamForATerminalHasNoSessionUntilItsLogIsFound() {
        val host = Host(
            HostConfig(id = "desk", name = "Desk", address = "127.0.0.1", port = 1, user = "sam", password = "x"),
            KnownHostsFile(Files.createTempDirectory("muxview").resolve("known_hosts").toFile()),
        )
        val home = AgentHome(AgentKind.CODEX, "/home/sam/.codex", binaryInstalled = true)
        val (stream, _) = SessionStreams().open(host, home, "agent:default/w1:p6")
        assertNull(stream.sessionId)
        assertTrue(stream.shows("desk", AgentKind.CODEX, "agent:default/w1:p6"))
        // Not a session the page lists yet.
        assertEquals(emptySet<String>(), SessionStreams().also { it.open(host, home, "agent:default/w1:p6") }.shown("desk", AgentKind.CODEX))
    }
}
