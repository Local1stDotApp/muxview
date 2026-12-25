package app.local1st.muxview.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class CommandLineTest {
    /** As the question before a restart shows the command, ready to be typed. */
    @Test
    fun wordsAreQuotedWhereAShellWouldTakeThemApart() {
        assertEquals(
            """claude --effort max --settings '{"ultracode":true}' --resume 5d0c9a11""",
            commandLine(listOf("claude", "--effort", "max", "--settings", """{"ultracode":true}""", "--resume", "5d0c9a11")),
        )
        assertEquals("""say 'it'\''s' ''""", commandLine(listOf("say", "it's", "")))
    }
}
