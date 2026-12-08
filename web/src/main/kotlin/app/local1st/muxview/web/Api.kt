package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentCompletion
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.AgentScreens
import app.local1st.muxview.agent.AgentSessionScan
import app.local1st.muxview.agent.ClaudeScreens
import app.local1st.muxview.agent.CodexCommandOutput
import app.local1st.muxview.agent.CodexNewSession
import app.local1st.muxview.agent.HerdrAgentStatus
import app.local1st.muxview.agent.HerdrError
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import io.ktor.http.ContentType
import io.ktor.http.Cookie
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.server.application.Application
import io.ktor.server.application.ApplicationCall
import io.ktor.server.application.ApplicationCallPipeline
import io.ktor.server.application.call
import io.ktor.server.application.log
import io.ktor.server.http.content.staticResources
import io.ktor.server.plugins.origin
import io.ktor.server.request.receiveText
import io.ktor.server.response.header
import io.ktor.server.response.respondText
import io.ktor.server.response.respondTextWriter
import io.ktor.server.routing.Route
import io.ktor.server.routing.RoutingContext
import io.ktor.server.routing.get
import io.ktor.server.routing.post
import io.ktor.server.routing.routing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Everything the server shares between calls. */
class WebState(
    val hosts: Hosts,
    val auth: Auth,
    val streams: SessionStreams = SessionStreams(),
    val switches: Switches = Switches(),
    val completions: Completions = Completions(),
)

internal const val SESSION_PATH = "/api/hosts/{host}/agents/{kind}/sessions/{id}"
private const val MAX_MESSAGE = 200_000
private const val MAX_QUERY = 200
private const val CSP = "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; " +
    "connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"

fun Application.muxview(state: WebState) {
    intercept(ApplicationCallPipeline.Plugins) {
        call.response.header("X-Content-Type-Options", "nosniff")
        call.response.header("Referrer-Policy", "no-referrer")
        call.response.header("X-Frame-Options", "DENY")
        call.response.header("Content-Security-Policy", CSP)
    }
    routing {
        account(state)
        browse(state)
        live(state)
        act(state)
        switching(state)
        searching(state)
        setup(state)
        attachments(state)
        projects(state)
        complete(state)
        if (javaClass.classLoader.getResource("static/index.html") != null) {
            staticResources("/", "static") { default("index.html") }
        } else {
            get("/") {
                call.respondText(
                    "Muxview's page is not built. Run `npm ci && npm run build` in web/ui, then build the server again.",
                    ContentType.Text.Plain,
                )
            }
        }
    }
}

private fun Route.account(state: WebState) {
    post("/api/login") {
        if (call.request.headers[Auth.HEADER] != "1") return@post call.fail(HttpStatusCode.Forbidden, "Missing the ${Auth.HEADER} header")
        val client = call.request.origin.remoteHost
        // The page words these by their codes, in its language.
        if (state.auth.lockedOut(client)) return@post call.fail(HttpStatusCode.TooManyRequests, "Too many wrong tokens. Wait ten minutes.", "locked_out")
        val token = runCatching { Json.parse(call.receiveText())["token"]?.str() }.getOrNull().orEmpty()
        if (!state.auth.matches(token)) {
            state.auth.failed(client)
            delay(1_000)
            return@post call.fail(HttpStatusCode.Unauthorized, "That token is not right", "wrong_token")
        }
        state.auth.succeeded(client)
        call.response.cookies.append(
            Cookie(
                name = Auth.COOKIE,
                value = state.auth.signIn(),
                maxAge = (Auth.SESSION_MILLIS / 1000).toInt(),
                path = "/",
                httpOnly = true,
                secure = call.overHttps(),
                extensions = mapOf("SameSite" to "Strict"),
            ),
        )
        call.json(mapOf("signedIn" to true))
    }
    post("/api/logout") {
        if (call.denied(state, mutating = true)) return@post
        state.auth.signOut(call.request.cookies[Auth.COOKIE])
        call.response.cookies.append(Cookie(name = Auth.COOKIE, value = "", maxAge = 0, path = "/", httpOnly = true))
        call.json(mapOf("signedIn" to false))
    }
    get("/api/me") {
        call.json(mapOf("signedIn" to state.auth.knows(call.request.cookies[Auth.COOKIE])))
    }
}

