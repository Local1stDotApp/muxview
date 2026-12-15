package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.CodexUserText
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.util.Locale

/** One session log in an agent's home folder. */
data class AgentSession(
    /** The agent's session id: the uuid in the log's file name. */
    val id: String,
    val agent: AgentKind,
    /** Absolute path of the log on the server; for a session kept in several files, the newest one. */
    val path: String,
    /**
     * When the log last changed, in seconds since 1970 as `stat` prints them
     * (a `Date` in the Swift original, which holds the same number).
     */
    val mtime: Double,
    val size: Long,
    /**
     * The agent's own title for the session: Claude Code writes it into the
     * log, Codex keeps it in its thread index (`session_index.jsonl`).
     */
    val title: String? = null,
    /** What the person last asked; stands in for a missing title. */
    val lastPrompt: String? = null,
    /** What the person asked first; stands in for a missing Codex title. */
    val firstPrompt: String? = null,
    /** The folder the session ran in. */
    val cwd: String? = null,
    /**
     * The log itself has been read for the fields above. Until it changes,
     * a list read again takes them over instead of asking the server.
     */
    val detailsLoaded: Boolean = false,
    /**
     * The session's earlier files, oldest first. Codex's desktop app starts
     * a new file each time it opens a thread again
     * (`rollout-<time>-<id>_<file id>.jsonl`), and only the new turns go in it.
     */
    val earlierParts: List<String> = emptyList(),
) {
    /** Every file of the session, oldest first: read in this order, they are the whole conversation. */
    val parts: List<String> get() = earlierParts + path

    /**
     * The file a list reads for the session's details. The first prompt is
     * at the top of the session's first file; Claude Code's title and last
     * prompt are at the end of its only one.
     */
    val detailPath: String get() = earlierParts.firstOrNull() ?: path

    /** The folder that holds the log. Claude Code keeps one per project. */
    val folder: String get() = AgentPath.deletingLastComponent(path)

    /**
     * Groups sessions into projects: the working folder when known, else the
     * log's own folder (Claude Code names it after the working folder; Grok
     * names the folder of a working folder's sessions after it).
     */
    val projectKey: String
        get() = when (agent) {
            AgentKind.CLAUDE -> folder
            AgentKind.GROK -> cwd ?: AgentPath.deletingLastComponent(folder)
            AgentKind.CODEX, AgentKind.AGY -> cwd ?: folder
        }

    /**
     * Whether the session belongs to a project. Codex files its logs by the
     * day they started and the Antigravity CLI by conversation, so without
     * the working folder there is no project. Grok names the folder of a
     * working folder's sessions after it.
     */
    val hasProject: Boolean get() = agent == AgentKind.CLAUDE || agent == AgentKind.GROK || cwd != null

    /**
     * Whether a list still has to read the log: a Codex session that Codex
     * named, with its folder known, needs nothing more from it. Grok and the
     * Antigravity CLI keep their titles beside the log.
     */
    val needsDetails: Boolean
        get() = !detailsLoaded && (agent != AgentKind.CODEX || title == null || cwd == null)

    /** The first line of the title or prompt, short enough for a list row. */
    val displayTitle: String?
        get() {
            for (candidate in listOf(title, lastPrompt, firstPrompt)) {
                if (candidate == null) continue
                // Codex's apps put the files, open tabs or review guidelines
                // that came with a message above what was typed.
                val text = if (agent == AgentKind.CODEX) CodexUserText.request(candidate) else candidate
                val line = AgentText.lines(text)
                    .map(AgentText::trimSpaces)
                    .firstOrNull { it.isNotEmpty() }
                if (line != null) return AgentText.prefix(line, 120)
            }
            return null
        }

    companion object {
        /** Foundation's `Date.distantPast` (1 January 0001), for a time nobody knows. */
        const val DISTANT_PAST: Double = -62_135_769_600.0
    }
}

