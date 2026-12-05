package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `AgentDocumentTests` in `apple/Tests/MuxviewCoreTests/AgentDocumentTests.swift`. */
class AgentDocumentTest {
    private val skill = """
        ---
        name: release-notes
        description: Draft release notes from the commits since the last tag.
        allowed-tools: Bash(git log:*)
        metadata:
          owner: dev
          tags: [notes, git]
        ---

        # Release notes

        List user-visible changes only.
    """.trimIndent()

    @Test
    fun readsTheKeysAFormShowsAndKeepsTheRest() {
        val document = AgentFrontmatterDocument(text = skill)
        assertEquals("release-notes", document.value("name"))
        assertEquals("Draft release notes from the commits since the last tag.", document.value("description"))
        assertEquals("Bash(git log:*)", document.value("allowed-tools"))
        assertNull("A map is not a single value", document.value("metadata"))
        assertNull(document.value("license"))
        assertEquals("\n", document.gap)
        assertEquals("The form starts at the text", "# Release notes\n\nList user-visible changes only.", document.body)
        assertEquals("Reading and writing back changes nothing", skill, document.text)
    }

    @Test
    fun theBlankLinesAfterTheFrontMatterAreKeptOutOfTheForm() {
        val crlf = AgentFrontmatterDocument(text = "---\r\nname: x\r\n---\r\n\r\nBody\r\n")
        assertEquals("\r\n", crlf.gap)
        assertEquals("Body\r\n", crlf.body)
        crlf.body = "New\r\n"
        assertEquals("---\r\nname: x\r\n---\r\n\r\nNew\r\n", crlf.text)

        val blank = AgentFrontmatterDocument(text = "---\nname: x\n---\n\n")
        assertEquals("\n", blank.gap)
        assertEquals("", blank.body)
        assertEquals("---\nname: x\n---\n\n", blank.text)

        val indented = AgentFrontmatterDocument(text = "---\nname: x\n---\n \t\n    code\n")
        assertEquals(" \t\n", indented.gap)
        assertEquals("A line's own indent stays", "    code\n", indented.body)

        val plain = AgentFrontmatterDocument(text = "\n\nA note.\n")
        assertNull(plain.header)
        assertEquals("\n\n", plain.gap)
        assertEquals("A note.\n", plain.body)
        assertEquals("\n\nA note.\n", plain.text)

        assertEquals("---\nname: x\ndescription: d\n---\n", AgentDocuments.newText(AgentDocumentKind.SKILL, "x", "d", ""))
    }

    @Test
    fun editingTheDescriptionTouchesOnlyItsLine() {
        val document = AgentFrontmatterDocument(text = skill)
        document.set("description", "Use when: the user asks for notes")
        document.body = "New text.\n"
        val text = document.text
        assertTrue(text, text.contains("description: \"Use when: the user asks for notes\"\n"))
        assertTrue(text, text.contains("allowed-tools: Bash(git log:*)\nmetadata:\n  owner: dev\n  tags: [notes, git]\n---\n\nNew text.\n"))
        assertEquals("Use when: the user asks for notes", AgentFrontmatterDocument(text = text).value("description"))
    }

    @Test
    fun multiLineValuesAreReadAndReplacedWhole() {
        val text = """
            ---
            name: pdf
            description: >
              Use this skill whenever the user
              wants to do anything with PDFs.

              Not for images.
            license: MIT
            ---
            Body
        """.trimIndent()
        val document = AgentFrontmatterDocument(text = text)
        assertEquals("Use this skill whenever the user wants to do anything with PDFs.\nNot for images.", document.value("description"))
        assertEquals("MIT", document.value("license"))
        document.set("description", "Short")
        assertEquals(listOf("name: pdf", "description: Short", "license: MIT"), document.header)

        val literal = AgentFrontmatterDocument(text = "---\ndescription: |\n  one\n  two\nname: x\n---\n")
        assertEquals("one\ntwo", literal.value("description"))
        val plainWrapped = AgentFrontmatterDocument(text = "---\ndescription: Use this skill\n  when asked\n---\n")
        assertEquals("Use this skill when asked", plainWrapped.value("description"))
        val quoted = AgentFrontmatterDocument(text = "---\nname: 'it''s'\ndescription: \"tab\\there \\\"q\\\" \\u00e9\"\n---\n")
        assertEquals("it's", quoted.value("name"))
        assertEquals("tab\there \"q\" é", quoted.value("description"))
        val list = AgentFrontmatterDocument(text = "---\ntools:\n  - Read\n  - Grep\n---\n")
        assertNull(list.value("tools"))
    }

