package app.local1st.muxview.agent

import app.local1st.muxview.agent.ClaudeScreens.Step
import app.local1st.muxview.agent.transcript.SessionTranscript
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Port of `apple/Tests/ClaudeStepsTests.swift`: the steps Claude Code draws as
 * under way over its working line, read off a screen with its colours, as the
 * Feishu bridge reads them (feishu-bridge/src/screens/claude_screens.rs,
 * whose cases these are), and told from calls the log already holds with
 * their result.
 */
class ClaudeStepsTest {
    // Claude Code 2.1.333's colours, as `herdr agent read --source visible
    // --format ansi` printed them on 2026-12-01 (its dark theme).
    private val grey = "\u001B[0m\u001B[38;2;153;153;153m"
    private val white = "\u001B[0m\u001B[38;2;255;255;255m"
    private val green = "\u001B[0m\u001B[38;2;78;186;101m"
    private val orange = "\u001B[0m\u001B[38;2;215;119;87m"
    private val reset = "\u001B[0m"
    private val bold = "\u001B[1m"

    /** A turn under way: what the screen shows over the working line, then the line, the box (60 columns) and the footer. */
    private fun working(over: List<String>): String {
        val rule = "─".repeat(60)
        val lines = listOf("$white● ${reset}The shots are missing; fetching them.", "") + over + listOf(
            "",
            "$orange✽$reset ${orange}Processing… $reset$grey(2m 5s · ↓ 9.2k tokens)$reset",
            "",
            "$grey$rule$reset",
            "❯ ",
            "$grey$rule$reset",
            "  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt",
        )
        return lines.joinToString("\r\n")
    }

    private fun download(mark: String): List<String> = listOf(
        "$grey$mark${reset}Downloading four screenshots · 6s",
        "$grey  ⎿  \$ curl -sO https://example.com/a.png (7s)$reset",
        "$grey     (ctrl+b to run in background)$reset",
    )

    private val downloading = Step(
        "Downloading four screenshots · 6s",
        listOf("⎿ \$ curl -sO https://example.com/a.png (7s)", "(ctrl+b to run in background)"),
    )

    private val fetch = listOf(
        "$grey● $reset${bold}Fetch$reset(https://example.com/guide/headings)",
        "$grey  ⎿  Fetching…$reset",
    )

    private val fetching = Step("Fetch(https://example.com/guide/headings)", listOf("⎿ Fetching…"))

