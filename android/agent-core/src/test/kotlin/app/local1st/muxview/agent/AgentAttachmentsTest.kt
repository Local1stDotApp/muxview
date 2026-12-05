package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class AgentAttachmentsTest {
    @Test
    fun claudeGetsAMentionAndCodexThePath() {
        assertEquals("@/tmp/xfiles-ab-a.jpg", AgentAttachments.reference("/tmp/xfiles-ab-a.jpg", AgentKind.CLAUDE))
        assertEquals("/tmp/xfiles-ab-a.jpg", AgentAttachments.reference("/tmp/xfiles-ab-a.jpg", AgentKind.CODEX))
        assertEquals("@\"/home/a b/x.jpg\"", AgentAttachments.reference("/home/a b/x.jpg", AgentKind.CLAUDE))
    }

    @Test
    fun remoteNamesHaveNoBlanks() {
        assertEquals("Screen_Shot_2026.png", AgentAttachments.remoteName("Screen Shot 2026.png"))
        assertEquals("a_b.pdf", AgentAttachments.remoteName("dir/a\tb.pdf"))
        assertEquals("paste", AgentAttachments.remoteName(".."))
        assertEquals(listOf("/tmp/xfiles-t0-My_Photo.heic"), AgentAttachments.plan("/tmp", listOf("My Photo.heic"), "t0"))
    }

    @Test
    fun twoFilesWithOneNameGetTwoPaths() {
        val paths = AgentAttachments.plan("/home/dev/", listOf("a.png", "a.png"), "t0")
        assertEquals(listOf("/home/dev/xfiles-t0-0-a.png", "/home/dev/xfiles-t0-1-a.png"), paths)
        assertNotEquals(paths[0], paths[1])
    }

    @Test
    fun anInsertedReferenceStandsApartFromTheWords() {
        assertEquals("look @/t/a.jpg at this" to 14, AgentAttachments.inserting("@/t/a.jpg", "look at this", 4))
        assertEquals("what is @/t/a.jpg ", AgentAttachments.inserting("@/t/a.jpg", "what is ").first)
        assertEquals("@/t/a.jpg ", AgentAttachments.inserting("@/t/a.jpg", "").first)
        assertEquals("a @/t/a.jpg b", AgentAttachments.inserting("@/t/a.jpg", "a XX b", 2, 4).first)
        assertEquals("ab @/t/a.jpg ", AgentAttachments.inserting("@/t/a.jpg", "ab", 9, 12).first)
    }
}
