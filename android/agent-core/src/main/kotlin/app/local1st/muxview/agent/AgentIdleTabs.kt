package app.local1st.muxview.agent

import java.util.Locale
import kotlin.math.abs

/**
 * Tabs XFiles opened in Herdr, closed once the agent in them has sat idle past
 * its prompt cache. Mirrors `AgentIdleTabs` on iOS; the commands are the same bytes.
 *
 * Every New Session, and every Continue of a session that is not running,
 * opens a tab; nothing else closes them. Claude Code keeps its prompt cache for
 * an hour on a subscription, and compacts a long conversation shortly before
 * the hour is up (its `idleCompaction`). Once a session has sat for the hour,
 * the process holds nothing its log does not: closing the tab and resuming
 * later re-reads what continuing in the old process would.
 *
 * Only an agent XFiles started (its name starts `xf-`) is closed, and only when
 * it waits at its prompt with an empty box, runs nothing in the background, is
 * not the pane in front, and its log has not changed for the hour. A
 * conversation big enough for idle compaction may keep that summary in memory
 * only, and a resume would re-read the whole conversation instead, so it keeps
 * its tab longer.
 *
 * Codex asks for a shorter cache (its notes give 30 minutes for current
 * models), holds no summary of its own outside its log, and `codex resume`
 * replays the whole log, so its tabs close after the same hour.
 */
object AgentIdleTabs {
    /** Claude Code's prompt cache on a subscription. */
    const val IDLE_AFTER_SECONDS = 60L * 60

    /** For a conversation that may hold an idle-compaction summary. */
    const val BIG_IDLE_AFTER_SECONDS = 6L * 60 * 60

    /**
     * The smallest conversation Claude Code compacts while idle
     * (`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` can go no lower; 200k by default).
     */
    const val COMPACTABLE_TOKENS = 100_000

    /** How often one server is looked over. */
    const val INTERVAL_MS = 5L * 60 * 1000

    /**
     * How often a server's Claude Code logs are read for a `/new` typed at the
     * desk (see [followed]), unless a screen needs it at once.
     */
    const val FOLLOW_INTERVAL_MS = 20L * 1000

    const val DONE_MARKER = "xf-done"

    /** An agent XFiles started: Herdr names it after XFiles' own scheme. */
    fun isOwn(agent: HerdrAgent): Boolean = agent.name?.startsWith("xf-") == true

    /** XFiles' own agents of [kind] with a session: the ones whose logs are read. */
    fun own(agents: List<HerdrAgent>, kind: AgentKind = AgentKind.CLAUDE): List<HerdrAgent> =
        agents.filter { isOwn(it) && it.kind == kind && it.sessionId != null }

    /**
     * XFiles' own agents of [kind] waiting at their prompt, not in front, and
     * not in [keep] (agent or session ids): the ones worth a closer look.
     */
    fun candidates(agents: List<HerdrAgent>, keep: Set<String> = emptySet(), kind: AgentKind = AgentKind.CLAUDE): List<HerdrAgent> =
        own(agents, kind).filter { agent ->
            val id = agent.sessionId?.lowercase(Locale.ROOT) ?: return@filter false
            agent.status.acceptsPrompt && !agent.focused && agent.id !in keep && id !in keep
        }

    /** One log file, as [logCommand] read it. */
    data class LogFile(
        val id: String,
        /** When the file was made (Unix seconds); null where the file system does not keep it. */
        val born: Long? = null,
        val modified: Long,
        /** What the last answer was given, in tokens: what the next turn sends. Null before the first answer. */
        val contextTokens: Int?,
        /**
         * The session a `/clear` began this one from, where the log says: Claude
         * Code 2.1.330 and later write a `derived-from` line first.
         */
        val parent: String? = null,
        /**
         * Claude Code has left this session: the log ends with the `cost-state`
         * line it writes as it moves to another one (`/clear`, `/resume`) or
         * quits. One that takes the session up again writes after it.
         */
        val left: Boolean = false,
    )

    /**
     * A pane's log: the one Herdr names, and the newer logs in its folder that
     * began with a `/clear` (Claude Code), or the newer logs in its working
     * folder (Codex, whose new log names no command).
     */
    data class Log(val file: LogFile, val cleared: List<LogFile> = emptyList(), val kind: AgentKind = AgentKind.CLAUDE)