/** A working folder and the sessions that ran in it. */
data class AgentProject(
    val key: String,
    /** The working folder on the server, when a session's log named it. */
    val cwd: String?,
    val name: String,
    val sessions: List<AgentSession>,
) {
    val id: String get() = key

    val latest: Double get() = sessions.firstOrNull()?.mtime ?: AgentSession.DISTANT_PAST
}

/**
 * Finds session logs with two `exec` calls instead of reading the logs over
 * SFTP: logs run to tens of megabytes, and a list needs one line from each.
 */
object AgentSessionScan {
    const val DONE_MARKER = "xf-done"

    /**
     * Lists every log with its modification time and size.
     * `stat` has no portable format flag, so GNU and BSD are both spelled out.
     * Plain `sh`: a zsh login shell ends the script when a glob matches
     * nothing, as in a Codex folder that has no sessions yet.
     *
     * One `stat` takes all the logs: `xargs` splits a list longer than the
     * server takes in one command. Grok and the Antigravity CLI keep each
     * session in a folder of its own, and a `stat` for each folder took
     * seconds for a thousand sessions on a Mac, against a tenth of a
     * second for one `stat`.
     */
    fun listCommand(home: AgentHome): String = AgentShell.posix(listScript(home))

    /**
     * [listCommand]'s lines, for [AgentRemote.runPacked]: a server with
     * thousands of sessions lists a few hundred kilobytes, a tenth of that packed.
     */
    fun listScript(home: AgentHome): List<String> {
        val glob = home.kind.sessionDirGlob
        val file = home.kind.sessionFileGlob
        return listOf(
            "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
            $$"""if stat -c %Y . >/dev/null 2>&1; then printf '%s\0' $${glob}$${file} | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '%s\0' $${glob}$${file} | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi""",
            "echo $DONE_MARKER",
        )
    }

    /** Newest first, one entry per session. Null when the listing did not finish. */
    fun parseList(output: String, home: AgentHome): List<AgentSession>? {
        val sessions = ArrayList<AgentSession>()
        var complete = false
        for (raw in AgentText.lines(output)) {
            val line = raw.trim('\r', ' ')
            if (line == DONE_MARKER) {
                complete = true
                continue
            }
            if (!line.startsWith("xf-s ")) continue
            val parts = fields(line.substring("xf-s ".length), maxSplits = 2)
            if (parts.size != 3) continue
            val seconds = seconds(parts[0]) ?: continue
            val size = size(parts[1]) ?: continue
            val relative = parts[2]
            val id = sessionId(relative, home.kind) ?: continue
            var cwd: String? = null
            if (home.kind == AgentKind.GROK) {
                val folders = relative.split('/').filter { it.isNotEmpty() }
                if (folders.size >= 3) cwd = grokFolder(folders[folders.size - 3])
            }
            sessions.add(
                AgentSession(
                    id = id,
                    agent = home.kind,
                    path = AgentPath.appending(home.path, relative),
                    mtime = seconds,
                    size = size,
                    cwd = cwd,
                ),
            )
        }
        if (!complete) return null
        val joined = if (home.kind == AgentKind.CODEX) joiningParts(sessions) else onePerId(sessions)
        return joined.sortedWith(compareByDescending<AgentSession> { it.mtime }.thenByDescending { it.id })
    }

    /**
     * One entry per Claude Code session. A session continued from another folder can leave a log
     * with the same id in a second project folder; the list keeps the newest one that holds
     * anything (two rows of one session also broke the list, whose rows are keyed by session).
     */
    internal fun onePerId(files: List<AgentSession>): List<AgentSession> =
        files.groupBy { it.id }.values.map { group ->
            group.maxWith(compareBy<AgentSession>({ it.size > 0 }, { it.mtime }, { it.path }))
        }

