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

    /**
     * Looks for one session's log, e.g. one that started a moment ago.
     * Prints the same lines as [listCommand]; for Codex, one per file.
     */
    fun findCommand(home: AgentHome, sessionId: String): String {
        val id = AgentText.characters(sessionId)
            .filter { AgentText.isAsciiAlphanumeric(it) || it == "-" }
            .joinToString("")
        val glob = home.kind.sessionDirGlob
        val files = when (home.kind) {
            AgentKind.CLAUDE -> "$glob$id.jsonl"
            AgentKind.CODEX -> "${glob}rollout-*-$id.jsonl ${glob}rollout-*-${id}_*.jsonl"
            AgentKind.GROK -> "sessions/*/$id/${home.kind.sessionFileGlob}"
            AgentKind.AGY -> "brain/$id/.system_generated/logs/${home.kind.sessionFileGlob}"
        }
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
                $$"""if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" $${files} 2>/dev/null; else stat -f "xf-s %m %z %N" $${files} 2>/dev/null; fi""",
                "echo $DONE_MARKER",
            ),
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

    /**
     * The logs worth a second look: the newest ones, plus the newest of each
     * project so every project learns its working folder.
     */
    fun detailCandidates(sessions: List<AgentSession>, newest: Int = 60, limit: Int = 160): List<AgentSession> {
        val picked = ArrayList(sessions.take(newest))
        val seenProjects = picked.mapTo(HashSet()) { it.projectKey }
        for (session in sessions.drop(newest)) {
            if (picked.size >= limit) continue
            if (seenProjects.add(session.projectKey)) picked.add(session)
        }
        return picked
    }

    /**
     * Pulls the title, the last prompt and the working folder out of each
     * log with `grep`, so the server reads the files and sends back a line.
     *
     * The agent writes the title and the last prompt again after every turn,
     * so they are looked for in the end of the file only: a full pass over
     * 40 logs (670 MB) took 16 s with BSD grep, the tails about one.
     * The working folder is in the first lines, and `-m 1` stops there.
     */
    fun detailCommand(paths: List<String>, kind: AgentKind = AgentKind.CLAUDE): String {
        val files = paths.joinToString(" ", transform = AgentShell::quote)
        val string = """"(\\.|[^"\\])*""""
        val title = when (kind) {
            AgentKind.GROK, AgentKind.AGY -> return outsideLogDetailCommand(files, kind)
            // Claude Code repeats its title and the last prompt after each turn.
            // One pass per key: after a few short turns the last lines are all
            // prompts, and a shared `tail` would drop the title.
            AgentKind.CLAUDE ->
                $$"""; tail -c $${TAIL_BYTES} "$f" 2>/dev/null | LC_ALL=C grep -E -o '"aiTitle": ?$${string}' | tail -n 1 | cut -c1-600""" +
                    $$"""; tail -c $${TAIL_BYTES} "$f" 2>/dev/null | LC_ALL=C grep -E -o '"lastPrompt": ?$${string}' | tail -n 1 | cut -c1-600"""
            // Codex keeps its titles outside the log (see [codexIndexCommand]);
            // this is for a thread it has not named. The first thing typed is
            // near the top, as `user_message` in older logs and as a
            // `UserMessage` item in newer ones; the lines before it hold the
            // model's instructions. Codex's apps put attached files or review
            // guidelines above the request, so that part goes before `cut`.
            AgentKind.CODEX -> {
                val legacy = """user_message",("client_id":"[^"]*",)?"message""""
                val item = """UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text""""
                $$"""; head -n $${CODEX_HEAD_LINES} "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '"type":"($${legacy}|$${item}): ?$${string}'""" +
                    $$""" | sed -E -e 's/^.*"(message|text)": ?"/"firstPrompt":"/' -e 's/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/' | cut -c1-600"""
            }
        }
        return AgentShell.login(
            listOf(
                $$"""for f in $${files}; do echo "xf-f $f"""" +
                    title +
                    $$"""; LC_ALL=C grep -E -o -m 1 '"cwd": ?$${string}' "$f" 2>/dev/null | cut -c1-1200""" +
                    "; done",
                "echo $DONE_MARKER",
            ),
        )
    }

    /**
     * Grok keeps a session's title and working folder in `summary.json`
     * beside its log; the first thing typed is the first `<user_query>` in
     * the log, after the context Grok sends ahead of it.
     *
     * The Antigravity CLI keeps a conversation's title in
     * `annotations/<id>.pbtxt` (`title:"…"`), and its working folder only in
     * the conversation's SQLite database, as a protobuf record: the
     * conversation's id, then the folder's `file://` URI as a string field
     * (tag `:`, a length, the URI). The record is found with `grep -a` and
     * sent as hex (`xf-ws`), so no `sqlite3` is needed on the server; before
     * SQLite folds its journal in, the record is in the `-wal` file.
     *
     * Plain `sh`: only `grep`, `sed`, `od` and parameter expansion.
     */
    private fun outsideLogDetailCommand(files: String, kind: AgentKind): String {
        val string = """"(\\.|[^"\\])*""""
        val body = if (kind == AgentKind.GROK) {
            $$"""d=${f%/*}""" +
                $$"""; LC_ALL=C grep -E -o -m 1 '"session_summary": ?$${string}' "$d/summary.json" 2>/dev/null | head -n 1 | sed -E 's/^"session_summary": ?/"aiTitle":/' | cut -c1-600""" +
                $$"""; LC_ALL=C grep -E -o -m 1 '"cwd": ?$${string}' "$d/summary.json" 2>/dev/null | head -n 1 | cut -c1-1200""" +
                $$"""; LC_ALL=C grep -E -o -m 1 '"text": ?"<user_query>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"text": ?"<user_query>(\\n)?/"firstPrompt":"/' | cut -c1-600"""
        } else {
            $$"""h=${f%/brain/*}; i=${f%/.system_generated/*}; i=${i##*/}""" +
                $$"""; head -c 2000 "$h/annotations/$i.pbtxt" 2>/dev/null | sed -n 's/^title: *"/xf-title "/p' | head -n 1 | cut -c1-600; echo""" +
                $$"""; LC_ALL=C grep -E -o -m 1 '"content": ?"<USER_REQUEST>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"content": ?"<USER_REQUEST>(\\n)?/"firstPrompt":"/' | cut -c1-600""" +
                $$"""; for x in "$h/conversations/$i.db" "$h/conversations/$i.db-wal"; do w=$(LC_ALL=C grep -a -o -m 1 "$i:..*" "$x" 2>/dev/null | head -c $${WORKSPACE_BYTES} | od -An -tx1 | tr -d ' \n'); [ -n "$w" ] && { echo "xf-ws $w"; break; }; done"""
        }
        return AgentShell.posix(
            listOf(
                $$"""for f in $${files}; do echo "xf-f $f"; $${body}; done""",
                "echo $DONE_MARKER",
            ),
        )
    }

    /** The id, the tag, two length bytes and a URI up to 1 KB. */
    internal const val WORKSPACE_BYTES = 36 + 1 + 2 + 1024

    /** Codex's own scanner looks this far for the first prompt. */
    internal const val CODEX_HEAD_LINES = 210

    /** On 60 real logs a 64 KB tail found every title a 2 MB tail found. */
    internal const val TAIL_BYTES = 256 * 1024

    data class Detail(
        val title: String? = null,
        val lastPrompt: String? = null,
        val firstPrompt: String? = null,
        val cwd: String? = null,
    )

    /**
     * Details by log path. Without the end marker the last log's lines may
     * be missing, so that log is left for another read.
     */
    fun parseDetails(output: String): Map<String, Detail> {
        val details = LinkedHashMap<String, Detail>()
        var current: String? = null
        var complete = false
        for (raw in AgentText.lines(output)) {
            val line = raw.trim('\r')
            if (line == DONE_MARKER) {
                complete = true
                continue
            }
            if (line.startsWith("xf-f ")) {
                val path = line.substring("xf-f ".length)
                current = path
                details[path] = Detail()
                continue
            }
            val path = current ?: continue
            val detail = details[path] ?: continue
            if (line.startsWith("xf-title ")) {
                // The Antigravity CLI's title, a protobuf text-format string.
                AgyRecords.textFormatString(line.substring("xf-title ".length))?.let { details[path] = detail.copy(title = it) }
                continue
            }
            if (line.startsWith("xf-ws ")) {
                if (detail.cwd == null) {
                    AgyRecords.workspace(line.substring("xf-ws ".length), path)?.let { details[path] = detail.copy(cwd = it) }
                }
                continue
            }
            details[path] = jsonValue(line, "aiTitle")?.let { detail.copy(title = it) }
                ?: jsonValue(line, "lastPrompt")?.let { detail.copy(lastPrompt = it) }
                ?: jsonValue(line, "firstPrompt")?.let { detail.copy(firstPrompt = requestOnly(it)) }
                // One log line can name the folder more than once; the first is the session's.
                ?: jsonValue(line, "cwd")?.takeIf { detail.cwd == null }?.let { detail.copy(cwd = it) }
                ?: detail
        }
        if (!complete) current?.let { details.remove(it) }
        return details
    }

    /**
     * A first prompt Grok or the Antigravity CLI wrapped in a tag, without
     * the closing tag and what followed it (the CLI's notes for the model).
     */
    internal fun requestOnly(value: String): String {
        var text = value
        for (tag in listOf("</user_query>", "</USER_REQUEST>")) {
            val end = text.indexOf(tag)
            if (end >= 0) text = text.substring(0, end)
        }
        return text.trim()
    }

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

    /**
     * Takes over what an earlier read found in logs that have not changed
     * since, so reading the list again asks the server only about the rest.
     */
    fun carry(known: Map<String, AgentSession>, into: List<AgentSession>): List<AgentSession> {
        if (known.isEmpty()) return into
        return into.map { session ->
            val old = known[session.path]
            if (old == null || !old.detailsLoaded || old.mtime != session.mtime || old.size != session.size) {
                return@map session
            }
            session.copy(
                // A Codex title is not in the log; Codex's index is read every time.
                title = if (session.agent != AgentKind.CODEX) old.title else session.title,
                lastPrompt = old.lastPrompt,
                firstPrompt = old.firstPrompt,
                cwd = old.cwd,
                detailsLoaded = true,
            )
        }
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

    /**
     * The thread index gains a line each time Codex names a thread; its
     * newest lines are enough for the sessions a list shows.
     */
    internal const val CODEX_NAME_LINES = 4000
    internal const val NAMES_MARKER = "xf-names"

    /**
     * The whole index in one `exec`. `head` labels each log's line with
     * `==> path <==`, and the extra `/dev/null` keeps the label when `find`
     * hands it a single log.
     */
    fun codexIndexCommand(home: AgentHome): String {
        val string = """"(\\.|[^"\\])*""""
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
                $$"""find sessions -type f -name 'rollout-*.jsonl' -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?$${string}|"source": ?\{"subagent"' | cut -c1-1200""",
                "echo $NAMES_MARKER",
                "tail -n $CODEX_NAME_LINES session_index.jsonl 2>/dev/null | cut -c1-1000",
                "echo $DONE_MARKER",
            ),
        )
    }

    /**
     * First lines of the Codex logs changed in the last [minutes], in the
     * format of [codexIndexCommand] without its names. Finds the log of a
     * Codex started a moment ago: it takes no session id at start, and
     * without Herdr's hook nothing reports one.
     */
    fun codexRecentCommand(home: AgentHome, minutes: Int): String {
        val string = """"(\\.|[^"\\])*""""
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
                $$"""echo "xf-now $(date +%s)"""",
                $$"""find sessions -type f -name 'rollout-*.jsonl' -mmin -$${maxOf(1, minutes)} -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?$${string}|"source": ?\{"subagent"' | cut -c1-1200""",
                "echo $DONE_MARKER",
            ),
        )
    }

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

    /** The server time [codexRecentCommand] printed first (`xf-now <seconds>`). */
    fun serverNow(output: String): Double? =
        AgentText.lines(output).firstOrNull { it.startsWith("xf-now ") }?.removePrefix("xf-now ")?.trim()?.toDoubleOrNull()

    /**
     * The name Codex gave one thread, e.g. one that started a moment ago.
     * Prints the same lines as the names part of [codexIndexCommand].
     */
    fun codexNameCommand(home: AgentHome, sessionId: String): String {
        val id = AgentText.characters(sessionId)
            .filter { AgentText.isAsciiAlphanumeric(it) || it == "-" }
            .joinToString("")
        return AgentShell.posix(
            listOf(
                "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
                "echo $NAMES_MARKER",
                "grep -F ${AgentShell.quote("\"$id\"")} session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000",
                "echo $DONE_MARKER",
            ),
        )
    }

    /** Null when the output did not reach the end marker. */
    fun parseCodexIndex(output: String): CodexIndex? {
        val cwd = LinkedHashMap<String, String>()
        val subagents = LinkedHashSet<String>()
        val names = LinkedHashMap<String, String>()
        var current: String? = null
        var inNames = false
        var complete = false
        for (raw in AgentText.lines(output)) {
            val line = raw.trim('\r')
            if (line == DONE_MARKER) {
                complete = true
                continue
            }
            if (line == NAMES_MARKER) {
                inNames = true
                continue
            }
            if (inNames) {
                // `{"id":…,"thread_name":…,"updated_at":…}`; a later line renames.
                val obj = try {
                    Json.parse(line) as? JsonVal.Obj
                } catch (_: Exception) {
                    null
                } ?: continue
                val id = (obj["id"] as? JsonVal.Str)?.value?.lowercase(Locale.ROOT)?.takeIf { it.isNotEmpty() } ?: continue
                val name = (obj["thread_name"] as? JsonVal.Str)?.value?.trim(AgentText::isSpaceOrNewline) ?: ""
                if (name.isEmpty()) names.remove(id) else names[id] = name
                continue
            }
            if (line.startsWith("==> ") && line.endsWith(" <==") && line.length > 8) {
                val path = line.substring(4, line.length - 4)
                current = if (path == "/dev/null") null else path
                continue
            }
            val path = current ?: continue
            if (line.startsWith("\"source\"")) {
                subagents.add(path)
            } else if (!cwd.containsKey(path)) {
                // The session's own folder comes first in its record.
                jsonValue(line, "cwd")?.takeIf { it.isNotEmpty() }?.let { cwd[path] = it }
            }
        }
        return if (complete) CodexIndex(cwd = cwd, subagents = subagents, names = names) else null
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