private fun Route.browse(state: WebState) {
    get("/api/hosts") {
        if (call.denied(state)) return@get
        call.json(mapOf("hosts" to state.hosts.all.map { Views.host(it.config) }))
    }
    get("/api/hosts/{host}/agents") {
        if (call.denied(state)) return@get
        val host = call.host(state) ?: return@get
        handled {
            val (homes, live) = io {
                val homes = host.homes(fresh = true)
                homes to if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
            }
            call.json(
                mapOf(
                    "host" to Views.host(host.config),
                    "homes" to homes.map(Views::home),
                    "herdr" to when (live) {
                        null -> if (host.config.herdr) "unreachable" else "off"
                        AgentLiveState.NotInstalled -> "missing"
                        AgentLiveState.NotRunning -> "stopped"
                        is AgentLiveState.Running -> "running"
                    },
                    "agents" to (live as? AgentLiveState.Running)?.agents.orEmpty().map(Views::agent),
                ),
            )
        }
    }
    get("/api/hosts/{host}/agents/{kind}/sessions") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val (sessions, state, live) = io {
                val sessions = host.sessions(home)
                val state = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                Triple(sessions, state, (state as? AgentLiveState.Running)?.let { host.listLive(home.kind, sessions, it.agents) })
            }
            call.json(
                mapOf(
                    "home" to Views.home(home),
                    "host" to host.config.name,
                    "canStart" to host.canStart(home, state),
                    "sessions" to Views.projectNames(sessions).let { names ->
                        sessions.map { session ->
                            val agent = live?.bySession?.get(session.id.lowercase())
                            Views.session(session, agent, names, agent?.let { live.resting[it.id] })
                        }
                    },
                ) + listState(host, state, live),
            )
            closeIdleTabs(host, home, call.application)
        }
    }
    // Who is working or waiting, looked at again every few seconds while a session list shows, as in the apps.
    get("/api/hosts/{host}/agents/{kind}/live") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val (state, live) = io {
                val state = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                state to (state as? AgentLiveState.Running)?.let { host.listLive(home.kind, host.known(home), it.agents) }
            }
            call.json(
                mapOf(
                    "sessions" to live?.bySession?.mapValues { (_, agent) -> Views.liveRow(agent, live.resting[agent.id]) }.orEmpty(),
                ) + listState(host, state, live),
            )
            closeIdleTabs(host, home, call.application)
        }
    }
    get("/api/hosts/{host}/agents/{kind}/new") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val form = io {
                val live = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                // Codex's and Grok Build's models come from the list each keeps, read again in case it changed.
                val codex = if (home.kind == AgentKind.CODEX || home.kind == AgentKind.GROK) runCatching { host.remote.codexModels(home) }.getOrNull() else null
                mapOf(
                    "home" to Views.home(home),
                    "host" to host.config.name,
                    "speaker" to home.kind.speakerName,
                    "canStart" to host.canStart(home, live),
                    "homeFolder" to Views.homeFolder(home),
                    "projects" to Views.projects(host.sessions(home), keep = call.request.queryParameters["project"]),
                    "herdrSession" to host.remote.herdr?.session,
                    "choices" to Views.startChoices(home.kind, codex),
                )
            }
            call.json(form)
        }
    }
    post("/api/hosts/{host}/agents/{kind}/start") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val body = call.body()
        handled {
            val started = io {
                val live = runCatching { host.remote.liveState() }.getOrNull()
                if (!host.canStart(home, live)) throw CannotStart(home.kind)
                val homeFolder = Views.homeFolder(home)
                val asked = body?.get("cwd")?.str()?.takeIf { it.isNotEmpty() }
                // A folder the agent has worked in, or the home folder: no path typed on the page.
                val project = asked?.let { cwd -> AgentSessionScan.projects(host.sessions(home)).firstOrNull { it.cwd == cwd } }
                if (asked != null && asked != homeFolder && project == null) throw UnknownFolder()
                val cwd = asked ?: homeFolder
                val label = (project?.name ?: home.kind.displayName).take(24)
                host.remote.start(home.kind, cwd, label, options = startOptions(host, home, body))
            }
            started.sessionId?.let { host.opened(home.kind, it, started) }
            host.noteStarted(started.id)
            call.json(mapOf("agent" to Views.agent(started), "session" to started.sessionId?.lowercase()))
            // As after a start in XFiles' apps, idle tabs it opened close now.
            call.application.launch(Dispatchers.IO) {
                runCatching { host.closeIdleTabs(home, keep = setOf(started.id), force = true) }
            }
        }
    }
    post("/api/hosts/{host}/agents/{kind}/sessions/details") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val ids = call.body()?.get("ids")?.arr().orEmpty().map { it.str() }.toSet()
        handled {
            val (found, live) = io { host.details(home, ids) to host.liveAgents(home.kind) }
            val names = Views.projectNames(io { host.known(home) })
            call.json(mapOf("sessions" to found.map { Views.session(it, live[it.id.lowercase()], names) }))
        }
    }
}