    /**
     * One session per Codex thread: its files in the order their names give
     * (the time each began), the newest as the session's own log.
     */
    internal fun joiningParts(files: List<AgentSession>): List<AgentSession> {
        val byId = LinkedHashMap<String, MutableList<AgentSession>>()
        for (file in files) byId.getOrPut(file.id) { ArrayList() }.add(file)
        return byId.map { (id, group) ->
            val parts = group.sortedWith(compareBy({ AgentPath.lastComponent(it.path) }, { it.path }))
            val newest = parts.last()
            if (parts.size == 1) {
                newest
            } else {
                AgentSession(
                    id = id,
                    agent = newest.agent,
                    path = newest.path,
                    mtime = parts.maxOf { it.mtime },
                    size = newest.size,
                    earlierParts = parts.dropLast(1).map { it.path },
                )
            }
        }
    }

    /**
     * The session a log belongs to, from its path under the agent's folder:
     * its file name for Claude Code and Codex; for Grok
     * (`sessions/<folder>/<uuid>/chat_history.jsonl`) and the Antigravity CLI
     * (`brain/<uuid>/.system_generated/logs/transcript_full.jsonl`), the
     * session's folder. A Grok subagent's session (it works in a folder Grok
     * makes for it, `~/.grok/worktrees/…/subagent-…`) is the work of the
     * session that started it, and Grok lists it under that one.
     */
    internal fun sessionId(relativePath: String, kind: AgentKind): String? {
        val parts = relativePath.split('/').filter { it.isNotEmpty() }
        return when (kind) {
            AgentKind.CLAUDE, AgentKind.CODEX -> sessionId(parts.lastOrNull() ?: relativePath)
            AgentKind.GROK -> {
                if (parts.size < 3 || parts[parts.size - 1] != kind.sessionFileGlob) return null
                val folder = grokFolder(parts[parts.size - 3])
                if (folder != null && isGrokSubagentFolder(folder)) return null
                uuid(parts[parts.size - 2])
            }
            AgentKind.AGY -> {
                val at = parts.indexOf("brain")
                if (at < 0 || at + 1 >= parts.size) return null
                uuid(parts[at + 1])
            }
        }
    }

    internal fun uuid(text: String): String? = if (uuid.matches(text)) text.lowercase(Locale.ROOT) else null

    /**
     * The working folder Grok names a folder of sessions after: the path,
     * percent-encoded (`%2FUsers%2Fdev%2Fapp`).
     */
    fun grokFolder(encoded: String): String? {
        val path = AgentPath.percentDecoded(encoded) ?: return null
        return if (path.startsWith("/")) path else null
    }

    internal fun isGrokSubagentFolder(path: String): Boolean =
        path.contains("/.grok/worktrees/") && AgentPath.lastComponent(path).startsWith("subagent-")

    /**
     * `<uuid>.jsonl` for Claude Code, `rollout-<time>-<uuid>.jsonl` for Codex
     * (`rollout-<time>-<uuid>_<uuid>.jsonl` for a later file of the same
     * thread; the first uuid is the thread's). Subagent logs
     * (`agent-….jsonl`) are not sessions of their own.
     */
    internal fun sessionId(fileName: String): String? {
        var stem = AgentPath.deletingExtension(fileName)
        if (stem.startsWith("rollout-")) {
            val mark = stem.lastIndexOf('_')
            if (mark >= 0) stem = stem.substring(0, mark)
        }
        if (stem.length < 36) return null
        val tail = stem.substring(stem.length - 36)
        if (!uuid.matches(tail)) return null
        if (stem.length == 36) return tail.lowercase(Locale.ROOT)
        return if (stem.startsWith("rollout-")) tail.lowercase(Locale.ROOT) else null
    }

    /** The id, the tag, two length bytes and a URI up to 1 KB. */
    internal const val WORKSPACE_BYTES = 36 + 1 + 2 + 1024

    data class Detail(
        val title: String? = null,
        val lastPrompt: String? = null,
        val firstPrompt: String? = null,
        val cwd: String? = null,
    )

