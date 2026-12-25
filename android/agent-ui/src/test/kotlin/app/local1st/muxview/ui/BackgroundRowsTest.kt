package app.local1st.muxview.ui

import app.local1st.muxview.agent.AgentConversation.Background
import app.local1st.muxview.agent.AgentConversation.Background.Claude.Agent
import app.local1st.muxview.agent.AgentConversation.Background.Claude.Workflow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BackgroundRowsTest {
    private val strings = mapOf(
        R.string.agent_background_shells to "Shell commands",
        R.string.agent_background_more_agents to "More agents",
        R.string.agent_background_trouble to "Stopped, or something in it failed",
        R.string.agent_finished to "Finished",
        R.string.agent_codex_background_hint to "Send /ps to see them",
    )

    private fun rows(work: Background) =
        backgroundRows(work) { id, count -> strings.getValue(id) + if (count == null) "" else ": $count" }

    private fun claude(
        agents: List<Agent> = emptyList(),
        moreAgents: Int = 0,
        workflows: List<Workflow> = emptyList(),
        shells: Int = 0,
        titles: List<String> = emptyList(),
    ) = Background.Claude(agents, moreAgents, workflows, shells, titles)

    private fun workflow(name: String, state: Workflow.State = Workflow.State.RUNNING, percent: Int = 50, stats: String = "4/8 · 12s") =
        Workflow(name, state, percent, stats)

    @Test
    fun agentsThenThoseOutOfSightThenWorkflowsThenShells() {
        val notes = workflow("release-notes", percent = 80, stats = "8/10 · 49m06s · ↓ 2.2m tokens")
        val rows = rows(
            claude(
                agents = listOf(Agent("general-purpose", "Check the docs", "6s · ↓ 31.2k tokens"), Agent("Explore", "", "4s")),
                moreAgents = 7,
                workflows = listOf(notes),
                shells = 2,
                titles = listOf("Water the beds", "Count the pots"),
            ),
        )
        assertEquals(
            listOf(
                "general-purpose · Check the docs · 6s · ↓ 31.2k tokens",
                "Explore · 4s",
                "More agents: 7",
                "release-notes · 8/10 · 49m06s · ↓ 2.2m tokens",
                "Shell commands: 2 · Water the beds, Count the pots",
            ),
            rows.map { it.text },
        )
        assertEquals(listOf(null, null, null, notes, null), rows.map { it.workflow })
    }

    /** A narrow terminal has no room for them, and a part that says nothing leaves no dot behind. */
    @Test
    fun emptyPartsAreLeftOut() {
        val rows = rows(claude(agents = listOf(Agent("Explore", "", "")), workflows = listOf(workflow("tile-map", stats = "")), shells = 1))
        assertEquals(listOf("Explore", "tile-map", "Shell commands: 1"), rows.map { it.text })
    }

    /** A sighted reader sees it by the colour and the mark. */
    @Test
    fun aWorkflowThatEndedSaysSoToAScreenReader() {
        val rows = rows(
            claude(
                workflows = listOf(
                    workflow("release-notes"),
                    workflow("tile-map", Workflow.State.COMPLETED, 100, "4/4 · 12s"),
                    workflow("recipes", Workflow.State.FAILED, 25, ""),
                ),
            ),
        )
        assertEquals(listOf("release-notes · 4/8 · 12s", "tile-map · 4/4 · 12s", "recipes"), rows.map { it.text })
        assertEquals(
            listOf("release-notes · 4/8 · 12s", "tile-map · Finished · 4/4 · 12s", "recipes · Stopped, or something in it failed"),
            rows.map { it.spoken },
        )
    }

    /** So its bar goes on from where it was, whatever comes or goes above it. */
    @Test
    fun aWorkflowKeepsItsKeyWhileTheRestChanges() {
        fun keys(work: Background) = rows(work).filter { it.workflow != null }.map { it.key }
        val before = keys(claude(agents = listOf(Agent("Explore", "", "4s")), workflows = listOf(workflow("tile-map"), workflow("recipes"))))
        val after = keys(claude(workflows = listOf(workflow("recipes", Workflow.State.COMPLETED, 100, "8/8 · 20s")), shells = 1))
        assertEquals(before[1], after.single())
        // Two runs of the same script, as Claude Code lists them.
        val twice = rows(claude(workflows = listOf(workflow("tile-map"), workflow("tile-map")))).map { it.key }
        assertNotEquals(twice[0], twice[1])
    }

    @Test
    fun codexsTerminalsStayAsTheyWere() {
        assertEquals(listOf("Shell commands: 2", "Send /ps to see them"), rows(Background.Codex(2, null)).map { it.text })
        val named = rows(Background.Codex(2, listOf("water", "count"))).single()
        assertEquals("Shell commands: 2 · water, count", named.text)
        assertNull(named.workflow)
    }
}