    @Test
    fun theStepUnderWayComesOffTheScreen() {
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(download("● "))))
        // The dot blinks: grey spaces stand where it was.
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(download("  "))))
        // On macOS the dot is `⏺` (Claude Code 2.1.340), in both blinks.
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(download("⏺$reset "))))
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(download(" $reset "))))
        // The working line the same screen has is read as before, with the
        // step over it; the plain reading's guess under the nearest call gives way.
        val activity = ClaudeScreens.activityFromAnsi(working(download("● ")))!!
        assertEquals("✽ Processing… (2m 5s · ↓ 9.2k tokens)", activity.line())
        assertEquals(listOf(downloading), activity.steps)
        assertEquals(emptyList<String>(), activity.progress)
    }

    /** Calls made together run side by side: each Claude Code doesn't fold is a step of its own, read top first. */
    @Test
    fun stepsSideBySideComeOffTheScreenTopFirst() {
        val both = fetch + "" + download("● ")
        assertEquals(listOf(fetching, downloading), ClaudeScreens.steps(working(both)))
        // A message waiting to be sent stands under them.
        val queued = both + listOf("", "❯ and the lists too", "$grey  ⎿  Queued · ctrl+enter to send now$reset")
        assertEquals(listOf(fetching, downloading), ClaudeScreens.steps(working(queued)))
        // Over a call that has ended, only what runs under it is read; the
        // log holds the calls made before that one.
        val finished = listOf("$green● $reset${bold}Update$reset(notes.md)", "$grey  ⎿  Added 3 lines$reset")
        val over = fetch + "" + finished + "" + download("● ")
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(over)))
    }

    /** The bridge caps a step's lines and the steps for its card; the apps show all the screen has. */
    @Test
    fun everyStepAndLineTheScreenShowsComesOff() {
        val suite = listOf("$grey● ${reset}Running the suite", "$grey  ⎿  test 1 passed$reset") +
            (2..14).map { "$grey     test $it passed$reset" }
        assertEquals(14, ClaudeScreens.steps(working(suite)).first().under.size)
        val agents = (1..10).flatMap { listOf("$grey● ${reset}Agent(Check part $it)", "$grey  ⎿  Reading$reset", "") }.dropLast(1)
        assertEquals((1..10).map { "Agent(Check part $it)" }, ClaudeScreens.steps(working(agents)).map { it.title })
    }

    @Test
    fun aMessageWaitingToBeSentStandsUnderTheStep() {
        val over = download("● ") + listOf("", "❯ and the fifth one too", "$grey  ⎿  Queued · ctrl+enter to send now$reset")
        assertEquals(listOf(downloading), ClaudeScreens.steps(working(over)))
    }

    @Test
    fun aStepWithNothingUnderItIsItsLine() {
        // A run of calls under way, and the advisor.
        val run = "$grey●$reset Running $reset${bold}1$reset shell command, writing $reset${bold}1$reset memory…"
        assertEquals(listOf(Step("Running 1 shell command, writing 1 memory…", emptyList())), ClaudeScreens.steps(working(listOf(run))))
        val advisor = "$grey●$reset $reset${bold}Advising$reset$grey using Fable 5.2$reset"
        assertEquals(listOf("Advising using Fable 5.2"), ClaudeScreens.steps(working(listOf(advisor))).map { it.title })
    }

    @Test
    fun linesTheTerminalBrokeRunOn() {
        // Broken between words: the words keep their space.
        val command = listOf(
            "$grey● ${reset}Copying the shots",
            "$grey  ⎿  \$ for shot in menu boost-tap boost-press settings; do$reset",
            "$grey     cp shots/\$shot.png out/; done; ls out | wc -l; echo$reset",
            "$grey     copied…$reset",
        )
        assertEquals(
            listOf("⎿ \$ for shot in menu boost-tap boost-press settings; do cp shots/\$shot.png out/; done; ls out | wc -l; echo copied…"),
            ClaudeScreens.steps(working(command)).last().under,
        )
        // A path cut at the screen's edge goes on with no space; a command
        // with line breaks of its own keeps them.
        val path = listOf(
            "$grey● ${reset}Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-b",
            "  ubble.png",
            "$grey  ⎿  \$ python3 - <<'EOF'$reset",
            "$grey     print(1)$reset",
        )
        assertEquals(
            listOf(Step("Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-bubble.png", listOf("⎿ \$ python3 - <<'EOF'", "print(1)"))),
            ClaudeScreens.steps(working(path)),
        )
    }

    @Test
    fun whatHasEndedIsNotAStepUnderWay() {
        // The model's words, a finished call, a folded run of finished calls:
        // the log holds all of them.
        val words = "$white● ${reset}All four are there now."
        val finished = listOf("$green● $reset${bold}Update$reset(notes.md)", "$grey  ⎿  Added 3 lines$reset")
        val folded = "  ${grey}Read $reset$bold${grey}3$reset$grey files, ran $reset$bold${grey}2$reset$grey shell commands$reset"
        assertEquals(emptyList<Step>(), ClaudeScreens.steps(working(listOf(words))))
        assertEquals(emptyList<Step>(), ClaudeScreens.steps(working(finished)))
        assertEquals(emptyList<Step>(), ClaudeScreens.steps(working(listOf(folded))))
        assertEquals(emptyList<Step>(), ClaudeScreens.steps(working(emptyList())))
        // At its prompt Claude Code draws no working line, and no step.
        val rule = "─".repeat(60)
        assertEquals(emptyList<Step>(), ClaudeScreens.steps((download("● ") + listOf("", rule, "❯ ", rule)).joinToString("\n")))
        // A screen read without its colours can't tell; herdr-core keeps
        // none, and there the plain reading under the nearest call stays.
        assertEquals(emptyList<Step>(), ClaudeScreens.steps(ClaudeInputBox.plainText(working(download("● ")))))
        val agent = listOf(
            "● Agent(Check the docs)",
            "  ⎿  Bash(ls docs)",
            "     +12 more tool uses (ctrl+o to expand)",
            "",
            "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
            rule,
            "❯ ",
            rule,
        ).joinToString("\n")
        val core = ClaudeScreens.activityFromAnsi(agent)!!
        assertEquals(listOf("⎿  Bash(ls docs)", "+12 more tool uses (ctrl+o to expand)"), core.progress)
        assertEquals(emptyList<Step>(), core.steps)
    }

    // ---- Beside the log ----

    private fun log(vararg lines: String): SessionTranscript = SessionTranscript.parse(lines.joinToString("\n"))!!

    private val asked = """{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Fetch the guide and the shots."}}"""
    private val fetchCall = """{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"wf1","name":"Agent","input":{"description":"Read the heading guide","subagent_type":"web-fetch","prompt":"Read https://example.com/guide/headings and list the heading rules."}}]}}"""
    private val downloadCall = """{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"curl -sO https://example.com/a.png","description":"Downloading four screenshots"}}]}}"""
    private val fetched = """{"type":"user","toolUseResult":{"status":"completed","agentId":"a1","agentType":"web-fetch","content":[{"type":"text","text":"Headings use sentence case."}],"totalDurationMs":4100,"totalTokens":9100,"totalToolUseCount":1},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"wf1","content":[{"type":"text","text":"Headings use sentence case."}]}]}}"""
    private val downloaded = """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":""}]}}"""

    /** The log names each call, and holds which have not come back yet. */
    @Test
    fun theLogKeepsWhichCallsHaveNotComeBack() {
        val running = log(asked, fetchCall, downloadCall, fetched)
        assertEquals(listOf("wf1", "b1"), running.entries.mapNotNull { it.call })
        assertEquals(setOf("b1"), running.openCalls)
        // A call whose output was empty has come back too, though nothing shows of it.
        assertEquals(emptySet<String>(), log(asked, fetchCall, downloadCall, fetched, downloaded).openCalls)
    }

    /** Claude Code 2.1.333 writes a call when it ends: while it runs, only the screen has it, and every step shows. */
    @Test
    fun stepsTheLogDoesNotHoldShow() {
        val steps = listOf(fetching, downloading)
        assertEquals(steps, ClaudeScreens.unlogged(steps, log(asked)))
        assertEquals(steps, ClaudeScreens.unlogged(steps, null))
    }

    /** 2.1.334 and later write some calls as they start: one the log holds without its result still runs, and shows. */
    @Test
    fun aCallStillUnderWayShowsThoughTheLogHoldsIt() {
        val steps = listOf(fetching, downloading)
        assertEquals(steps, ClaudeScreens.unlogged(steps, log(asked, fetchCall, downloadCall)))
        // The fetch came back: its step goes, the shell command's stays.
        assertEquals(listOf(downloading), ClaudeScreens.unlogged(steps, log(asked, fetchCall, downloadCall, fetched)))
    }

    /**
     * The terminal keeps a call that has ended drawn as its step, its dot
     * still grey, until something follows; the conversation shows it from the
     * log by then, so it shows once.
     */
    @Test
    fun aStepWhoseCallHasComeBackShowsOnlyInTheConversation() {
        val done = log(asked, fetchCall, downloadCall, fetched, downloaded)
        assertEquals(emptyList<Step>(), ClaudeScreens.unlogged(listOf(downloading), done))
        assertEquals(emptyList<Step>(), ClaudeScreens.unlogged(listOf(fetching), done))
        // A step that shows nothing of the call is another one, and shows.
        val other = Step("Listing the shots", listOf("⎿ \$ ls out"))
        assertEquals(listOf(other), ClaudeScreens.unlogged(listOf(other), done))
        // A call that only starts like the log's last one is a later one, still running: Claude
        // Code writes it to the log once it has ended, and commands often start with a `cd` into
        // the same folder.
        val listed = log(
            asked,
            """{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"tool_use","id":"b2","name":"Bash","input":{"command":"cd /home/sam/projects/lighthouse-site/web && grep -rn steps src | head -30","description":"Finding where the page draws the steps"}}]}}""",
            """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b2","content":"src/a.tsx:3: steps"}]}}""",
        )
        val reading = Step(
            "Reading the page's working line",
            listOf("⎿ \$ cd /home/sam/projects/lighthouse-site/web && sed -n 540,640p src/composer.tsx"),
        )
        assertEquals(listOf(reading), ClaudeScreens.unlogged(listOf(reading), listed))
        // The screen cutting the call short still shows it.
        val cut = Step("Finding where the page draws the steps", listOf("⎿ \$ cd /home/sam/projects/lighthouse-site/web && grep -rn st…"))
        assertEquals(emptyList<Step>(), ClaudeScreens.unlogged(listOf(cut), listed))
        // Words after the call: a step under them is a later one.
        val answered = log(
            asked, fetchCall, downloadCall, fetched, downloaded,
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Got them; checking the sizes."}]}}""",
        )
        assertEquals(listOf(downloading), ClaudeScreens.unlogged(listOf(downloading), answered))
    }
}