    /** Details are keyed by the file they were read from, [AgentSession.detailPath]. */
    fun apply(details: Map<String, Detail>, to: List<AgentSession>): List<AgentSession> = to.map { session ->
        val detail = details[session.detailPath] ?: return@map session
        session.copy(
            detailsLoaded = true,
            title = detail.title?.takeIf { it.isNotEmpty() } ?: session.title,
            lastPrompt = detail.lastPrompt?.takeIf { it.isNotEmpty() } ?: session.lastPrompt,
            firstPrompt = detail.firstPrompt?.takeIf { it.isNotEmpty() } ?: session.firstPrompt,
            cwd = detail.cwd?.takeIf { it.isNotEmpty() } ?: session.cwd,
        )
    }

    // Codex's own records

    /**
     * What Codex records about its sessions besides the logs' names. Its
     * logs sit in a folder per day, so the folder says nothing about the
     * project: each log's first line, the session's own record, names the
     * working folder and says whether a subagent wrote the log. The names
     * Codex shows for its threads are in its thread index.
     */
    data class CodexIndex(
        /** Working folder by log path, relative to the home folder. */
        val cwd: Map<String, String> = emptyMap(),
        /**
         * Logs written by subagents, by relative path. They are work done
         * inside another session, and Codex shows them under that one.
         */
        val subagents: Set<String> = emptySet(),
        /** Thread names by session id. */
        val names: Map<String, String> = emptyMap(),
    )

    internal const val NAMES_MARKER = "xf-names"

    /**
     * The session a Codex started a moment ago in [cwd] writes: the newest
     * such log (its name starts with its start time) that is not a
     * subagent's and not one another agent is known to run.
     */
    fun newCodexSession(index: CodexIndex, cwd: String, excluding: Set<String>, bornAfter: Double? = null): String? {
        fun folder(path: String) = if (path.length > 1 && path.endsWith("/")) path.dropLast(1) else path
        val wanted = folder(cwd)
        return index.cwd.mapNotNull { (path, logCwd) ->
            if (folder(logCwd) != wanted || path in index.subagents) return@mapNotNull null
            val name = path.substringAfterLast('/')
            val id = sessionId(name) ?: return@mapNotNull null
            if (id in excluding) return@mapNotNull null
            // [bornAfter] (server time): a thread begun earlier is not the one; a
            // `/new` makes its thread when it is typed, and its log at the first
            // message. A thread whose id carries no time is not ruled out.
            val born = CodexNewSession.startTime(id)
            if (bornAfter != null && born != null && born < bornAfter) null else name to id
        }.maxByOrNull { it.first }?.second
    }

    /**
     * Working folders and names from Codex's records; subagents' logs leave
     * the list, as Codex itself lists them under the session they worked for.
     */
    fun apply(index: CodexIndex, to: List<AgentSession>, home: AgentHome): List<AgentSession> {
        val prefix = if (home.path.endsWith("/")) home.path else home.path + "/"
        return to.mapNotNull { session ->
            val relative = if (session.path.startsWith(prefix)) session.path.substring(prefix.length) else session.path
            if (relative in index.subagents) return@mapNotNull null
            session.copy(
                cwd = index.cwd[relative] ?: session.cwd,
                title = index.names[session.id] ?: session.title,
            )
        }
    }

    /**
     * Decodes `"key":"value"`. `cut` may have ended the value mid-string, so
     * a broken tail is dropped until what is left decodes.
     */
    internal fun jsonValue(line: String, key: String): String? {
        val prefix = "\"$key\":"
        if (!line.startsWith(prefix)) return null
        // Claude Code writes compact JSON; another writer may put a space after the colon.
        var literal = AgentText.trimSpaces(line.substring(prefix.length))
        if (!literal.startsWith("\"")) return null
        decode(literal)?.let { return it }
        // `cut` counts bytes in a C locale and can split a character.
        while (literal.endsWith('�')) literal = literal.dropLast(1)
        // Cut short: close the string, backing off over a split escape.
        for (attempt in 0 until 8) {
            val shorter = AgentText.dropLast(literal)
            if (shorter.isEmpty()) continue
            decode(literal + "\"")?.let { return "$it…" }
            literal = shorter
        }
        return null
    }