private fun Route.live(state: WebState) {
    get("$SESSION_PATH/events") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        // A browser that connects again names the stream it had: the same
        // conversation goes on, with its earlier text and its messages on their way.
        val resume = call.request.headers["Last-Event-ID"]
        val (stream, generation) = state.streams.open(host, home, call.parameters["id"].orEmpty(), resume)
        call.response.header(HttpHeaders.CacheControl, "no-store")
        call.response.header("X-Accel-Buffering", "no")
        try {
            call.respondTextWriter(ContentType.Text.EventStream) {
                write(SseEvent("hello", Json.stringify(mapOf("stream" to stream.id, "host" to host.config.name)), id = stream.id).text)
                flush()
                var quiet = 0
                while (true) {
                    val events = withContext(Dispatchers.IO) {
                        runCatching { stream.look(generation) }.getOrElse { error ->
                            if (error is CancellationException) throw error
                            listOf(SseEvent("problem", Json.stringify(mapOf("error" to (error.message ?: error.javaClass.simpleName)))))
                        }
                    } ?: break // A newer connection took the stream.
                    events.forEach { write(it.text) }
                    // A comment now and then keeps proxies from closing a quiet stream.
                    if (events.isEmpty() && ++quiet % 10 == 0) write(": still here\n\n")
                    flush()
                    withTimeoutOrNull(stream.pause) { stream.wake.receive() }
                }
            }
        } finally {
            state.streams.close(stream, generation)
        }
    }
    post("/api/streams/{stream}/earlier") {
        if (call.denied(state, mutating = true)) return@post
        val stream = state.streams[call.parameters["stream"].orEmpty()]
            ?: return@post call.fail(HttpStatusCode.NotFound, "That conversation is no longer open")
        // Find asks for the stretch that holds its words; the "earlier" event answers.
        val matching = call.body()?.get("matching")?.str()?.trim()?.takeIf { it.isNotEmpty() }?.take(SessionSearchLines.MAX_QUERY)
        stream.earlierMatching.set(matching)
        stream.earlierWanted.set(true)
        stream.wake.trySend(Unit)
        call.json(mapOf("ok" to true))
    }
}