    @Test
    fun valuesAreQuotedOnlyWhenYamlNeedsIt() {
        assertEquals("release-notes", AgentFrontmatterDocument.encode("release-notes"))
        assertEquals("Draft notes, then stop.", AgentFrontmatterDocument.encode("Draft notes, then stop."))
        assertEquals("\"Use when: asked\"", AgentFrontmatterDocument.encode("Use when: asked"))
        assertEquals("\"- starts like a list\"", AgentFrontmatterDocument.encode("- starts like a list"))
        assertEquals("\"yes\"", AgentFrontmatterDocument.encode("yes"))
        assertEquals("\"42\"", AgentFrontmatterDocument.encode("42"))
        assertEquals("\"two\\nlines \\\"q\\\"\"", AgentFrontmatterDocument.encode("two\nlines \"q\""))
        assertEquals("\"\"", AgentFrontmatterDocument.encode(""))
        assertEquals("修复登录", AgentFrontmatterDocument.encode("修复登录"))
    }

    @Test
    fun aFileWithoutFrontMatterGetsOneWhenAKeyIsSet() {
        val document = AgentFrontmatterDocument(text = "Just text\n")
        assertNull(document.header)
        assertNull(document.value("name"))
        document.set("description", "Added")
        document.set("name", "first")
        assertEquals("---\nname: first\ndescription: Added\n---\nJust text\n", document.text)
        // An unclosed fence is text, not front matter.
        assertNull(AgentFrontmatterDocument(text = "---\nname: x\nno closing fence").header)
    }

    @Test
    fun crlfFilesStayCrlf() {
        val document = AgentFrontmatterDocument(text = "---\r\nname: x\r\n---\r\nBody\r\n")
        assertEquals("x", document.value("name"))
        document.set("description", "d")
        assertEquals("---\r\nname: x\r\ndescription: d\r\n---\r\nBody\r\n", document.text)
    }

    @Test
    fun removingAKeyDropsItsContinuationLines() {
        val document = AgentFrontmatterDocument(text = "---\nname: x\ndescription: >\n  long\n  text\nmodel: opus\n---\n")
        document.set("description", null)
        assertEquals(listOf("name: x", "model: opus"), document.header)
    }

    // Lists

    private val home = AgentHome(kind = AgentKind.CLAUDE, path = "/home/dev/.claude", binaryInstalled = true)

    @Test
    fun listsSkillsWithSyncedOnesLastAndReadOnly() {
        val output = """
            xf-doc /home/dev/.claude/skills/synced/acct_user/pdf/SKILL.md
            name: pdf
            description: Use this skill whenever the user wants to do anything with PDF files.
            xf-body
            # PDF Processing Guide

            xf-end
            xf-doc /home/dev/.claude/skills/release-notes/SKILL.md
            name: release-notes
            description: Draft release notes from commits
            xf-body
            List user-visible changes only.

            xf-end
            xf-doc /home/dev/.claude/skills/untitled/SKILL.md
            xf-body
            # Checklist
            Run the tests.

            xf-end
            xf-done
        """.trimIndent()
        val items = AgentDocuments.parseList(output, AgentDocumentKind.SKILL, home)
        assertEquals(listOf("release-notes", "untitled", "pdf"), items?.map { it.name })
        assertEquals(listOf(false, false, true), items?.map { it.readOnly })
        assertEquals("Draft release notes from commits", items?.get(0)?.description)
        assertEquals("A heading is shown without its marks", "Checklist", items?.get(1)?.excerpt)
        assertEquals("/home/dev/.claude/skills/release-notes", items?.get(0)?.itemPath)
        assertNull(
            "Cut off output is not an empty list",
            AgentDocuments.parseList("xf-doc /x/SKILL.md\nname: a\n", AgentDocumentKind.SKILL, home),
        )
    }