    /**
     * The log the pane writes now. A `/new` (or `/clear`) typed at the desk
     * without Herdr's hook leaves Herdr naming the old log, and that one stops
     * changing while the person goes on in the new one. Claude Code writes the
     * old log a last time as it begins the new one, so each step is a cleared
     * log born when the one before it last changed. A log that names the
     * session it was cleared from follows that one only. Logs other agents run
     * ([claimed]) are not followed. A log whose birth the file system does not
     * keep is followed when it changed later: that can keep a tab open, never
     * close one. [sure] leaves such guesses out, for telling Herdr which
     * session a pane runs.
     *
     * A Codex writes nothing to the old log as it moves on, and its new log
     * begins with the new conversation's first message: each step is a log in
     * the same working folder begun after the one before it last changed.
     * Another Codex in that folder may pass for one; that, too, only keeps a
     * tab open.
     */
    fun current(log: Log, claimed: Set<String>, sure: Boolean = false): LogFile {
        var current = log.file
        val used = mutableSetOf(current.id)
        while (true) {
            val previous = current
            val next = log.cleared
                .filter { it.id !in used && it.id !in claimed && (if (log.kind == AgentKind.CODEX) begunAfter(it, previous) else follows(it, previous, sure)) }
                .minByOrNull { it.born ?: it.modified } ?: break
            current = next
            used += next.id
        }
        return current
    }

    private fun follows(next: LogFile, previous: LogFile, sure: Boolean): Boolean {
        next.parent?.let { return it == previous.id }
        val born = next.born ?: return !sure && next.modified >= previous.modified
        return abs(born - previous.modified) <= 10
    }

    private fun begunAfter(next: LogFile, previous: LogFile): Boolean = (next.born ?: next.modified) - previous.modified >= -10

    /**
     * Every Claude Code pane with a session, XFiles' own and the desk's: the
     * ones whose logs are read for a `/new` typed at the desk. Without Herdr's
     * hook nothing else tells Herdr, and a session it no longer names would
     * look as if nothing ran it.
     */
    fun followed(agents: List<HerdrAgent>): List<HerdrAgent> =
        agents.filter { it.kind == AgentKind.CLAUDE && it.sessionId != null }

    /**
     * Panes whose conversation moved on with a `/new` Herdr was not told about,
     * with the session each runs now (see [current]), XFiles' own and the
     * desk's. Claude Code only: its new log says it began with the command, and
     * when; Codex's says neither, so a Codex is never reported as moved on a
     * guess. Nor is a Claude Code: only a step its log or its birth time ties
     * to the one before counts. A log Claude Code has left is no pane's (see
     * [stranded]).
     */
    fun moved(agents: List<HerdrAgent>, logs: Map<String, Log>, claimed: Set<String>): List<Pair<HerdrAgent, String>> =
        followed(agents).mapNotNull { agent ->
            val id = agent.sessionId?.lowercase(Locale.ROOT) ?: return@mapNotNull null
            val log = logs[id] ?: return@mapNotNull null
            val now = current(log, claimed - id, sure = true)
            if (now.id == id || now.left) null else agent to now.id
        }

    /**
     * Panes whose conversation, followed as [moved] follows it, ends in a log
     * Claude Code has left ([LogFile.left]), with that log. The pane runs
     * another session now, one no `/clear` leads to, such as one it took up
     * with `/resume` (see [resumed]).
     */
    fun stranded(agents: List<HerdrAgent>, logs: Map<String, Log>, claimed: Set<String>): List<Pair<HerdrAgent, LogFile>> =
        followed(agents).mapNotNull { agent ->
            val id = agent.sessionId?.lowercase(Locale.ROOT) ?: return@mapNotNull null
            val log = logs[id] ?: return@mapNotNull null
            val end = current(log, claimed - id, sure = true)
            if (end.left) agent to end else null
        }

    /** A log a pane that left another may have taken up (see [resumed]). */
    data class Resumable(
        val file: LogFile,
        /** The session's title as Claude Code shows it: the one given with `/rename`, else the one it made up. */
        val title: String?,
    )

    /**
     * The sessions the [stranded] panes took up, by agent id. For each pane,
     * the one log of its [candidates] (changed since it left its own, see
     * [resumeCommand]) whose title is the pane's: Claude Code shows the
     * session's title as its terminal title. No title, a title two logs share,
     * or a log two panes would take: nothing. Logs other agents run
     * ([claimed]) are left out.
     */
    fun resumed(
        stranded: List<Pair<HerdrAgent, LogFile>>,
        candidates: Map<String, List<Resumable>>,
        claimed: Set<String>,
    ): Map<String, String> {
        val picks = LinkedHashMap<String, String>()
        for ((agent, end) in stranded) {
            val title = agent.sessionTitle ?: continue
            val matches = candidates[end.id].orEmpty().filter {
                it.file.id != end.id && !it.file.left && it.file.id !in claimed && it.title == title
            }
            if (matches.size == 1) picks[agent.id] = matches.single().file.id
        }
        val counts = picks.values.groupingBy { it }.eachCount()
        return picks.filterValues { counts[it] == 1 }
    }