private fun Route.act(state: WebState) {
    post("$SESSION_PATH/send") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        val text = body?.get("text")?.str().orEmpty()
        if (text.isBlank()) return@post call.fail(HttpStatusCode.BadRequest, "There is nothing to send")
        if (text.length > MAX_MESSAGE) return@post call.fail(HttpStatusCode.BadRequest, "The message is too long")
        // The page's stream shows the message at once, as on its way, until the log has it.
        val stream = body?.get("stream")?.str()?.let { state.streams[it] }?.takeIf { it.shows(host.config.id, home.kind, id) }
        // Codex prints what its own commands (/status, /ps) show on its screen
        // only: the conversation there is read before and after.
        val command = stream != null && home.kind == AgentKind.CODEX && CodexCommandOutput.isCommand(text)
        val at = stream?.entries() ?: 0
        val added = stream?.add(text, body["nonce"]?.str()?.take(64)?.ifEmpty { null })
        stream?.wake?.trySend(Unit)
        handled {
            val sentAt = System.currentTimeMillis()
            val (agent, before) = try {
                io {
                    val agent = host.agent(home.kind, id) ?: throw NotRunning()
                    val before = if (command) runCatching { host.remote.codexConversation(agent) }.getOrNull() else null
                    // The words go to the agent as typed: Herdr types them and presses Enter.
                    host.remote.prompt(agent, text)
                    agent to before
                }
            } catch (error: Throwable) {
                // Cut off on its way it may have reached the agent: the log tells then.
                added?.let { (outboxId) -> if (error is CancellationException) stream.sent(outboxId) else stream.unsent(outboxId) }
                throw error
            }
            added?.let { (outboxId) -> stream.sent(outboxId) }
            stream?.noteSent(text)
            // A /new or /clear from here: the page moves to the conversation it begins.
            stream?.followIfNew(agent, text, sentAt, call.application)
            if (command) stream?.readCommandOutput(agent, text.trim(), before, added?.first, at, call.application)
            // Claude Code answers a side question in a panel on its screen, never in its log.
            if (home.kind == AgentKind.CLAUDE && ClaudeScreens.isSideQuestion(text)) stream?.sideAsked()
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("ok" to true, "rev" to added?.second))
        }
    }
    post("$SESSION_PATH/keys") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        val key = body?.get("key")?.str().orEmpty()
        val stream = body?.get("stream")?.str()?.let { state.streams[it] }?.takeIf { it.shows(host.config.id, home.kind, id) }
        handled {
            val sentAt = System.currentTimeMillis()
            io {
                val agent = host.agent(home.kind, id) ?: throw NotRunning()
                val screen = if (agent.status == HerdrAgentStatus.BLOCKED) null else host.remote.screen(agent)
                // Claude Code's side-question panel (`/btw`), which Herdr calls working: the keys its footer offers.
                val side = screen?.takeIf { home.kind == AgentKind.CLAUDE }?.let(ClaudeScreens::sideQuestion)
                if (side != null) {
                    // Copy is done on the page.
                    if (key == ClaudeScreens.SideQuestion.COPY_KEY || side.keys.none { it.key == key }) throw NoDialog()
                    host.remote.sendKeys(agent, listOf(key))
                } else {
                    val dialog = screen?.let { AgentScreens.idleDialog(home.kind, it) ?: throw NoDialog() } ?: host.remote.dialog(agent)
                    // Only the keys the dialog's own buttons send.
                    if (AgentScreens.dialogKeys(home.kind, dialog).none { it.second == key }) throw NoDialog()
                    host.remote.sendKeys(agent, AgentScreens.keysPressed(key, home.kind, dialog))
                    // Under Codex's plan, "Yes, clear context and implement" begins a new conversation, as `/new` does.
                    if (home.kind == AgentKind.CODEX && CodexNewSession.startsFresh(dialog, key)) stream?.followFreshThread(agent, sentAt)
                }
            }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("ok" to true))
        }
    }
    // Herdr's integration hook changes the agent's settings on the host: the
    // page installs it only after the person has read what changes and said yes.
    post("$SESSION_PATH/integration") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        if (home.kind != AgentKind.CLAUDE && home.kind != AgentKind.CODEX) {
            return@post call.fail(HttpStatusCode.BadRequest, "Herdr has no hook for ${home.kind.displayName}")
        }
        handled {
            io { host.installIntegration(home.kind) }
            state.streams.wake(host.config.id, home.kind, call.parameters["id"].orEmpty())
            call.json(mapOf("ok" to true))
        }
    }
    post("$SESSION_PATH/stop") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val stream = call.body()?.get("stream")?.str()?.let { state.streams[it] }?.takeIf { it.shows(host.config.id, home.kind, id) }
        handled {
            io {
                val agent = host.agent(home.kind, id) ?: throw NotRunning()
                host.remote.sendKeys(agent, listOf("esc"))
            }
            // Claude Code puts a message stopped before its answer back in its own box; the page's box gets it.
            stream?.stopped()
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("ok" to true))
        }
    }
    // The page put the message the agent took back in its box: it is no longer on its way, nor in the conversation.
    post("$SESSION_PATH/took-back") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        val stream = body?.get("stream")?.str()?.let { state.streams[it] }?.takeIf { it.shows(host.config.id, home.kind, id) }
        val text = body?.get("text")?.str().orEmpty()
        if (stream == null || text.isBlank()) return@post call.fail(HttpStatusCode.BadRequest, "Nothing was taken back")
        stream.tookBack(text)
        call.json(mapOf("ok" to true))
    }
    // What the terminal shows around the agent's box (Claude Code's status line and mode, Codex's footer), for the title's menu.
    get("$SESSION_PATH/status-lines") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        val id = call.parameters["id"].orEmpty()
        handled {
            val lines = io {
                val agent = host.agent(home.kind, id) ?: throw NotRunning()
                AgentScreens.statusLines(home.kind, host.remote.screen(agent))
            }
            call.json(mapOf("lines" to lines))
        }
    }
    post("$SESSION_PATH/continue") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        handled {
            val started = io {
                val session = host.remote.session(home, id)
                val cwd = session?.cwd ?: host.remote.run("printf %s \"\$HOME\"", timeoutSeconds = 10).ifBlank { "/" }
                val label = (session?.displayTitle ?: home.kind.displayName).take(24)
                host.remote.start(home.kind, cwd, label, resume = id, options = startOptions(host, home, body))
                    .also {
                        host.opened(home.kind, id, it)
                        host.forgetClosedIdle(home.kind, id)
                    }
            }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("agent" to Views.agent(started)))
            call.application.launch(Dispatchers.IO) {
                runCatching { host.closeIdleTabs(home, keep = setOf(started.id, id), force = true) }
            }
        }
    }
}