    @Test
    fun listsMemoryNotesByProjectWithoutTheIndex() {
        val output = """
            xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/MEMORY.md
            xf-body
            - [Tile cache](tile-cache.md)
            xf-end
            xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/tile-cache.md
            type: project
            xf-body
            The tile cache is capped at 200 MB.
            xf-end
            xf-done
        """.trimIndent()
        val items = AgentDocuments.parseList(output, AgentDocumentKind.MEMORY, home)
        assertEquals(1, items?.size)
        assertEquals("tile-cache", items?.first()?.name)
        assertEquals("-home-dev-code-atlas", items?.first()?.group)
        assertEquals("The tile cache is capped at 200 MB.", items?.first()?.excerpt)
    }

    @Test
    fun commandsAreNamedAfterTheirFileWithNamespaces() {
        val output = """
            xf-doc /home/dev/.claude/commands/frontend/component.md
            description: Make a component
            xf-body
            xf-end
            xf-doc /home/dev/.claude/commands/review.md
            xf-body
            Review the diff.
            xf-end
            xf-done
        """.trimIndent()
        val items = AgentDocuments.parseList(output, AgentDocumentKind.COMMAND, home)
        assertEquals(listOf("review", "frontend:component"), items?.map { it.name })
        assertEquals("frontend", items?.last()?.group)
    }

    @Test
    fun listCommandsReadFrontMatterOnlyAndQuoteTheFolder() {
        val odd = AgentHome(kind = AgentKind.CLAUDE, path = "/home/o'neil/.claude", binaryInstalled = true)
        val command = AgentDocuments.listCommand(AgentDocumentKind.SKILL, odd)
        assertTrue(command, command.startsWith("exec /bin/sh -c '"))
        assertTrue(command.contains("synced/*/*/SKILL.md"))
        assertTrue(command.contains("head -c 8192"))
        assertTrue(command.contains("echo xf-done"))
        // The Swift test prints these; here they are checked against what it printed.
        assertEquals(SKILLS_COMMAND, AgentDocuments.listCommand(AgentDocumentKind.SKILL, home))
        assertEquals(MEMORY_COMMAND, AgentDocuments.listCommand(AgentDocumentKind.MEMORY, home))
        assertEquals(SUBAGENTS_COMMAND, AgentDocuments.listCommand(AgentDocumentKind.SUBAGENT, home))
    }

    @Test
    fun namesForNewSkillsAndSubagents() {
        assertNull(AgentDocuments.nameProblem("release-notes", AgentDocumentKind.SKILL))
        assertEquals("agent_name_required", AgentDocuments.nameProblem("", AgentDocumentKind.SKILL))
        assertEquals("agent_name_rule", AgentDocuments.nameProblem("Release Notes", AgentDocumentKind.SKILL))
        assertEquals("agent_name_rule", AgentDocuments.nameProblem("-lead", AgentDocumentKind.SUBAGENT))
        assertEquals("agent_name_rule", AgentDocuments.nameProblem("a".repeat(65), AgentDocumentKind.SKILL))
        assertEquals("agent_name_reserved", AgentDocuments.nameProblem("synced", AgentDocumentKind.SKILL))
        assertNull(AgentDocuments.nameProblem("synced", AgentDocumentKind.SUBAGENT))

        val location = AgentDocuments.newLocation(AgentDocumentKind.SKILL, home, "release-notes")
        assertEquals("/home/dev/.claude/skills/release-notes", location.folder)
        assertEquals("SKILL.md", location.file)
        assertEquals("reviewer.md", AgentDocuments.newLocation(AgentDocumentKind.SUBAGENT, home, "reviewer").file)

        val text = AgentDocuments.newText(AgentDocumentKind.SKILL, "release-notes", "Draft notes: user-visible only", "List changes.")
        assertEquals("---\nname: release-notes\ndescription: \"Draft notes: user-visible only\"\n---\n\nList changes.\n", text)
    }

    // Kotlin only: Swift's String rules, which the port follows. Every expectation
    // below is what the Swift original returns for the same input.

