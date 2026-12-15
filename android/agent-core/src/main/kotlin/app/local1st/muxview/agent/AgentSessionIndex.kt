package app.local1st.muxview.agent

import app.local1st.muxview.ffi.FfiLiveMatchRow
import app.local1st.muxview.ffi.sessionProjectName
import app.local1st.muxview.ffi.sessionsLive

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
    /** The first line of the title or prompt, short enough for a list row. */
    val displayTitle: String? = null,
    /**
     * Groups sessions into projects: the working folder when known, else the
     * folder the agent keeps that folder's logs in.
     */
    val projectKey: String = "",
    /**
     * The project's name; null for a session in none, such as a Codex session
     * whose working folder is not known (its log's folder is the day it ran).
     */
    val projectName: String? = null,
    /** Whether a list still has to read the log. */
    val needsDetails: Boolean = false,
) {
    /** Every file of the session, oldest first: read in this order, they are the whole conversation. */
    val parts: List<String> get() = earlierParts + path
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
}

/** What a list makes of the sessions the core found. */
object AgentSessionScan {
    /**
     * Sessions by project, newest project first. A project goes by the
     * working folder any of its logs names.
     */
    fun projects(sessions: List<AgentSession>): List<AgentProject> =
        sessions.filter { it.projectName != null }.groupBy { it.projectKey }.map { (key, members) ->
            val named = members.firstOrNull { it.cwd != null } ?: members.first()
            AgentProject(key = key, cwd = named.cwd, name = named.projectName.orEmpty(), sessions = members)
        }

    /**
     * The name of the project whose logs an agent keeps in the folder [key],
     * where no log says which working folder that is.
     */
    fun projectName(key: String): String = sessionProjectName(key)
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
        if (agents.isEmpty()) return Result()
        val found = sessionsLive(
            sessions.map { FfiLiveMatchRow(it.id, it.cwd, it.title) },
            agents.map { it.toFfi() },
            kind.toFfi(),
        )
        return Result(found.bySession.mapValues { it.value.toAgent() }, found.unmatched.map { it.toAgent() })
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