/**
 * What the message box completes: the commands `/` offers and the files `@`
 * offers, ranked as the agent's CLI ranks them, and the next message Claude
 * Code suggests in its empty box. All of it only reads.
 */
private fun Route.complete(state: WebState) {
    get("$SESSION_PATH/complete") {
        if (call.denied(state)) return@get
        // Not `kind`: the path's {kind} is the agent's.
        val type = call.request.queryParameters["type"]
        if (type != "command" && type != "file") return@get call.fail(HttpStatusCode.BadRequest, "Complete a command or a file")
        val query = call.request.queryParameters["word"].orEmpty().take(MAX_QUERY)
        val (host, home) = call.target(state) ?: return@get
        val id = call.parameters["id"].orEmpty()
        handled {
            val items = io {
                val cwd = state.completions.folder(host, home, id)
                if (type == "command") {
                    AgentCompletion.commandItems(state.completions.commands(host, home, cwd), query, home.kind)
                } else {
                    val folder = cwd ?: throw NoFolder()
                    AgentCompletion.fileItems(state.completions.files(host, folder, query), query, home.kind)
                }
            }
            call.json(mapOf("items" to items.map(Completions::row)))
        }
    }
    get("$SESSION_PATH/suggestion") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        val id = call.parameters["id"].orEmpty()
        handled {
            val suggestion = io { host.agent(home.kind, id)?.let { host.remote.promptSuggestion(it) } }
            call.json(mapOf("suggestion" to suggestion))
        }
    }
}

/**
 * Whether the page was opened over https: straight, or through a proxy that
 * ends TLS and says so. Believing the proxy's word is safe here, because all
 * it changes is that the cookie is sent over https alone.
 */
internal fun ApplicationCall.overHttps(): Boolean {
    if (request.origin.scheme == "https") return true
    val forwarded = request.headers["X-Forwarded-Proto"]?.substringBefore(',')?.trim()
    if (forwarded.equals("https", ignoreCase = true)) return true
    return request.headers["Forwarded"]?.substringBefore(',')?.split(';')
        ?.any { it.trim().equals("proto=https", ignoreCase = true) } == true
}

/**
 * The permissions, model and effort the page picked for a new process, as
 * the agent takes them; one it does not know is left out. Codex's and Grok
 * Build's are checked against the list each keeps. Blocking.
 */
/** What a session list shows besides its rows: whether Herdr runs there, and the running agents whose log is not listed. */
private fun listState(host: Host, state: AgentLiveState?, live: ListLive?): Map<String, Any?> = mapOf(
    "herdr" to when (state) {
        null -> if (host.config.herdr) "unreachable" else "off"
        AgentLiveState.NotInstalled -> "missing"
        AgentLiveState.NotRunning -> "stopped"
        is AgentLiveState.Running -> "running"
    },
    "others" to live?.others?.map { (id, agent) -> Views.otherAgent(id, agent, live.resting[agent.id]) }.orEmpty(),
)

/**
 * Tabs opened from here close once their agent has sat idle past its prompt
 * cache, a few minutes apart at most, as XFiles' apps close theirs while
 * their list shows.
 */
private fun closeIdleTabs(host: Host, home: AgentHome, application: Application) {
    if (host.config.herdr) application.launch(Dispatchers.IO) { runCatching { host.closeIdleTabs(home) } }
}

private fun startOptions(host: Host, home: AgentHome, body: JsonVal?): AgentStartOptions {
    fun pick(key: String) = body?.get(key)?.str()?.takeIf { it.isNotEmpty() }
    val options = AgentStartOptions(mode = pick("mode"), effort = pick("effort"), model = pick("model"))
    if (options.mode == null && options.effort == null && options.model == null) return options
    val codex = if (home.kind == AgentKind.CODEX || home.kind == AgentKind.GROK) runCatching { host.remote.codexModels(home) }.getOrNull() else null
    return options.known(home.kind, codex)
}