    @Test
    fun theOtherListCommandsAreTheSameAsOnIos() {
        assertEquals(SUBAGENTS_COMMAND.replace("/agents'", "/commands'"), AgentDocuments.listCommand(AgentDocumentKind.COMMAND, home))
        assertEquals(SUBAGENTS_COMMAND.replace("/agents'", "/rules'"), AgentDocuments.listCommand(AgentDocumentKind.RULE, home))
        val codex = AgentHome(kind = AgentKind.CODEX, path = "/home/dev/.codex/", binaryInstalled = true)
        assertEquals(SKILLS_COMMAND.replace("/.claude/", "/.codex/"), AgentDocuments.listCommand(AgentDocumentKind.SKILL, codex))
        assertEquals("exec /bin/sh -c 'a; it'\\''s'", AgentShell.posix(listOf("a", "it's")))
    }

    @Test
    fun quotingFollowsSwiftsCharacters() {
        // A space or a colon with a mark on it is another character.
        assertEquals("\" \u0301x\"", AgentFrontmatterDocument.encode(" \u0301x"))
        assertEquals("a: \u0301b", AgentFrontmatterDocument.encode("a: \u0301b"))
        assertEquals("a:\u0301", AgentFrontmatterDocument.encode("a:\u0301"))
        // U+1FEF is canonically a backtick.
        assertEquals("\"\u1fefx\"", AgentFrontmatterDocument.encode("\u1fefx"))
        // Swift's Double reads these, so they are quoted ...
        for (number in listOf("0x1A", "inf", "-Infinity", "nan(1)", "snan", ".5", "5.", "1e5", "+5")) {
            assertEquals(number, "\"$number\"", AgentFrontmatterDocument.encode(number))
        }
        // ... and not these.
        for (word in listOf("0X1A", "1_000", "nan(a)", "1e", "١٢")) {
            assertEquals(word, word, AgentFrontmatterDocument.encode(word))
        }
        assertEquals("\"tab\\there\\r\\x01\\x7F\u0085\"", AgentFrontmatterDocument.encode("tab\there\r\u0001\u007f\u0085"))
    }

    @Test
    fun namesAreAsciiWithNothingAfter() {
        assertEquals("agent_name_rule", AgentDocuments.nameProblem("abc\n", AgentDocumentKind.SKILL))
        assertEquals("agent_name_rule", AgentDocuments.nameProblem("a\u0301", AgentDocumentKind.SKILL))
        assertNull(AgentDocuments.nameProblem("a".repeat(64), AgentDocumentKind.SKILL))
        assertEquals("agent_name_reserved", AgentDocuments.nameProblem("anthropic-skills-x", AgentDocumentKind.SKILL))
    }

    @Test
    fun blockScalarsAndQuotedValuesReadAsOnIos() {
        val document = AgentFrontmatterDocument(
            text = "---\ndescription: |\n    deeper\n      more\n    back\n\n\n  less\n" +
                "name: \"esc \\x41 \\U0001F600 \\xZZ \\q end\"\nlicense: a # c\nmodel:\n  foo: bar\n---\n",
        )
        assertEquals("deeper\n  more\nback\n\n\nless", document.value("description"))
        assertEquals("esc A \uD83D\uDE00  q end", document.value("name"))
        assertEquals("a", document.value("license"))
        assertNull("Reads as a map", document.value("model"))
        assertFalse(document.copy() === document)
        assertEquals(document, document.copy())
    }

    private companion object {
        const val SKILLS_COMMAND =
            $$"""exec /bin/sh -c 'r='\''/home/dev/.claude/skills'\''; for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"""
        const val MEMORY_COMMAND =
            $$"""exec /bin/sh -c 'r='\''/home/dev/.claude/projects'\''; for f in "$r"/*/memory/*.md; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"""
        const val SUBAGENTS_COMMAND =
            $$"""exec /bin/sh -c 'r='\''/home/dev/.claude/agents'\''; find "$r" -type f -name '\''*.md'\'' 2>/dev/null | sort | while IFS= read -r f; do [ -f "$f" ] || continue; echo "xf-doc $f"; awk '\''NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }'\'' "$f" 2>/dev/null | head -c 8192; echo; echo xf-end; done; echo xf-done'"""
    }
}