    private fun decode(literal: String): String? {
        val items = try {
            (Json.parse("[$literal]") as? JsonVal.Arr)?.items
        } catch (_: Exception) {
            null
        } ?: return null
        if (items.any { it !is JsonVal.Str }) return null
        val value = (items.firstOrNull() as? JsonVal.Str)?.value ?: return null
        // Foundation refuses half of a surrogate pair (an escape `cut` split);
        // the codec lets it through, so it is turned away here.
        return value.takeUnless(::hasLoneSurrogate)
    }

    private fun hasLoneSurrogate(text: String): Boolean {
        var index = 0
        while (index < text.length) {
            val ch = text[index]
            if (ch.isHighSurrogate()) {
                if (index + 1 >= text.length || !text[index + 1].isLowSurrogate()) return true
                index += 2
            } else if (ch.isLowSurrogate()) {
                return true
            } else {
                index += 1
            }
        }
        return false
    }

    /**
     * Swift's `split(separator: " ", maxSplits:)`: empty fields are skipped,
     * and after the last split the rest is kept whole, spaces included (a
     * file name may hold them).
     */
    private fun fields(text: String, maxSplits: Int): List<String> {
        val result = ArrayList<String>()
        var start = 0
        var index = 0
        while (index < text.length) {
            if (text[index] != ' ') {
                index += 1
                continue
            }
            val appended = index > start
            if (appended) result.add(text.substring(start, index))
            index += 1
            start = index
            if (appended && result.size == maxSplits) break
        }
        if (start < text.length) result.add(text.substring(start))
        return result
    }

    private val decimal = Regex("""[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?""")
    private val integer = Regex("""[+-]?\d+""")
    private val uuid = Regex("""[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}""")

    /** Only what `stat` prints: Kotlin's own parser would also take `1d` or ` 1`. */
    private fun seconds(text: String): Double? = if (decimal.matches(text)) text.toDoubleOrNull() else null

    private fun size(text: String): Long? = if (integer.matches(text)) text.toLongOrNull() else null

    // Projects

    /**
     * Sessions by project, newest project first. A Codex session whose
     * working folder is not known is in none: its log's folder is a day.
     */
    fun projects(sessions: List<AgentSession>): List<AgentProject> {
        val groups = LinkedHashMap<String, MutableList<AgentSession>>()
        for (session in sessions) {
            if (!session.hasProject) continue
            groups.getOrPut(session.projectKey) { ArrayList() }.add(session)
        }
        return groups.map { (key, members) ->
            val cwd = members.firstNotNullOfOrNull { it.cwd }
            AgentProject(
                key = key,
                cwd = cwd,
                name = projectName(cwd = cwd, key = key),
                sessions = members,
            )
        }
    }

    /**
     * The working folder's name. Claude Code's folder name is the path with
     * every separator turned into a dash, which cannot be turned back, so
     * without a known path the whole encoded name is shown.
     */
    fun projectName(cwd: String?, key: String): String {
        if (!cwd.isNullOrEmpty()) {
            val name = AgentPath.lastComponent(cwd)
            return name.ifEmpty { cwd }
        }
        val folder = AgentPath.lastComponent(key)
        return if (folder.startsWith("-")) folder.substring(1) else folder
    }
}

/** Joins the logs with what Herdr says is running right now. */
object AgentLiveMatch {
    data class Result(
        /** Running agents by the id of the session they are in. */
        val bySession: Map<String, HerdrAgent> = emptyMap(),
        /** Running agents whose log could not be told apart. */
        val unmatched: List<HerdrAgent> = emptyList(),
    )

