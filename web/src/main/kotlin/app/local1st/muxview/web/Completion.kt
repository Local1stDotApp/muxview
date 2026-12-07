package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentCommand
import app.local1st.muxview.agent.AgentCompletionItem
import app.local1st.muxview.agent.AgentFileSearch
import app.local1st.muxview.agent.AgentHome
import java.util.concurrent.ConcurrentHashMap

/**
 * The commands and files the message box completes, as the agent's CLI
 * offers them (see `AgentCompletion`). What a server lists is kept a little
 * while, so a word typed letter by letter costs one listing, not one a key.
 * Everything here only reads.
 */
class Completions(private val now: () -> Long = System::currentTimeMillis) {
    private class Kept<T>(val value: T, val at: Long)

    private val folders = ConcurrentHashMap<String, Kept<String?>>()
    private val commands = ConcurrentHashMap<String, Kept<List<AgentCommand>>>()
    private val files = ConcurrentHashMap<String, Kept<Pair<String, List<String>>>>()

    /** The session's folder: where its agent runs, else where its log says it started. Blocking. */
    fun folder(host: Host, home: AgentHome, sessionId: String): String? {
        val key = "${host.config.id}|${home.kind.rawValue}|${sessionId.lowercase()}"
        folders[key]?.takeIf { fresh(it, FOLDER_MS) }?.let { return it.value }
        val cwd = host.agent(home.kind, sessionId)?.cwd?.takeIf { it.isNotEmpty() }
            ?: host.remote.session(home, sessionId)?.cwd
        folders[key] = Kept(cwd, now())
        return cwd
    }

    /** The CLI's own commands and those its files add, for an agent working in [cwd]. Blocking. */
    fun commands(host: Host, home: AgentHome, cwd: String?): List<AgentCommand> {
        val key = "${host.config.id}|${home.kind.rawValue}|$cwd"
        commands[key]?.takeIf { fresh(it, LIST_MS) }?.let { return it.value }
        return host.remote.commands(home, cwd).also { commands[key] = Kept(it, now()) }
    }

    /**
     * The paths for [query] in [cwd]. A word typed on from one the server
     * listed whole is looked up in that listing: what holds the longer
     * word's letters in order is among what held the shorter's. Blocking.
     */
    fun files(host: Host, cwd: String, query: String): List<String> =
        files("${host.config.id}|$cwd", query) { host.remote.completionFiles(cwd, it) }

    internal fun files(key: String, query: String, list: (String) -> List<String>): List<String> {
        files[key]?.takeIf { fresh(it, LIST_MS) }?.let { kept ->
            val (listedFor, paths) = kept.value
            AgentFileSearch.narrowed(listedFor, paths, query)?.let { return it }
        }
        return list(query).also { files[key] = Kept(query to it, now()) }
    }

    private fun fresh(kept: Kept<*>, ms: Long): Boolean = now() - kept.at < ms

    companion object {
        /** A session's agent stays in its folder. */
        const val FOLDER_MS = 5 * 60_000L

        /** A new command or file shows within this. */
        const val LIST_MS = 30_000L

        /** One row as the page reads it. */
        fun row(item: AgentCompletionItem): Map<String, Any?> = mapOf(
            "label" to item.label,
            "detail" to item.detail,
            "insert" to item.insert,
            "kind" to item.kind.name.lowercase(),
            "tag" to item.tag,
            "hint" to item.hint,
            "enterSends" to item.enterSends,
            "opensFolder" to item.opensFolder,
        )
    }
}
