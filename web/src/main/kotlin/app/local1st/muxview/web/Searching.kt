package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.AgentSessionSearch
import app.local1st.muxview.json.Json
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.server.response.header
import io.ktor.server.response.respondTextWriter
import io.ktor.server.routing.Route
import io.ktor.server.routing.get
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * A search of an agent's sessions, as the apps search them
 * ([AgentSessionSearch]): the logs are read where they are, newest first, a
 * batch at a time, and a session counts only where its conversation shows
 * the words. The answer is one JSON line per batch, sent as each batch is
 * done, so recent sessions show while older ones are still being read; the
 * page stops the search by closing the request.
 */
internal object SessionSearchLines {
    /** A longer query is not a search a person typed. */
    const val MAX_QUERY = 200

    fun progress(searched: Int, total: Int, hits: List<Map<String, Any?>> = emptyList()): String =
        Json.stringify(mapOf("hits" to hits, "searched" to searched, "total" to total)) + "\n"

    fun done(): String = Json.stringify(mapOf("done" to true)) + "\n"

    fun failed(message: String): String = Json.stringify(mapOf("error" to message)) + "\n"

    /** The sessions a batch's hits belong to, each once, with the words around the match. */
    fun hits(found: List<Pair<String, String>>, byPath: Map<String, AgentSession>, seen: MutableSet<String>): List<Map<String, Any?>> =
        found.mapNotNull { (path, snippet) ->
            // The newest file of a session is searched first; its words stay.
            val session = byPath[path]?.takeIf { seen.add(it.id) } ?: return@mapNotNull null
            mapOf("id" to session.id, "snippet" to snippet)
        }
}

internal fun Route.searching(state: WebState) {
    get("/api/hosts/{host}/agents/{kind}/search") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        val query = call.request.queryParameters["q"].orEmpty().trim()
        if (!AgentSessionSearch.isSearchable(query) || query.length > SessionSearchLines.MAX_QUERY) {
            return@get call.fail(HttpStatusCode.BadRequest, "Type two characters or more to search")
        }
        val sessions = runCatching { io { host.known(home) } }.getOrElse { error ->
            return@get call.fail(HttpStatusCode.BadGateway, error.message ?: error.javaClass.simpleName)
        }
        call.response.header(HttpHeaders.CacheControl, "no-store")
        call.response.header("X-Accel-Buffering", "no")
        call.respondTextWriter(ContentType.parse("application/x-ndjson")) {
            val byPath = HashMap<String, AgentSession>()
            for (session in sessions) for (path in session.parts) byPath[path] = session
            val searched = HashSet<String>()
            val seen = HashSet<String>()
            try {
                write(SessionSearchLines.progress(0, sessions.size))
                flush()
                for (batch in AgentSessionSearch.batches(sessions)) {
                    val found = withContext(Dispatchers.IO) {
                        runCatching {
                            val output = String(host.remote.runPacked(AgentSessionSearch.script(query, batch), timeoutSeconds = 180), Charsets.UTF_8)
                            // Only where the conversation shows the words, as Find will.
                            AgentSessionSearch.parse(output).first.mapNotNull { hit ->
                                AgentSessionSearch.verify(hit, query)?.let { hit.path to it }
                            }
                        }
                    }.getOrElse { error ->
                        write(SessionSearchLines.failed(error.message ?: error.javaClass.simpleName))
                        flush()
                        return@respondTextWriter
                    }
                    for (path in batch) byPath[path]?.let { searched += it.id }
                    write(SessionSearchLines.progress(searched.size, sessions.size, SessionSearchLines.hits(found, byPath, seen)))
                    flush()
                }
                write(SessionSearchLines.done())
                flush()
            } catch (_: IOException) {
                // The page closed the search: another word was typed, or it went elsewhere.
            }
        }
    }
}