    fun match(sessions: List<AgentSession>, agents: List<HerdrAgent>, kind: AgentKind): Result {
        val bySession = LinkedHashMap<String, HerdrAgent>()
        val unmatched = ArrayList<HerdrAgent>()
        val known = LinkedHashMap<String, AgentSession>()
        for (session in sessions) known.putIfAbsent(session.id, session)
        for (agent in agents) {
            if (agent.kind != kind) continue
            val sessionId = agent.sessionId?.lowercase(Locale.ROOT)
            if (sessionId != null) {
                // The log may not be listed yet (a session started seconds
                // ago); the id is still the truth.
                bySession[sessionId] = agent
                continue
            }
            val pathId = agent.sessionPath?.let { AgentSessionScan.sessionId(AgentPath.lastComponent(it)) }
            if (pathId != null) {
                bySession[pathId] = agent
                continue
            }
            // No integration hook: Herdr knows the folder and the title only.
            // Claude Code shows the session title as its terminal title, so
            // folder plus title picks out one log; anything less is a guess.
            val candidates = known.values.filter { session ->
                bySession[session.id] == null &&
                    agent.cwd != null && session.cwd == agent.cwd &&
                    agent.title != null && session.title == agent.title
            }
            if (candidates.size == 1) {
                bySession[candidates[0].id] = agent
            } else {
                unmatched.add(agent)
            }
        }
        return Result(bySession = bySession, unmatched = unmatched)
    }
}

/**
 * The few `NSString` path methods the Swift original leans on, `/` only, as on
 * a server. Like them, the results have no doubled or trailing slashes.
 */
object AgentPath {
    fun lastComponent(path: String): String {
        val clean = standardized(path)
        return if (clean == "/") clean else clean.substring(clean.lastIndexOf('/') + 1)
    }

    fun deletingLastComponent(path: String): String {
        val clean = standardized(path)
        val slash = clean.lastIndexOf('/')
        if (slash < 0) return ""
        return standardized(clean.substring(0, slash + 1))
    }

    /**
     * A leading dot is a hidden file's name, not the start of an extension,
     * and Foundation takes neither nothing nor text with a space for one.
     */
    fun deletingExtension(path: String): String {
        val clean = standardized(path)
        val dot = clean.lastIndexOf('.')
        val isExtension = dot > clean.lastIndexOf('/') + 1 && dot < clean.length - 1 && clean.indexOf(' ', dot) < 0
        return if (isExtension) clean.substring(0, dot) else clean
    }

    /**
     * Foundation's `removingPercentEncoding`: null for a `%` without two hex
     * digits, or bytes that are not UTF-8.
     */
    fun percentDecoded(text: String): String? {
        if ('%' !in text) return text
        val out = java.io.ByteArrayOutputStream(text.length)
        var at = 0
        while (at < text.length) {
            val char = text[at]
            if (char == '%') {
                if (at + 2 >= text.length) return null
                val high = hexDigit(text[at + 1])
                val low = hexDigit(text[at + 2])
                if (high < 0 || low < 0) return null
                out.write((high shl 4) or low)
                at += 3
            } else {
                val end = if (Character.isHighSurrogate(char) && at + 1 < text.length) at + 2 else at + 1
                out.write(text.substring(at, end).encodeToByteArray())
                at = end
            }
        }
        return try {
            Charsets.UTF_8.newDecoder()
                .onMalformedInput(java.nio.charset.CodingErrorAction.REPORT)
                .onUnmappableCharacter(java.nio.charset.CodingErrorAction.REPORT)
                .decode(java.nio.ByteBuffer.wrap(out.toByteArray()))
                .toString()
        } catch (error: java.nio.charset.CharacterCodingException) {
            null
        }
    }

    /** An ASCII hex digit's value; -1 for anything else. */
    fun hexDigit(char: Char): Int = when (char) {
        in '0'..'9' -> char - '0'
        in 'a'..'f' -> char - 'a' + 10
        in 'A'..'F' -> char - 'A' + 10
        else -> -1
    }

    fun appending(path: String, component: String): String = when {
        path.isEmpty() -> standardized(component)
        component.isEmpty() -> standardized(path)
        else -> standardized("$path/$component")
    }

    private val slashes = Regex("/{2,}")

    private fun standardized(path: String): String {
        val single = path.replace(slashes, "/")
        return if (single.length > 1 && single.endsWith("/")) single.dropLast(1) else single
    }
}
