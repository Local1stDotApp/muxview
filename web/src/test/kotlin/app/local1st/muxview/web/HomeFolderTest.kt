package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import org.junit.Assert.assertEquals
import org.junit.Test

class HomeFolderTest {
    private fun home(kind: AgentKind, path: String) = AgentHome(kind, path, binaryInstalled = true)

    @Test
    fun theHomeFolderHoldsTheAgentsFolder() {
        assertEquals("/home/dev", Views.homeFolder(home(AgentKind.CLAUDE, "/home/dev/.claude")))
        assertEquals("/home/dev", Views.homeFolder(home(AgentKind.CODEX, "/home/dev/.codex")))
        // Two folders down: the folder above it is ~/.gemini, not home.
        assertEquals("/home/dev", Views.homeFolder(home(AgentKind.AGY, "/home/dev/.gemini/antigravity-cli")))
        assertEquals("/", Views.homeFolder(home(AgentKind.CLAUDE, "/.claude")))
    }

    @Test
    fun aFolderElsewhereGivesTheOneAboveIt() {
        assertEquals("/srv/agents", Views.homeFolder(home(AgentKind.CLAUDE, "/srv/agents/claude-home")))
    }
}
