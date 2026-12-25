package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Claude Code's Ultracode among the start options: a switch beside the effort, which no other agent has. */
class AgentStartOptionsTest {
    private val session = "5d0c9a11-7e2b-4c3d-9f10-a1b2c3d4e5f6"

    @Test
    fun ultracodeGoesOnTheCommandLineBesideTheEffort() {
        val options = AgentStartOptions(mode = AgentStartOptions.BYPASS_MODE, effort = "max", ultracode = true)
        assertEquals(
            listOf("--dangerously-skip-permissions", "--effort", "max", "--settings", """{"ultracode":true}""", "--resume", session),
            HerdrCLI.agentArguments(AgentKind.CLAUDE, session, options),
        )
        assertEquals(
            listOf("--settings", """{"ultracode":true}""", "--resume", session),
            HerdrCLI.agentArguments(AgentKind.CLAUDE, session, AgentStartOptions(ultracode = true)),
        )
    }

    @Test
    fun ultracodeAloneIsAChoice() {
        assertFalse(AgentStartOptions(ultracode = true).isEmpty(AgentKind.CLAUDE))
        assertTrue(AgentStartOptions().isEmpty(AgentKind.CLAUDE))
    }

    @Test
    fun onlyClaudeCodeKnowsIt() {
        val options = AgentStartOptions(ultracode = true)
        assertEquals(options, options.known(AgentKind.CLAUDE))
        for (kind in AgentKind.entries - AgentKind.CLAUDE) {
            assertFalse("$kind", options.known(kind).ultracode)
            assertTrue("$kind", options.isEmpty(kind))
        }
    }
}
