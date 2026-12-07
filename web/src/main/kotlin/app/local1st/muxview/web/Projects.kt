package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentLiveState
import io.ktor.http.HttpStatusCode
import io.ktor.server.routing.Route
import io.ktor.server.routing.get

/**
 * An agent's projects, as the apps' Projects tab lists them: the folders its
 * sessions ran in, the newest first, and one project's sessions.
 */
internal fun Route.projects(state: WebState) {
    get("/api/hosts/{host}/agents/{kind}/projects") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val (projects, live) = io {
                val live = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                host.projects(home) to live
            }
            call.json(
                mapOf(
                    "home" to Views.home(home),
                    "canStart" to host.canStart(home, live),
                    "homeFolder" to Views.homeFolder(home),
                    "projects" to projects.map(Views::project),
                ),
            )
        }
    }
    // The key is a folder's name or path, so it comes as a query, slashes and all.
    get("/api/hosts/{host}/agents/{kind}/project") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        val key = call.request.queryParameters["key"].orEmpty()
        handled {
            val (project, live, running) = io {
                val live = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                val running = (live as? AgentLiveState.Running)?.let { host.bySession(home.kind, it.agents) }.orEmpty()
                Triple(host.projects(home).firstOrNull { it.key == key }, live, running)
            }
            if (project == null) throw Refused(HttpStatusCode.NotFound, "no_such_project", "${home.kind.displayName} has no sessions in that folder")
            call.json(
                mapOf(
                    "home" to Views.home(home),
                    "canStart" to host.canStart(home, live),
                    "homeFolder" to Views.homeFolder(home),
                    "project" to Views.project(project),
                    "sessions" to project.sessions.map { Views.session(it, running[it.id.lowercase()]) },
                ),
            )
        }
    }
}
