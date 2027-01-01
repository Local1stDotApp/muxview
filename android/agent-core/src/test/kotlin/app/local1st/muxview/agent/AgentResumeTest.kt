package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Which messages open the folder's sessions in the app instead of going to the agent. */
class AgentResumeTest {
    private val id = "0a1b2c3d-1111-4222-8333-444455556666"

    @Test
    fun theCommandAsksForTheSessions() {
        for (kind in AgentKind.entries) {
            assertEquals(AgentResumeAsked(null, ""), AgentResume.asked(" /resume ", kind))
            assertEquals(AgentResumeAsked(null, "water the squash"), AgentResume.asked("/resume  water the squash", kind))
            assertEquals(AgentResumeAsked(id, ""), AgentResume.asked("/resume ${id.uppercase()}", kind))
        }
    }

    @Test
    fun continueIsClaudeCodesAlias() {
        assertEquals(AgentResumeAsked(null, ""), AgentResume.asked("/continue", AgentKind.CLAUDE))
        assertNull(AgentResume.asked("/continue", AgentKind.CODEX))
    }

    @Test
    fun anyOtherMessageGoesToTheAgent() {
        assertNull(AgentResume.asked("/resumes", AgentKind.CLAUDE))
        assertNull(AgentResume.asked("please /resume", AgentKind.CLAUDE))
        assertNull(AgentResume.asked("/resume\nand more", AgentKind.CLAUDE))
    }
}
