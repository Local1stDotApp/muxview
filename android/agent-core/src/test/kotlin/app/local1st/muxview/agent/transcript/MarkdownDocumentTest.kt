package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.MarkdownBlock.Code
import app.local1st.muxview.agent.transcript.MarkdownBlock.Heading
import app.local1st.muxview.agent.transcript.MarkdownBlock.ListItem
import app.local1st.muxview.agent.transcript.MarkdownBlock.Marker
import app.local1st.muxview.agent.transcript.MarkdownBlock.Paragraph
import app.local1st.muxview.agent.transcript.MarkdownBlock.Quote
import app.local1st.muxview.agent.transcript.MarkdownBlock.Rule
import app.local1st.muxview.agent.transcript.MarkdownBlock.Table
import app.local1st.muxview.agent.transcript.MarkdownInline.Run
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Blocks port `apple/Tests/MuxviewCoreTests/MarkdownDocumentTests.swift`; inline runs cover what iOS gets from Foundation. */
class MarkdownDocumentTest {
    @Test
    fun blocks() {
        val source = """
            # Plan

            First line
            wraps here.

            ## Tasks
            - [x] Done item
            - [ ] Open item
              continued
            * plain
              1. nested

            > quoted
            > more

            ---
            ```swift
            let a = 1
            # not a heading
            ```
        """.trimIndent()
        assertEquals(
            listOf(
                Heading(1, "Plan"),
                Paragraph("First line wraps here."),
                Heading(2, "Tasks"),
                ListItem(0, Marker.Task(checked = true, line = 6), "Done item"),
                ListItem(0, Marker.Task(checked = false, line = 7), "Open item continued"),
                ListItem(0, Marker.Bullet, "plain"),
                ListItem(1, Marker.Ordered("1."), "nested"),
                Quote("quoted more"),
                Rule,
                Code("swift", "let a = 1\n# not a heading"),
            ),
            MarkdownDocument.parse(source),
        )
    }

    @Test
    fun table() {
        val source = "| A | B |\n|---|:-:|\n| 1 | 2 |\n| 3 |  |\nafter"
        assertEquals(
            listOf(Table(listOf("A", "B"), listOf(listOf("1", "2"), listOf("3", ""))), Paragraph("after")),
            MarkdownDocument.parse(source),
        )
    }

    @Test
    fun notQuiteMarkup() {
        assertEquals(listOf(Paragraph("#hashtag")), MarkdownDocument.parse("#hashtag"))
        assertEquals(listOf(Paragraph("-dash")), MarkdownDocument.parse("-dash"))
        assertEquals(listOf(ListItem(0, Marker.Bullet, "[link](x)")), MarkdownDocument.parse("- [link](x)"))
        assertEquals(listOf(ListItem(0, Marker.Ordered("2026."), "A year")), MarkdownDocument.parse("2026. A year"))
        assertEquals(listOf(Heading(2, "Title")), MarkdownDocument.parse("## Title ##"))
        assertEquals(listOf(Code(null, "open fence")), MarkdownDocument.parse("```\nopen fence"))
    }

    /** The plan Codex 0.169 wrote in the lab (inside `<proposed_plan>`), as the Android shot showed it raw. */
    @Test
    fun codexPlan() {
        val plan = "# Add hello.sh\n\n### Summary\n- Add `hello.sh` with a `#!/bin/sh` shebang.\n" +
            "- Make the script executable.\n\n### Test plan\n- Check that `./hello.sh` prints `Hello, world!`."
        assertEquals(
            listOf(
                Heading(1, "Add hello.sh"),
                Heading(3, "Summary"),
                ListItem(0, Marker.Bullet, "Add `hello.sh` with a `#!/bin/sh` shebang."),
                ListItem(0, Marker.Bullet, "Make the script executable."),
                Heading(3, "Test plan"),
                ListItem(0, Marker.Bullet, "Check that `./hello.sh` prints `Hello, world!`."),
            ),
            MarkdownDocument.parse(plan),
        )
    }