    /**
     * Each session's log: `xf-log <id> <birth> <mtime>`, then the newer logs in
     * its folder a `/clear` began, `xf-sib <id> <birth> <mtime> [<session it
     * was cleared from>]` each; after every header `xf-left` where Claude Code
     * has left that log ([LogFile.left]) and, unless [tokens] is off, the token
     * counts of its last answer (`"input_tokens":2` …). Claude Code's logs
     * carry large request lines, so only the tail is read.
     */
    fun logCommand(home: AgentHome, sessionIds: List<String>, tokens: Boolean = true): String {
        if (home.kind == AgentKind.CODEX) return codexLogCommand(home, sessionIds)
        if (home.kind == AgentKind.GROK || home.kind == AgentKind.AGY) return folderLogCommand(home, sessionIds)
        val lines = mutableListOf(
            "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
            if (tokens) {
                $$"""u() { tail -c 1000000 "$1" 2>/dev/null | grep '"type":"assistant"' | grep '"usage"' | tail -n 1 | grep -o '"\(input_tokens\|cache_read_input_tokens\|cache_creation_input_tokens\)":[0-9]*' | head -n 3; }"""
            } else {
                "u() { :; }"
            },
            $$"""t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }""",
            // The session a /clear began this log from, where it names one.
            $$"""p() { head -n 12 "$1" | grep '"type":"derived-from"' | grep -o '"id":"[0-9a-fA-F-]*","via":"clear"' | head -n 1 | cut -d'"' -f4; }""",
            LEFT_COMMAND,
        )
        for (raw in sessionIds) {
            val id = raw.lowercase(Locale.ROOT).filter { it in '0'..'9' || it in 'a'..'f' || it == '-' }
            if (id.isEmpty()) continue
            lines += $$"""for f in $${home.kind.sessionDirGlob}$${id}.jsonl; do [ -f "$f" ] || continue; echo "xf-log $${id} $(t "$f")"; xl "$f"; u "$f"; """ +
                $$"""for g in $(find "${f%/*}" -maxdepth 1 -type f -name '*.jsonl' -newer "$f" 2>/dev/null); do """ +
                $$"""head -n 12 "$g" | grep -q '<command-name>/clear</command-name>' || continue; n=${g##*/}; echo "xf-sib ${n%.jsonl} $(t "$g") $(p "$g")"; xl "$g"; u "$g"; done; """ +
                "break; done"
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /**
     * `xl <file>` prints `xf-left` where Claude Code has left the session (see
     * [LogFile.left]): the last line is the `cost-state` it writes as it moves
     * on or quits.
     */
    internal const val LEFT_COMMAND = $$"""xl() { tail -c 65536 "$1" 2>/dev/null | tail -n 1 | grep -q '^{"type":"cost-state"' && echo xf-left; }"""

    /** How much of a log's end is searched for its title. */
    internal const val TITLE_BYTES = 256 * 1024

    /**
     * For each log a pane left ([ends], see [stranded]): the logs in its folder
     * changed since, which Claude Code has not left, `xf-res <log it left> <id>
     * <birth> <mtime>` each, then the last title each gives
     * (`"customTitle":…`, `"aiTitle":…`). Only the end of each is read: Claude
     * Code writes the titles again as it takes a session up.
     */
    fun resumeCommand(home: AgentHome, ends: List<String>): String {
        val string = """"(\\.|[^"\\])*""""
        val lines = mutableListOf(
            "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
            $$"""t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }""",
            LEFT_COMMAND,
        )
        for (raw in ends) {
            val id = raw.lowercase(Locale.ROOT).filter { it in '0'..'9' || it in 'a'..'f' || it == '-' }
            if (id.isEmpty()) continue
            lines += $$"""for f in $${home.kind.sessionDirGlob}$${id}.jsonl; do [ -f "$f" ] || continue; """ +
                $$"""for g in $(find "${f%/*}" -maxdepth 1 -type f -name '*.jsonl' -newer "$f" 2>/dev/null); do """ +
                $$"""[ -n "$(xl "$g")" ] && continue; n=${g##*/}; echo "xf-res $${id} ${n%.jsonl} $(t "$g")"; """ +
                $$"""tail -c $$TITLE_BYTES "$g" 2>/dev/null | LC_ALL=C grep -E -o '"customTitle": ?$$string' | tail -n 1; """ +
                $$"""tail -c $$TITLE_BYTES "$g" 2>/dev/null | LC_ALL=C grep -E -o '"aiTitle": ?$$string' | tail -n 1; done; """ +
                "break; done"
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /** What [resumeCommand] printed, by the log each pane left; null when it did not finish. */
    fun parseResumable(output: String): Map<String, List<Resumable>>? {
        val found = LinkedHashMap<String, MutableList<Resumable>>()
        var end: String? = null
        var file: LogFile? = null
        var custom: String? = null
        var ai: String? = null
        var complete = false
        fun close() {
            val read = file ?: return
            val owner = end ?: return
            found.getOrPut(owner) { mutableListOf() } += Resumable(read, custom ?: ai)
            file = null
        }
        for (raw in AgentText.lines(output)) {
            val line = raw.trim(' ', '\r')
            when {
                line == DONE_MARKER -> {
                    close()
                    complete = true
                }
                line.startsWith("xf-res ") -> {
                    close()
                    val parts = line.split(' ')
                    val modified = parts.getOrNull(4)?.toLongOrNull()
                    if (parts.size != 5 || modified == null) continue
                    end = parts[1].lowercase(Locale.ROOT)
                    file = LogFile(parts[2].lowercase(Locale.ROOT), parts[3].toLongOrNull()?.takeIf { it > 0 }, modified, null)
                    custom = null
                    ai = null
                }
                file != null -> {
                    val title = AgentSessionScan.jsonValue(line, "customTitle")
                    if (title != null) custom = title else AgentSessionScan.jsonValue(line, "aiTitle")?.let { ai = it }
                }
            }
        }
        return if (complete) found else null
    }

    /**
     * Codex's logs (`sessions/<y>/<m>/<d>/rollout-<time>-<id>.jsonl`):
     * `xf-log <id> <birth> <mtime>` each, then every newer log whose first line
     * names the same working folder, `xf-sib <file name> <birth> <mtime>`. No
     * token counts: Codex's tabs all wait the same hour.
     */
    internal fun codexLogCommand(home: AgentHome, sessionIds: List<String>): String {
        val lines = mutableListOf(
            "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
            $$"""t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }""",
        )
        for (raw in sessionIds) {
            val id = raw.lowercase(Locale.ROOT).filter { it in '0'..'9' || it in 'a'..'f' || it == '-' }
            if (id.isEmpty()) continue
            lines += $$"""for f in $${home.kind.sessionDirGlob}rollout-*-$${id}.jsonl; do [ -f "$f" ] || continue; echo "xf-log $${id} $(t "$f")"; """ +
                $$"""c=$(head -n 1 "$f" | LC_ALL=C grep -o '"cwd": \{0,1\}"[^"]*"' | head -n 1); [ -n "$c" ] || break; """ +
                $$"""for g in $(find sessions -type f -name 'rollout-*.jsonl' -newer "$f" 2>/dev/null); do """ +
                $$"""head -n 1 "$g" | LC_ALL=C grep -qF "$c" || continue; echo "xf-sib ${g##*/} $(t "$g")"; done; """ +
                "break; done"
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /**
     * Grok's and the Antigravity CLI's logs, each in the session's own folder:
     * `xf-log <id> <birth> <mtime>`. No token counts and no logs a `/new`
     * began: their tabs all wait the same hour.
     */
    internal fun folderLogCommand(home: AgentHome, sessionIds: List<String>): String {
        val lines = mutableListOf(
            "cd ${AgentShell.quote(home.path)} 2>/dev/null || { echo $DONE_MARKER; exit 0; }",
            $$"""t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }""",
        )
        for (raw in sessionIds) {
            val id = raw.lowercase(Locale.ROOT).filter { it in '0'..'9' || it in 'a'..'f' || it == '-' }
            if (id.isEmpty()) continue
            val pattern = if (home.kind == AgentKind.GROK) {
                "sessions/*/$id/${home.kind.sessionFileGlob}"
            } else {
                "brain/$id/.system_generated/logs/${home.kind.sessionFileGlob}"
            }
            lines += $$"""for f in $$pattern; do [ -f "$f" ] || continue; echo "xf-log $$id $(t "$f")"; break; done"""
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /** What [logCommand] printed, by session id; null when it did not finish. */
    fun parseLogs(output: String, kind: AgentKind = AgentKind.CLAUDE): Map<String, Log>? {
        val logs = LinkedHashMap<String, Log>()
        var owner: String? = null
        var id: String? = null
        var born: Long? = null
        var modified = 0L
        var tokens = HashMap<String, Int>()
        var parent: String? = null
        var left = false
        var isSibling = false
        var complete = false
        fun close() {
            val fileId = id ?: return
            val ownerId = owner ?: return
            val counts = listOf("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens").mapNotNull { tokens[it] }
            val read = LogFile(fileId, born, modified, if (counts.isEmpty()) null else counts.sum(), parent, left)
            if (isSibling) {
                logs[ownerId]?.let { logs[ownerId] = it.copy(cleared = it.cleared + read) }
            } else {
                logs[ownerId] = Log(read, kind = kind)
            }
            id = null
        }
        for (raw in AgentText.lines(output)) {
            val line = raw.trim(' ', '\r')
            when {
                line == DONE_MARKER -> {
                    close()
                    complete = true
                }
                line.startsWith("xf-log ") || line.startsWith("xf-sib ") -> {
                    close()
                    val parts = line.split(' ')
                    val changed = parts.getOrNull(3)?.toLongOrNull()
                    if ((parts.size != 4 && parts.size != 5) || changed == null) continue
                    isSibling = line.startsWith("xf-sib ")
                    if (!isSibling) owner = parts[1]
                    // A Codex sibling comes as its file name.
                    id = AgentSessionScan.sessionId(parts[1]) ?: parts[1].lowercase(Locale.ROOT)
                    born = parts[2].toLongOrNull()?.takeIf { it > 0 }
                    modified = changed
                    tokens = HashMap()
                    parent = if (parts.size == 5 && isSibling) parts[4].lowercase(Locale.ROOT) else null
                    left = false
                }
                line == "xf-left" -> left = true
                id != null && line.startsWith("\"") && line.contains(':') -> {
                    val colon = line.lastIndexOf(':')
                    val key = line.substring(1, colon).trim('"')
                    // The first of each: the totals come before the per-call breakdown.
                    val value = line.substring(colon + 1).toIntOrNull()
                    if (key !in tokens && value != null) tokens[key] = value
                }
            }
        }
        return if (complete) logs else null
    }

    /** How long a session sits before its tab closes, in seconds. */
    fun idleLimit(file: LogFile): Long =
        if ((file.contextTokens ?: 0) >= COMPACTABLE_TOKENS) BIG_IDLE_AFTER_SECONDS else IDLE_AFTER_SECONDS

    /** Whether the pane's conversation has sat past its limit. [claimed]: the sessions every other agent runs. */
    fun isIdle(log: Log, claimed: Set<String>, nowSeconds: Long): Boolean {
        val file = current(log, claimed)
        // A log Claude Code left says nothing of the session the pane runs now.
        if (file.left) return false
        return nowSeconds - file.modified >= idleLimit(file)
    }

    /**
     * The candidates to close now. [screens] are their screens read with ANSI
     * styling, by agent id: the box must be there and empty (a draft, a menu or
     * a dialog keeps the tab), with nothing running in the background. A log
     * that could not be read keeps the tab.
     */
    fun closable(
        candidates: List<HerdrAgent>,
        logs: Map<String, Log>,
        screens: Map<String, String>,
        claimed: Set<String> = emptySet(),
        nowSeconds: Long = System.currentTimeMillis() / 1000,
    ): List<HerdrAgent> = candidates.filter { agent ->
        val id = agent.sessionId?.lowercase(Locale.ROOT) ?: return@filter false
        val log = logs[id] ?: return@filter false
        if (!isIdle(log, claimed - id, nowSeconds)) return@filter false
        val screen = screens[agent.id] ?: return@filter false
        restsEmpty(screen, log.kind, plainRead = !agent.screenHasColours)
    }

    /**
     * The agent's box is on screen and empty, and nothing runs in the
     * background; for Codex also no picker is up (Herdr reads one as idle).
     */
    internal fun restsEmpty(screen: String, kind: AgentKind, plainRead: Boolean = false): Boolean {
        val plain = ClaudeInputBox.plainText(screen)
        if (AgentScreens.inputBox(kind, screen, plain = plainRead)?.isEmpty != true) return false
        return when (kind) {
            AgentKind.CLAUDE -> {
                val background = ClaudeScreens.background(plain) ?: return false
                background.count == 0
            }
            AgentKind.CODEX -> CodexScreens.backgroundTerminals(plain) == 0 && CodexScreens.dialog(plain) == null
            AgentKind.GROK -> GrokScreens.dialog(plain) == null && GrokScreens.activity(plain) == null
            AgentKind.AGY -> AgyScreens.activity(plain) == null
        }
    }
}
