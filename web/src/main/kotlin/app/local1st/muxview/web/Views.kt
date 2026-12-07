package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentModelName
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentRestingScreen
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.AgentSessionScan
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.CodexModelCatalog
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus
import app.local1st.muxview.agent.transcript.MarkdownBlock
import app.local1st.muxview.agent.transcript.MarkdownDocument
import app.local1st.muxview.agent.transcript.MarkdownInline
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.agent.transcript.TranscriptFold

/**
 * What the page is sent: the agent core's types as plain maps and lists,
 * which [app.local1st.muxview.json.Json] writes out. Field names are short,
 * because a long conversation is sent whole when it first opens.
 */
object Views {
    fun host(config: HostConfig): Map<String, Any?> =
        mapOf("id" to config.id, "name" to config.name, "herdr" to config.herdr)

    fun home(home: AgentHome): Map<String, Any?> = mapOf(
        "kind" to home.kind.rawValue,
        "name" to home.kind.displayName,
        "path" to home.path,
        "installed" to home.binaryInstalled,
    )

    fun agent(agent: HerdrAgent): Map<String, Any?> = mapOf(
        "id" to agent.id,
        "kind" to agent.kind?.rawValue,
        "status" to agent.status.rawValue,
        "sessionId" to agent.sessionId?.lowercase(),
        "cwd" to agent.cwd,
        "title" to agent.title,
    )

    /**
     * A session's row; [projects] names the folder it ran in, as the apps'
     * rows do, and [resting] is what the screen of its agent, at rest, says.
     */
    fun session(
        session: AgentSession,
        live: HerdrAgent?,
        projects: Map<String, String> = emptyMap(),
        resting: AgentRestingScreen? = null,
    ): Map<String, Any?> = mapOf(
        "id" to session.id,
        "title" to session.displayTitle,
        "cwd" to session.cwd,
        "project" to if (session.hasProject) projects[session.projectKey] else null,
        "mtime" to session.mtime,
        "size" to session.size,
        "details" to !session.needsDetails,
    ) + liveRow(live, resting)

    /** A running agent whose log is not listed, by the id the page opens it with. */
    fun otherAgent(id: String, agent: HerdrAgent, resting: AgentRestingScreen?): Map<String, Any?> = mapOf(
        "id" to id,
        "title" to agent.sessionTitle,
        "folder" to agent.cwd?.let(AgentPath::lastComponent),
    ) + liveRow(agent, resting)

    /**
     * The agent's state on a list row, as the apps word it: a Codex waiting at
     * a picker Herdr reads as idle shows as waiting, and one that ended its
     * turn shows how much it still runs in the background.
     */
    fun liveRow(agent: HerdrAgent?, resting: AgentRestingScreen?): Map<String, Any?> {
        if (agent == null) return mapOf("live" to null)
        val atRest = agent.status.acceptsPrompt
        val asking = atRest && resting?.asking == true
        return mapOf(
            "live" to (if (asking) HerdrAgentStatus.BLOCKED else agent.status).rawValue,
            "background" to (resting?.background ?: 0).takeIf { atRest && !asking && it > 0 },
        )
    }

    /**
     * What a new session can start with: the permission modes, models and
     * efforts [kind] takes, the efforts by model where they differ (Codex's
     * and Grok Build's come from the list each keeps, [codex]). The page
     * words them; a Codex or Grok model carries the name and summary its
     * list gives it.
     */
    fun startChoices(kind: AgentKind, codex: CodexModelCatalog?): Map<String, Any?> {
        val models = AgentStartOptions.models(kind, codex)
        val listed = kind == AgentKind.CODEX || kind == AgentKind.GROK
        return mapOf(
            "modes" to AgentStartOptions.modes(kind),
            "models" to models.map { slug ->
                if (listed) {
                    mapOf("id" to slug, "title" to CodexModelCatalog.displayName(slug, codex), "detail" to codex?.model(slug)?.summary)
                } else {
                    mapOf("id" to slug)
                }
            },
            "efforts" to (listOf<String?>(null) + models).associate { (it ?: "") to AgentStartOptions.efforts(kind, it, codex) },
        )
    }