    @Test
    fun inlineStyles() {
        assertEquals(
            listOf(Run("a "), Run("bold", strong = true), Run(" and "), Run("em", emphasis = true), Run(" and "), Run("code", code = true)),
            MarkdownInline.runs("a **bold** and *em* and `code`"),
        )
        assertEquals(listOf(Run("strong", strong = true)), MarkdownInline.runs("__strong__"))
        assertEquals(listOf(Run("both", strong = true, emphasis = true)), MarkdownInline.runs("***both***"))
        assertEquals(listOf(Run("gone", strike = true)), MarkdownInline.runs("~~gone~~"))
        assertEquals(
            listOf(Run("a ", emphasis = true), Run("b", strong = true, emphasis = true), Run(" c", emphasis = true)),
            MarkdownInline.runs("*a **b** c*"),
        )
    }

    @Test
    fun inlineLeavesPlainTextAlone() {
        // Intraword underscores, lone stars, unclosed markers and maths stay as written.
        assertEquals(listOf(Run("snake_case_name")), MarkdownInline.runs("snake_case_name"))
        // `__init__` opens after a space and closes before `.`: strong, as GitHub shows it.
        assertEquals(
            listOf(Run("see "), Run("init", strong = true), Run(".py")),
            MarkdownInline.runs("see __init__.py"),
        )
        assertEquals(listOf(Run("2 * 3 * 4")), MarkdownInline.runs("2 * 3 * 4"))
        assertEquals(listOf(Run("**open and `tick")), MarkdownInline.runs("**open and `tick"))
        assertEquals(listOf(Run("~one~")), MarkdownInline.runs("~one~"))
        assertEquals(listOf(Run("*star* and [x]")), MarkdownInline.runs("\\*star\\* and [x]"))
    }

    @Test
    fun inlineCodeKeepsMarkers() {
        assertEquals(
            listOf(Run("run "), Run("a **b** _c_", code = true), Run(" now")),
            MarkdownInline.runs("run `a **b** _c_` now"),
        )
        assertEquals(listOf(Run("x `y` z", code = true)), MarkdownInline.runs("`` x `y` z ``"))
        assertEquals(
            listOf(Run("in "), Run("bold ", strong = true), Run("code", strong = true, code = true)),
            MarkdownInline.runs("in **bold `code`**"),
        )
    }

    @Test
    fun inlineLinks() {
        assertEquals(
            listOf(Run("See "), Run("the docs", link = "https://example.com/a_(b)"), Run(".")),
            MarkdownInline.runs("See [the docs](https://example.com/a_(b) \"Title\")."),
        )
        // Codex links files by path: the words stay, the target is no web page.
        val file = MarkdownInline.runs("Created [hello.sh](/Users/Shared/codexlab/hello.sh).")
        assertEquals(listOf(Run("Created "), Run("hello.sh", link = "/Users/Shared/codexlab/hello.sh"), Run(".")), file)
        assertFalse(MarkdownInline.isOpenable("/Users/Shared/codexlab/hello.sh"))
        assertTrue(MarkdownInline.isOpenable("https://example.com"))
        assertTrue(MarkdownInline.isOpenable("mailto:someone@example.com"))
        assertEquals(listOf(Run("https://example.com", link = "https://example.com")), MarkdownInline.runs("<https://example.com>"))
        assertEquals(listOf(Run("<div> stays")), MarkdownInline.runs("<div> stays"))
        assertEquals(listOf(Run("a "), Run("bold", strong = true, link = "https://x.io"), Run(" link", link = "https://x.io")), MarkdownInline.runs("a [**bold** link](https://x.io)"))
        assertEquals(listOf(Run("alt text")), MarkdownInline.runs("![alt text](pic.png)"))
        assertEquals(listOf(Run("[not a link] (x)")), MarkdownInline.runs("[not a link] (x)"))
    }
}