private class CannotStart(kind: AgentKind) : Exception("${kind.displayName} cannot start here: Herdr must be installed on the host and the ${kind.displayName} command must be on the SSH login's PATH.")

private class UnknownFolder : Exception("That folder is not one the agent has worked in.")

internal class NotRunning : Exception("The agent is not running this session in Herdr. Continue it first.")

internal class NoDialog : Exception("The agent shows no dialog with that key.")

private class NoFolder : Exception("The session's folder is not known, so there are no files to offer.")

internal suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) { block() }

internal suspend fun RoutingContext.handled(block: suspend () -> Unit) {
    try {
        block()
    } catch (error: CancellationException) {
        throw error
    } catch (error: NotRunning) {
        call.fail(HttpStatusCode.Conflict, error.message.orEmpty(), "not_running")
    } catch (error: NoDialog) {
        call.fail(HttpStatusCode.Conflict, error.message.orEmpty(), "no_dialog")
    } catch (error: CannotStart) {
        call.fail(HttpStatusCode.Conflict, error.message.orEmpty(), "cannot_start")
    } catch (error: UnknownFolder) {
        call.fail(HttpStatusCode.BadRequest, error.message.orEmpty(), "unknown_folder")
    } catch (error: HerdrError) {
        call.fail(HttpStatusCode.Conflict, error.message, error.code)
    } catch (error: Refused) {
        call.fail(error.status, error.message.orEmpty(), error.code)
    } catch (error: Exception) {
        call.application.log.warn("A call to ${call.request.local.uri} failed", error)
        call.fail(HttpStatusCode.BadGateway, error.message ?: error.javaClass.simpleName)
    }
}

/** False when the call may go on; otherwise it has been answered. */
internal suspend fun ApplicationCall.denied(state: WebState, mutating: Boolean = false): Boolean {
    val bearer = request.headers[HttpHeaders.Authorization]?.takeIf { it.startsWith("Bearer ") }
    // A token tried as a bearer counts like one tried at sign-in, so scripts
    // can't guess it faster than the page can.
    if (bearer != null) {
        val client = request.origin.remoteHost
        if (state.auth.lockedOut(client)) {
            fail(HttpStatusCode.TooManyRequests, "Too many wrong tokens. Wait ten minutes.")
            return true
        }
        if (!state.auth.bearer(bearer)) {
            state.auth.failed(client)
            fail(HttpStatusCode.Unauthorized, "That token is not right", "signed_out")
            return true
        }
    }
    val signedIn = bearer != null || state.auth.knows(request.cookies[Auth.COOKIE])
    if (!signedIn) {
        fail(HttpStatusCode.Unauthorized, "Sign in first", "signed_out")
        return true
    }
    if (mutating && request.headers[Auth.HEADER] != "1") {
        fail(HttpStatusCode.Forbidden, "Missing the ${Auth.HEADER} header")
        return true
    }
    return false
}

internal suspend fun ApplicationCall.host(state: WebState): Host? {
    val host = state.hosts[parameters["host"].orEmpty()]
    if (host == null) fail(HttpStatusCode.NotFound, "No host by that name")
    return host
}

internal suspend fun ApplicationCall.target(state: WebState): Pair<Host, AgentHome>? {
    val host = host(state) ?: return null
    val kind: AgentKind = Views.kind(parameters["kind"].orEmpty())
        ?: return null.also { fail(HttpStatusCode.NotFound, "No agent by that name") }
    val home = try {
        withContext(Dispatchers.IO) { host.home(kind) }
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        fail(HttpStatusCode.BadGateway, error.message ?: error.javaClass.simpleName)
        return null
    }
    if (home == null) {
        fail(HttpStatusCode.NotFound, "${kind.displayName} has no folder on ${host.config.name}")
        return null
    }
    return host to home
}

internal suspend fun ApplicationCall.body(): JsonVal? = runCatching { Json.parse(receiveText()) }.getOrNull()

internal suspend fun ApplicationCall.json(value: Any?, status: HttpStatusCode = HttpStatusCode.OK) {
    response.header(HttpHeaders.CacheControl, "no-store")
    respondText(Json.stringify(value), ContentType.Application.Json, status)
}

internal suspend fun ApplicationCall.fail(status: HttpStatusCode, message: String, code: String? = null) =
    json(mapOf("error" to message, "code" to code), status)