    /**
     * The folders a new session can start in, newest first: the newest 30 the
     * agent has worked in, and [keep] wherever it comes, for a project New
     * session was opened from.
     */
    fun projects(sessions: List<AgentSession>, keep: String? = null): List<Map<String, Any?>> {
        val known = AgentSessionScan.projects(sessions).filter { it.cwd != null }
        val shown = known.take(30) + known.drop(30).filter { it.cwd == keep }.take(1)
        return shown.map { mapOf("name" to it.name, "cwd" to it.cwd) }
    }

    /**
     * The login's home folder, where the agent's folder sits. The Antigravity
     * CLI's is two folders down (`~/.gemini/antigravity-cli`), so the folder
     * above it is not home.
     */
    fun homeFolder(home: AgentHome): String {
        val suffix = "/" + home.kind.folderName
        return if (home.path.endsWith(suffix)) home.path.removeSuffix(suffix).ifEmpty { "/" } else AgentPath.deletingLastComponent(home.path)
    }

    /**
     * Each project's name by its key. A session whose log is not read yet
     * takes the name its folder's newest read log gave.
     */
    fun projectNames(sessions: List<AgentSession>): Map<String, String> =
        AgentSessionScan.projects(sessions).associate { it.key to it.name }

    /** A project's row: its name, folder, how many sessions ran there and when the newest last changed. */
    fun project(project: AgentProject): Map<String, Any?> = mapOf(
        "key" to project.key,
        "name" to project.name,
        "cwd" to project.cwd,
        "count" to project.sessions.size,
        "mtime" to project.latest,
    )

    /**
     * What a Codex slash command sent from the page printed, which its log
     * never holds: [command] went after the first [after] entries.
     */
    data class CommandOutput(val after: Int, val command: String, val text: String)

    /**
     * The log with what Codex's slash commands printed where they were sent:
     * the command as the person's message, its output as a note, as Claude
     * Code's own commands show and as the apps show them.
     */
    fun withCommandOutputs(entries: List<SessionTranscript.Entry>, outputs: List<CommandOutput>): List<SessionTranscript.Entry> {
        if (outputs.isEmpty()) return entries
        val out = entries.toMutableList()
        for (output in outputs.asReversed()) {
            out.addAll(
                output.after.coerceIn(0, out.size),
                listOf(SessionTranscript.Entry(Kind.User, output.command), SessionTranscript.Entry(Kind.Note, output.text)),
            )
        }
        return out
    }

    /** The conversation as rows: each run of tool calls is one, folded the way Claude Code folds it. */
    fun items(entries: List<SessionTranscript.Entry>): List<Map<String, Any?>> {
        val items = ArrayList<Map<String, Any?>>()
        var index = 0
        while (index < entries.size) {
            if (isTool(entries[index])) {
                val start = index
                while (index < entries.size && isTool(entries[index])) index++
                val run = entries.subList(start, index)
                items += mapOf(
                    "t" to "tools",
                    "summary" to TranscriptFold.summary(run),
                    "failed" to TranscriptFold.failedCount(run),
                    "steps" to run.map(::entry),
                )
                continue
            }
            items += entry(entries[index])
            index++
        }
        return items
    }

