package app.local1st.muxview.agent

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/ClaudeSideQuestionTests.swift`: Claude Code 2.1.329's
 * `/btw` panel, as `herdr agent read --source visible` printed it on
 * 2026-11-20 (119 columns).
 */
class ClaudeSideQuestionTest {
    @Test
    fun tellsASideQuestionFromOtherMessages() {
        assertTrue(ClaudeScreens.isSideQuestion("/btw why?"))
        assertTrue(ClaudeScreens.isSideQuestion("  /btw what next  "))
        assertFalse(ClaudeScreens.isSideQuestion("/btwx"))
        assertFalse(ClaudeScreens.isSideQuestion("by the way /btw"))
    }
}
