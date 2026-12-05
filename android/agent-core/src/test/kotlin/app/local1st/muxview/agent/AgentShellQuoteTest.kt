package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentShellQuoteTests.swift`: bugs found by checking the two ports against each other. */
class AgentShellQuoteTest {
    private val home = AgentHome(AgentKind.CLAUDE, "/home/dev/.claude", binaryInstalled = true)

    @Test
    fun aQuoteHoldsAnApostropheWithACombiningMark() {
        assertEquals("'a'\\''\u0301; echo PWNED; '\\'''", AgentShell.quote("a'\u0301; echo PWNED; '"))
    }

    @Test
    fun crlfFilesListLikeAnyOther() {
        val output = "xf-doc /home/dev/.claude/skills/win/SKILL.md\nname: win\r\ndescription: Windows file\r\nxf-body\nBody\r\n\nxf-end\nxf-done\n"
        val items = AgentDocuments.parseList(output, AgentDocumentKind.SKILL, home)
        assertEquals("win", items?.first()?.name)
        assertEquals("Windows file", items?.first()?.description)
        assertEquals("Body", items?.first()?.excerpt)
        assertEquals(
            "---\nname: x\ndescription: d\n---\n\nBody\r\n",
            AgentDocuments.newText(AgentDocumentKind.SKILL, "x", "d", "Body\r\n"),
        )
    }

    @Test
    fun theSummaryKeepsTheFileAsWritten() {
        val withNewline = AgentSetupSummary.parse("xf-file settings\n{\"a\": 1}\n\nxf-file-end\nxf-done\n")
        assertEquals("{\"a\": 1}\n", withNewline?.settings?.let { String(it, Charsets.UTF_8) })
        val without = AgentSetupSummary.parse("xf-file settings\n{\"a\": 1}\nxf-file-end\nxf-done\n")
        assertEquals("{\"a\": 1}", without?.settings?.let { String(it, Charsets.UTF_8) })
        assertEquals(3, AgentSetupSummary.parse("xf-count skill 3\r\nxf-done\r\n")?.count(AgentDocumentKind.SKILL))
    }

    @Test
    fun aNewKeyInACrlfConfigGoesAfterTheLastKey() {
        val config = "model = \"x\"\r\n\r\n[tui]\r\nnotifications = true\r\n"
        assertEquals(
            "model = \"x\"\r\napproval_policy = \"never\"\r\n\r\n[tui]\r\nnotifications = true\r\n",
            CodexConfigToml.setting("approval_policy", "never", config),
        )
    }
}
