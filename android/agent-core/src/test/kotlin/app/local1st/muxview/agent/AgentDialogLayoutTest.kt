package app.local1st.muxview.agent

import app.local1st.muxview.agent.AgentDialogLayout.CodeLine
import app.local1st.muxview.agent.AgentDialogLayout.Part
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/AgentDialogLayoutTests.swift`: Claude Code's dialogs
 * as `herdr agent read --source visible` returned them from Claude Code
 * 2.1.337 (119 columns), sorted for the native card.
 */
class AgentDialogLayoutTest {
    private val rule = "─".repeat(119)
    private val dashes = "╌".repeat(119)

    private fun screen(vararg lines: String): String = lines.joinToString("\n")

    private fun layout(text: String): AgentDialogLayout {
        val layout = AgentDialogLayout.claude(text)
        assertNotNull("no layout for:\n$text", layout)
        return layout!!
    }

    @Test
    fun anEditShowsItsDiffQuestionAndChoices() {
        val text = screen(
            "⏺ Update(Sources/Map/TileCache.swift)",
            "",
            rule,
            " Edit file",
            " Sources/Map/TileCache.swift",
            "",
            dashes,
            "  4",
            "  5  /// Keeps map tiles on disk between launches.",
            "  6  final class TileCache {",
            "  7 -    let capacity = 200 * MB",
            "  7 +    let capacity = 500 * MB",
            "  8      private var used = 0",
            dashes,
            "",
            " Do you want to make this edit to TileCache.swift?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
        )
        val layout = layout(text)
        assertEquals(
            listOf(
                Part.Title("Edit file", null),
                Part.Text("Sources/Map/TileCache.swift"),
                Part.Code(
                    listOf(
                        CodeLine.Plain("4"),
                        CodeLine.Plain("5  /// Keeps map tiles on disk between launches."),
                        CodeLine.Plain("6  final class TileCache {"),
                        CodeLine.Removed("7 -    let capacity = 200 * MB"),
                        CodeLine.Added("7 +    let capacity = 500 * MB"),
                        CodeLine.Plain("8      private var used = 0"),
                    ),
                ),
                Part.Question("Do you want to make this edit to TileCache.swift?"),
            ),
            layout.parts,
        )
        assertEquals(
            listOf(
                "Yes",
                "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session",
                "No",
            ),
            layout.choices.map { it.label },
        )
        assertEquals(listOf("1", "2", "3"), layout.choices.map { it.key })
        assertEquals(listOf(null, "shift+tab", null), layout.choices.map { it.hint })
        assertEquals(listOf(true, false, false), layout.choices.map { it.marked })
        assertEquals("Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt", layout.footer)
        assertEquals(listOf("2"), layout.keys(layout.choices[1]))
    }

    @Test
    fun aBashCommandKeepsItsDescriptionAndTheChoiceNote() {
        val text = screen(
            rule,
            " Bash command",
            " Create build.log and print ok",
            "",
            dashes,
            " touch build.log && echo ok",
            dashes,
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. Yes, and always allow access to /home/dev/atlas from this project",
            "   3. Yes, and switch to auto mode · auto mode handles these prompts for you",
            "   4. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
        )
        val layout = layout(text)
        assertEquals(
            listOf(
                Part.Title("Bash command", null),
                Part.Text("Create build.log and print ok"),
                Part.Code(listOf(CodeLine.Plain("touch build.log && echo ok"))),
                Part.Question("Do you want to proceed?"),
            ),
            layout.parts,
        )
        assertEquals("Yes, and switch to auto mode", layout.choices[2].label)
        assertEquals("auto mode handles these prompts for you", layout.choices[2].note)
        assertEquals("Yes, and always allow access to /home/dev/atlas from this project", layout.choices[1].label)
        assertEquals(4, layout.choices.size)
    }

    @Test
    fun aFetchTitleKeepsTheHintAtItsFarEnd() {
        val title = " Fetch · from the web-fetch agent" + " ".repeat(51) + "ctrl+x r to report unwanted prompt"
        val text = screen(
            rule,
            title,
            " Claude wants to fetch content from example.com",
            "",
            dashes,
            " url: https://example.com/",
            " │ prompt: Return only the exact text content of the page's <title> element. Output nothing else.",
            dashes,
            "",
            " Do you want to allow Claude to fetch this content?",
            " ❯ 1. Yes",
            "   2. Yes, and don't ask again for example.com",
            "   3. No, and tell Claude what to do differently (esc)",
        )
        val layout = layout(text)
        assertEquals(Part.Title("Fetch · from the web-fetch agent", "ctrl+x r to report unwanted prompt"), layout.parts.first())
        assertEquals(
            Part.Code(
                listOf(
                    CodeLine.Plain("url: https://example.com/"),
                    CodeLine.Plain("│ prompt: Return only the exact text content of the page's <title> element. Output nothing else."),
                ),
            ),
            layout.parts[2],
        )
        assertEquals("No, and tell Claude what to do differently", layout.choices[2].label)
        assertEquals("esc", layout.choices[2].hint)
        assertNull(layout.footer)
    }

    @Test
    fun aQuestionKeepsDescriptionsAndSetsChatApart() {
        val text = screen(
            "⏺ Asking which size you want.",
            rule,
            " ☐ Cache size",
            "",
            "Which cache capacity should TileCache use?",
            "",
            "❯ 1. 100 MB",
            "     Smaller on-disk tile cache; less storage used, more re-downloads.",
            "  2. 500 MB",
            "     Mid-sized tile cache; the change you asked for earlier.",
            "  3. 1 GB",
            "     Largest option; most offline tiles kept, uses the most storage.",
            "  4. Type something.",
            rule,
            "  5. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        )
        val layout = layout(text)
        assertEquals(listOf(Part.Tabs("☐ Cache size"), Part.Question("Which cache capacity should TileCache use?")), layout.parts)
        assertEquals(listOf("100 MB", "500 MB", "1 GB", "Type something.", "Chat about this"), layout.choices.map { it.label })
        assertEquals("Smaller on-disk tile cache; less storage used, more re-downloads.", layout.choices[0].detail)
        assertNull(layout.choices[3].detail)
        assertEquals(listOf(false, false, false, false, true), layout.choices.map { it.setApart })
        assertEquals("Enter to select · ↑/↓ to navigate · Esc to cancel", layout.footer)
    }

    @Test
    fun aMultiSelectQuestionHasBoxesAndANextEntry() {
        val text = screen(
            rule,
            "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
            "",
            "Which platforms should the tile cache support?",
            "",
            "❯ 1. [ ] iOS",
            "         Support the iOS platform.",
            "  2. [✔] Android",
            "         Support the Android platform.",
            "  3. [ ] macOS",
            "         Support the macOS platform.",
            "  4. [ ] Type something",
            "     Next",
            rule,
            "  5. Chat about this",
            "",
            "Enter to select · Tab/Arrow keys to navigate · Esc to cancel",
        )
        val layout = layout(text)
        assertEquals(Part.Tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →"), layout.parts.first())
        assertEquals(listOf("iOS", "Android", "macOS", "Type something", "Next", "Chat about this"), layout.choices.map { it.label })
        assertEquals(listOf(false, true, false, false, null, null), layout.choices.map { it.checked })
        assertEquals(listOf("1", "2", "3", "4", null, "5"), layout.choices.map { it.key })
        assertEquals("Support the Android platform.", layout.choices[1].detail)
        // Next has no digit: down from the marked choice, then Enter.
        assertEquals(listOf("down", "down", "down", "down", "enter"), layout.keys(layout.choices[4]))
    }

    @Test
    fun theReviewOfAnswersKeepsItsList() {
        val text = screen(
            rule,
            "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
            "",
            "Review your answers",
            "",
            "⚠ Some questions are unanswered",
            "",
            " ● Which platforms should the tile cache support?",
            "   → Android",
            "",
            "❯ 1. Submit answers",
            "  2. Cancel",
        )
        val layout = layout(text)
        assertEquals(
            listOf(
                Part.Tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →"),
                Part.Title("Review your answers", null),
                Part.Text("⚠ Some questions are unanswered"),
                Part.Text("● Which platforms should the tile cache support?\n→ Android"),
            ),
            layout.parts,
        )
        assertEquals(listOf("Submit answers", "Cancel"), layout.choices.map { it.label })
    }

    @Test
    fun aPlanApprovalKeepsTheFeedbackLineUnderItsChoice() {
        val inner = "  " + "─".repeat(115)
        val text = screen(
            "  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "",
            inner,
            "   Would you like to proceed?",
            "",
            "   ❯ 1. Yes, and use auto mode",
            "     2. Yes, manually approve edits",
            "     3. Tell Claude what to change",
            "        shift+tab to approve with this feedback",
            "",
            "   ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md",
        )
        val layout = layout(text)
        assertEquals(listOf(Part.Question("Would you like to proceed?")), layout.parts)
        assertEquals(
            listOf("Yes, and use auto mode", "Yes, manually approve edits", "Tell Claude what to change"),
            layout.choices.map { it.label },
        )
        assertEquals("shift+tab to approve with this feedback", layout.choices[2].detail)
        assertEquals("ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md", layout.footer)
    }

    @Test
    fun aLabelTheTerminalWrappedStaysOneLabel() {
        // 73 columns: the accept-edits choice wraps under itself.
        val narrow = "─".repeat(73)
        val text = screen(
            narrow,
            " Create file",
            " hello.txt",
            "╌".repeat(73),
            "  1 hi",
            "╌".repeat(73),
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits (auto-approve file edits and common",
            "      file commands) for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        )
        val layout = layout(text)
        assertEquals(
            "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session",
            layout.choices[1].label,
        )
        assertEquals("shift+tab", layout.choices[1].hint)
        assertNull(layout.choices[1].detail)
        assertEquals(
            listOf(
                Part.Title("Create file", null),
                Part.Text("hello.txt"),
                Part.Code(listOf(CodeLine.Plain("1 hi"))),
                Part.Question("Do you want to create hello.txt?"),
            ),
            layout.parts,
        )
    }

    @Test
    fun aTallBashCommandWhoseTopScrolledOffKeepsItsWarning() {
        val text = screen(
            "   │ out = {}",
            "   │ for name in names:",
            "   │     time.sleep(1.0)",
            "   │ rm -f \$D/*.png \$D/*.mp4",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Dangerous rm operation on possibly-empty variable path: \$D/*.png in",
            "   `rm -f \$D/*.png \$D/*.mp4` (rewrite it as \"\${D:?}\"/*.png or use a",
            "   literal path)",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
        )
        val layout = layout(text)
        assertEquals(
            listOf(
                // The gutter the terminal draws down the command is left to the card's block.
                Part.Code(
                    listOf(
                        CodeLine.Plain("out = {}"), CodeLine.Plain("for name in names:"), CodeLine.Plain("    time.sleep(1.0)"),
                        CodeLine.Plain("rm -f \$D/*.png \$D/*.mp4"),
                    ),
                ),
                Part.Text(
                    "Dangerous rm operation on possibly-empty variable path: \$D/*.png in `rm -f \$D/*.png \$D/*.mp4` " +
                        "(rewrite it as \"\${D:?}\"/*.png or use a literal path)",
                ),
                Part.Question("Do you want to proceed?"),
            ),
            layout.parts,
        )
        assertEquals(listOf("Yes", "No"), layout.choices.map { it.label })
    }

    @Test
    fun dialogsWithoutNumberedChoicesKeepTheTerminalCard() {
        // The folder trust question numbers nothing; the arrows pick there.
        val trust = screen(
            rule,
            " Accessing workspace:",
            "",
            " /home/dev/atlas",
            "",
            " Claude Code'll be able to read, edit, and execute files here.",
            "",
            " ❯ No, exit",
            "   Yes, I trust this folder",
            "",
            " Enter to confirm · Esc to cancel",
        )
        assertNull(AgentDialogLayout.claude(trust))
        // Numbers out of order: something else is on screen.
        assertNull(AgentDialogLayout.claude(screen(rule, " Pick", " ❯ 2. Two", "   3. Three")))
        assertNull(AgentDialogLayout.claude(screen(rule, " Esc to interrupt")))
    }

    @Test
    fun everyLineOfTheDialogLandsInTheLayout() {
        // Nothing the terminal shows is dropped: each word is in a part, a choice or the footer.
        val text = screen(
            rule, " Bash command", " Create build.log and print ok", "", dashes, " touch build.log && echo ok", dashes, "",
            " Do you want to proceed?", " ❯ 1. Yes", "   2. Yes, and switch to auto mode · auto mode handles these prompts for you",
            "   3. No, and tell Claude what to do differently (esc)", "", " Esc to cancel · Tab to amend",
        )
        assertEveryWordLands(text)
    }

    // ---- Older versions' layouts ----

    /**
     * The stand-in `claude` of the agent fixture draws the dialogs of Claude
     * Code versions before 2.1.33x (the App Store frame is taken from it): a
     * diff without dashed lines around it, one dashed line under a long diff,
     * and a gutter (│) down a command and a question.
     */
    private val oldRule = "─".repeat(72)

    @Test
    fun anOlderEditWithoutDashedLinesSortsItsTitleDiffAndQuestion() {
        val edit = screen(
            "⏺ Update(Sources/Map/TileCache.swift)", "", oldRule,
            " Edit file",
            " Sources/Map/TileCache.swift",
            "  12 -  let capacity = 200 * MB",
            "  12 +  let capacity = 500 * MB",
            " Do you want to make this edit to TileCache.swift?",
            " ❯ 1. Yes",
            "   2. Yes, allow all edits during this session (shift+tab)",
            "   3. No, and tell Claude what to do differently (esc)",
            "",
            " Enter to confirm · Esc to cancel",
        )
        val layout = layout(edit)
        assertEquals(
            listOf(
                Part.Title("Edit file", null),
                Part.Text("Sources/Map/TileCache.swift"),
                Part.Code(listOf(CodeLine.Removed("12 -  let capacity = 200 * MB"), CodeLine.Added("12 +  let capacity = 500 * MB"))),
                Part.Question("Do you want to make this edit to TileCache.swift?"),
            ),
            layout.parts,
        )
        assertEquals(
            listOf("Yes", "Yes, allow all edits during this session", "No, and tell Claude what to do differently"),
            layout.choices.map { it.label },
        )
        assertEquals(listOf(null, "shift+tab", "esc"), layout.choices.map { it.hint })
        assertEquals("Enter to confirm · Esc to cancel", layout.footer)
        assertEveryWordLands(edit)

        val create = screen(
            oldRule, " Create file", " hello.txt", "  1 hi", " Do you want to create hello.txt?",
            " ❯ 1. Yes", "   2. Yes, and switch to accept edits for this session", "   3. No", "",
            " Enter to confirm · Esc to cancel",
        )
        assertEquals(
            listOf(
                Part.Title("Create file", null), Part.Text("hello.txt"), Part.Code(listOf(CodeLine.Plain("1 hi"))),
                Part.Question("Do you want to create hello.txt?"),
            ),
            layout(create).parts,
        )
        assertEveryWordLands(create)
    }

    @Test
    fun anOlderLongDiffWithOneDashedLineKeepsItsTitleOutOfTheCode() {
        val text = screen(
            oldRule,
            " Overwrite file",
            " src/theme/tokens.ts",
            "  29 +  export const surface29 = { light: \"#f4f1ea\" };",
            "  30 +  export const surface30 = { light: \"#f4f1ea\" };",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            " Do you want to overwrite tokens.ts?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        )
        assertEquals(
            listOf(
                Part.Title("Overwrite file", null),
                Part.Text("src/theme/tokens.ts"),
                Part.Code(
                    listOf(
                        CodeLine.Added("29 +  export const surface29 = { light: \"#f4f1ea\" };"),
                        CodeLine.Added("30 +  export const surface30 = { light: \"#f4f1ea\" };"),
                    ),
                ),
                Part.Question("Do you want to overwrite tokens.ts?"),
            ),
            layout(text).parts,
        )
        assertEveryWordLands(text)
    }

    @Test
    fun anOlderTallCommandKeepsItsDescriptionApartFromItsWarning() {
        // Its rule and title scrolled off; the gutter marks where the command ends.
        val text = screen(
            "   │ shot(\"frame-29\", wait=1.0)   # walk step 29 of 30",
            "   │ shot(\"frame-30\", wait=1.0)   # walk step 30 of 30",
            "   │ EOF",
            "   │ rm -f \$D/*.png \$D/*.mp4",
            "   Clear the old shots and take new ones",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Dangerous rm operation on possibly-empty variable path: \$D/*.png in",
            "   `rm -f \$D/*.png \$D/*.mp4` (rewrite it as \"\${D:?}\"/*.png or use a",
            "   literal path)",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
        )
        assertEquals(
            listOf(
                Part.Code(
                    listOf(
                        CodeLine.Plain("shot(\"frame-29\", wait=1.0)   # walk step 29 of 30"),
                        CodeLine.Plain("shot(\"frame-30\", wait=1.0)   # walk step 30 of 30"),
                        CodeLine.Plain("EOF"),
                        CodeLine.Plain("rm -f \$D/*.png \$D/*.mp4"),
                    ),
                ),
                Part.Text("Clear the old shots and take new ones"),
                Part.Text(
                    "Dangerous rm operation on possibly-empty variable path: \$D/*.png in `rm -f \$D/*.png \$D/*.mp4` " +
                        "(rewrite it as \"\${D:?}\"/*.png or use a literal path)",
                ),
                Part.Question("Do you want to proceed?"),
            ),
            layout(text).parts,
        )
        assertEveryWordLands(text)
    }

    @Test
    fun aScrolledCommandWithoutAGutterIsAllCode() {
        // Today's versions draw no gutter: with the top gone, a line that
        // starts with a digit is still the command's.
        val text = screen(
            "  print(sum(range(10)))",
            "  10 * 2",
            "  EOF",
            dashes,
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
        )
        assertEquals(
            listOf(
                Part.Code(listOf(CodeLine.Plain("print(sum(range(10)))"), CodeLine.Plain("10 * 2"), CodeLine.Plain("EOF"))),
                Part.Question("Do you want to proceed?"),
            ),
            layout(text).parts,
        )
    }

    @Test
    fun anOlderQuestionBehindAGutterIsTheQuestion() {
        val text = screen(
            oldRule,
            " ☐ Logo source",
            "",
            "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)",
            "",
            "❯ 1. Server first, then web (Recommended)",
            "     Read from the server; if missing, download and cache it.",
            "  2. Only from the server",
            "     Use a logo only if that server has one, never go online.",
            "  3. Type something.",
            oldRule,
            "  4. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        )
        val layout = layout(text)
        assertEquals(
            listOf(
                Part.Tabs("☐ Logo source"),
                Part.Question("Where should the rows get their logos? (Every option keeps today's generic icons as the fallback.)"),
            ),
            layout.parts,
        )
        assertEquals(listOf(false, false, false, true), layout.choices.map { it.setApart })
        assertEveryWordLands(text)
    }

    /**
     * Nothing the terminal shows is dropped: each word is in a part, a choice
     * or the footer. The marker, the gutter and choice numbers are drawn by
     * the card itself.
     */
    private fun assertEveryWordLands(text: String) {
        val layout = layout(text)
        val shown = ArrayList<String>()
        for (part in layout.parts) {
            when (part) {
                is Part.Tabs -> shown += part.text
                is Part.Text -> shown += part.text
                is Part.Question -> shown += part.text
                is Part.Title -> {
                    shown += part.text
                    shown += part.note ?: ""
                }
                is Part.Code -> shown += part.lines.map { it.text }
            }
        }
        for (choice in layout.choices) {
            shown += listOf(choice.key ?: "", choice.label, choice.note ?: "", choice.hint ?: "", choice.detail ?: "")
        }
        shown += layout.footer ?: ""
        val words = shown.joinToString(" ").split(Regex("[\\s()]+")).filter { it.isNotEmpty() }.toSet()
        val wanted = AgentScreenText.dialog(text)
            .split(Regex("[\\s()❯│]+"))
            .filter { it.isNotEmpty() }
            .filter { !it.endsWith(".") || it.dropLast(1).toIntOrNull() == null }
        for (word in wanted) assertTrue("$word is missing", word in words)
    }
}