    fun entry(entry: SessionTranscript.Entry): Map<String, Any?> {
        val kind = entry.kind
        val fields = LinkedHashMap<String, Any?>()
        when (kind) {
            Kind.User -> fields["t"] = "user"
            Kind.Assistant -> {
                fields["t"] = "assistant"
                fields["blocks"] = blocks(entry.text)
            }
            Kind.Thinking -> fields["t"] = "thinking"
            Kind.Note -> fields["t"] = "note"
            is Kind.Tool -> {
                fields["t"] = "call"
                fields["name"] = kind.name
            }
            is Kind.ToolResult -> {
                fields["t"] = "result"
                if (kind.failed) fields["failed"] = true
            }
            is Kind.Compacted -> {
                fields["t"] = "compacted"
                fields["automatic"] = kind.automatic
            }
            is Kind.Turn -> {
                fields["t"] = "turn"
                kind.atMillis?.let { fields["at"] = it }
            }
        }
        fields["text"] = entry.text
        entry.mark?.let { fields["mark"] = it }
        entry.reply?.let { reply ->
            reply.atMillis?.let { fields["at"] = it }
            reply.model?.let { fields["model"] = AgentModelName.display(it) }
        }
        return fields
    }

    /**
     * What the log says about the run: the model and effort of the latest
     * answer and the mode, with a line in the words XFiles' apps use
     * ("Opus 5.5 · Effort: High · Manual").
     */
    fun run(transcript: SessionTranscript): Map<String, Any?> {
        val run = transcript.run
        val words = listOfNotNull(
            run.model?.let(AgentModelName::display),
            run.effort?.let { "Effort: " + it.replaceFirstChar(Char::uppercaseChar) },
            run.permissionMode?.let { modeWords[it] ?: it },
        )
        return mapOf(
            "model" to run.model,
            // As the apps name it: "Opus 5.5", "GPT-6-Luna".
            "modelName" to run.model?.let(AgentModelName::display),
            "effort" to run.effort,
            "mode" to run.permissionMode,
            "label" to words.joinToString(" · ").ifEmpty { null },
        )
    }

    /** Claude Code's modes as its footer names them; Claude Code takes "default" for Manual. */
    private val modeWords = mapOf(
        "default" to "Manual",
        "acceptEdits" to "Accept edits",
        "plan" to "Plan",
        "auto" to "Auto",
        "bypassPermissions" to "Bypass permissions",
    )

    fun blocks(text: String): List<Map<String, Any?>> = MarkdownDocument.parse(text).map { block ->
        when (block) {
            is MarkdownBlock.Heading -> mapOf("b" to "h", "level" to block.level, "runs" to runs(block.text))
            is MarkdownBlock.Paragraph -> mapOf("b" to "p", "runs" to runs(block.text))
            is MarkdownBlock.ListItem -> {
                val fields = linkedMapOf<String, Any?>("b" to "li", "depth" to block.depth)
                when (val marker = block.marker) {
                    MarkdownBlock.Marker.Bullet -> fields["marker"] = "•"
                    is MarkdownBlock.Marker.Ordered -> fields["marker"] = marker.number
                    is MarkdownBlock.Marker.Task -> fields["checked"] = marker.checked
                }
                fields["runs"] = runs(block.text)
                fields
            }
            is MarkdownBlock.Code -> mapOf("b" to "code", "lang" to block.language, "text" to block.text)
            is MarkdownBlock.Quote -> mapOf("b" to "quote", "runs" to runs(block.text))
            MarkdownBlock.Rule -> mapOf("b" to "hr")
            is MarkdownBlock.Table -> mapOf(
                "b" to "table",
                "header" to block.header.map(::runs),
                "rows" to block.rows.map { row -> row.map(::runs) },
            )
        }
    }

    /** Styled runs; a link is kept only where the page may open it (web and mail). */
    fun runs(text: String): List<Map<String, Any?>> = MarkdownInline.runs(text).map { run ->
        val fields = linkedMapOf<String, Any?>("text" to run.text)
        if (run.strong) fields["s"] = true
        if (run.emphasis) fields["e"] = true
        if (run.code) fields["c"] = true
        if (run.strike) fields["x"] = true
        run.link?.takeIf(MarkdownInline::isOpenable)?.let { fields["href"] = it }
        fields
    }

    fun kind(raw: String): AgentKind? = AgentKind.fromRawValue(raw)

    private fun isTool(entry: SessionTranscript.Entry): Boolean = entry.kind is Kind.Tool || entry.kind is Kind.ToolResult
}
