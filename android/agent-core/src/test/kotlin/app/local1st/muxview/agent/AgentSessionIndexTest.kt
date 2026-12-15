package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the app makes of the sessions and agents the core hands it. */
class AgentSessionIndexTest {
    private fun session(id: String, title: String? = null, cwd: String? = null, project: String? = null) = AgentSession(
        id = id, agent = AgentKind.CLAUDE, path = "/h/.claude/projects/$project/$id.jsonl", mtime = 0.0, size = 1,
        title = title, cwd = cwd, projectKey = "/h/.claude/projects/$project", projectName = project,
    )

    @Test
    fun projectsTakeTheirNameFromTheLogThatNamesTheFolder() {
        val projects = AgentSessionScan.projects(
            listOf(
                session("c", project = "-home-dev-code-xfiles"),
                session("b", project = "-home-dev-notes"),
                session("a", project = "-home-dev-code-xfiles", cwd = "/home/dev/code/xfiles").copy(projectName = "xfiles"),
                session("z"),
            ),
        )
        assertEquals(listOf("xfiles", "-home-dev-notes"), projects.map { it.name })
        assertEquals(listOf("c", "a"), projects[0].sessions.map { it.id })
        assertEquals("/home/dev/code/xfiles", projects[0].cwd)
        assertNull(projects[1].cwd)
    }

    @Test
    fun liveMatchByIdThenByFolderAndTitle() {
        val sessions = listOf(
            session("f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", title = "Hello", cwd = "/home/dev/a"),
            session("956f13c0-6812-4ca1-92d3-7f6c2bbeb235", title = "Release notes", cwd = "/home/dev/b"),
        )
        val agents = listOf(
            HerdrAgent(paneId = "w1:p1", agent = "claude", status = HerdrAgentStatus.WORKING, sessionId = "F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c"),
            HerdrAgent(paneId = "w1:p2", agent = "claude", status = HerdrAgentStatus.BLOCKED, cwd = "/home/dev/b", title = "Release notes"),
            HerdrAgent(paneId = "w1:p3", agent = "claude", status = HerdrAgentStatus.IDLE, cwd = "/home/dev/b", title = "Claude Code"),
            HerdrAgent(paneId = "w1:p4", agent = "codex", status = HerdrAgentStatus.WORKING, sessionId = "zzz"),
        )
        val result = AgentLiveMatch.match(sessions, agents, AgentKind.CLAUDE)
        assertEquals("w1:p1", result.bySession["f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"]?.paneId)
        assertEquals("w1:p2", result.bySession["956f13c0-6812-4ca1-92d3-7f6c2bbeb235"]?.paneId)
        assertEquals("A bare folder match is a guess, so it stays unmatched", listOf("w1:p3"), result.unmatched.map { it.paneId })
        assertEquals(
            mapOf(AgentKind.CLAUDE to AgentLiveSummary(waiting = 1, working = 1), AgentKind.CODEX to AgentLiveSummary(working = 1)),
            AgentLiveSummary.byKind(agents),
        )
        assertEquals(listOf(null, "Release notes", null, null), agents.map { it.sessionTitle })
    }
}
