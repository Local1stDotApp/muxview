@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.local1st.muxview.ui

import android.text.format.DateFormat
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Extension
import androidx.compose.material.icons.outlined.Groups
import androidx.compose.material.icons.outlined.Inventory2
import androidx.compose.material.icons.outlined.Memory
import androidx.compose.material.icons.outlined.Psychology
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.outlined.VerifiedUser
import androidx.compose.material.icons.automirrored.outlined.ListAlt
import app.local1st.muxview.agent.AgentClaudeSettings
import app.local1st.muxview.agent.AgentDisplay
import app.local1st.muxview.agent.AgentDocumentKind
import app.local1st.muxview.agent.AgentDocumentSummary
import app.local1st.muxview.agent.AgentPlugins
import app.local1st.muxview.agent.AgentSetupSummary
import app.local1st.muxview.agent.CodexConfigToml
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.InsertDriveFile
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.PanTool
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveMatch
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.AgentSessionScan
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.restingScreens
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus
import androidx.compose.material.icons.outlined.Search
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.withStyle
import app.local1st.muxview.agent.AgentSessionSearch
import app.local1st.muxview.agent.transcript.TranscriptSearch
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * One agent's app on one host: its sessions, a session as a conversation that
 * follows the agent live, starting and continuing sessions in Herdr, and
 * Setup. [host] is the app around it. Mirrors `AgentHomeViewController` in
 * MuxviewUI on iOS.
 */
@Composable
fun AgentApp(home: AgentHome, remote: AgentRemote, host: AgentAppHost) {
    AgentScreens(host) { AgentAppScreen(home, remote, host) }
}

/** What every screen of an agent's lies in, by itself or as an open page of its own. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun AgentScreens(host: AgentAppHost, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalAgentAppName provides host.appName) {
        // The background covers the whole screen, the browser underneath included.
        Surface(
            Modifier.fillMaxSize().semantics { testTagsAsResourceId = true },
            color = MaterialTheme.colorScheme.surface,
            content = content,
        )
    }
}

/**
 * Clear of the keyboard and of the side navigation bar. Each screen draws under the gesture bar
 * itself, its bars floating over its content.
 */
@Composable
internal fun Modifier.agentScreenInsets(): Modifier =
    windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Horizontal)).imePadding()

/** Where the app is: its three tabs, or one of the screens pushed over them. */
internal sealed interface AgentPage {
    data object Home : AgentPage
    /** A conversation: an open page ([OpenPages]) and not one pushed over the list. */
    /** [startedWith]: the message a session started here was given, sent once the agent is ready. */
    /** [clearedFrom]: the session this one took over from after a `/new` in the same pane. */
    /** [find]: the words a search found in it, which Find shows once it opens. */
    data class Session(
        val session: AgentSession?,
        val agent: HerdrAgent?,
        val startedWith: String? = null,
        val clearedFrom: String? = null,
        /** A Codex moved on to a new conversation from here at this time; its log comes with its first message. */
        val newConversationAtMs: Long? = null,
        /** Opened from a search: Find starts on these words. */
        val find: String? = null,
        /** Started from New Session: when Start was tapped (ms). Its Codex thread is one begun since. */
        val startedAtMs: Long? = null,
    ) : AgentPage
    data class Project(val key: String) : AgentPage
    /** New Session, opened from the list or from [project]'s page. */
    data class NewSession(val project: AgentProject?) : AgentPage
    data object Permissions : AgentPage
    data class Documents(val kind: AgentDocumentKind) : AgentPage
    /** [summary] null: a new one. */
    data class Document(val kind: AgentDocumentKind, val summary: AgentDocumentSummary?) : AgentPage
    data object Model : AgentPage
    data class CodexChoice(val key: String) : AgentPage
    data object Plugins : AgentPage
    /** One of the agent's text files, for an app with no file browser ([AgentContext.openFile]). */
    data class File(val path: String) : AgentPage
}

/** Where a search of the sessions' titles and logs is. */
internal sealed interface SearchProgress {
    data object Idle : SearchProgress
    data class Running(val done: Int, val total: Int) : SearchProgress
    data object Finished : SearchProgress
    data class Failed(val message: String) : SearchProgress
}

/**
 * A search of the sessions, kept above the pages: coming back from a session
 * opened from it lands on the same results. Mirrors the search in
 * `AgentHomeViewController` on iOS.
 */
internal class SessionSearch {
    var query by mutableStateOf("")
    /** Logs that matched, by session id, with the words around the match. */
    var hits by mutableStateOf(emptyMap<String, AgentSessionSearch.Hit>())
    var progress by mutableStateOf<SearchProgress>(SearchProgress.Idle)
    private var job: Job? = null

    val isSearching: Boolean get() = AgentSessionSearch.isSearchable(query)

    /**
     * Titles match at once; the logs are searched on the server once the typing
     * pauses, newest first, a batch at a time, and each batch's matches show as
     * they come.
     */
    fun change(text: String, sessions: List<AgentSession>, remote: AgentRemote, scope: CoroutineScope) {
        val query = text.trim()
        val changed = query != this.query.trim()
        this.query = text
        if (!changed) return
        job?.cancel()
        hits = emptyMap()
        if (!AgentSessionSearch.isSearchable(query)) {
            progress = SearchProgress.Idle
            return
        }
        progress = SearchProgress.Running(0, sessions.size)
        job = scope.launch {
            delay(400)
            val byPath = HashMap<String, AgentSession>()
            for (session in sessions) for (path in session.parts) byPath[path] = session
            val searched = HashSet<String>()
            for (batch in AgentSessionSearch.batches(sessions)) {
                val output = withContext(Dispatchers.IO) {
                    runCatching {
                        val text = String(remote.runPacked(AgentSessionSearch.script(query, batch), timeoutSeconds = 180), Charsets.UTF_8)
                        // Only where the conversation shows the words, as Find will.
                        AgentSessionSearch.parse(text).first.mapNotNull { hit ->
                            AgentSessionSearch.verify(hit, query)?.let { AgentSessionSearch.Hit(hit.path, snippet = it) }
                        }
                    }
                }
                ensureActive()
                if (this@SessionSearch.query.trim() != query) return@launch
                val found = output.getOrElse {
                    progress = SearchProgress.Failed(it.message ?: it.toString())
                    return@launch
                }
                val next = hits.toMutableMap()
                for (hit in found) {
                    val session = byPath[hit.path] ?: continue
                    // The newest file of a session is searched first; its words stay.
                    if (next[session.id] == null) next[session.id] = hit
                }
                hits = next
                for (path in batch) byPath[path]?.let { searched += it.id }
                progress = SearchProgress.Running(searched.size, sessions.size)
            }
            progress = SearchProgress.Finished
        }
    }
}

/** What every screen of one agent's app shares. */
internal class AgentContext(val home: AgentHome, val remote: AgentRemote, val app: AgentAppHost) {
    val kind: AgentKind get() = home.kind
    val hostName: String get() = remote.host.name
    val files: AgentFiles get() = app.files

    /**
     * The server answered that it has no `herdr`: nothing can start or continue a
     * session there. Set by whichever screen polled Herdr last.
     */
    var herdrMissing by mutableStateOf(false)

    /**
     * How XFiles starts this agent on this server: New Session and Continue
     * share it, and it is kept until the person picks again.
     */
    var startOptions: AgentStartOptions
        get() = app.memory.startOptions
        set(value) { app.memory.startOptions = value }

    /**
     * The models Codex or Grok Build here listed when last asked
     * ([refreshCodexModels]); null for the other agents, or before the list was
     * read.
     */
    var codexModels by mutableStateOf(app.memory.models)
        private set

    /**
     * Reads Codex's or Grok Build's model list again, at most every few minutes
     * unless [force]d, and keeps it. True when it changed. Call from the main
     * thread.
     */
    suspend fun refreshCodexModels(force: Boolean = false): Boolean {
        if (kind != AgentKind.CODEX && kind != AgentKind.GROK) return false
        if (!CodexModelsClock.claim("${remote.host.id}/${kind.rawValue}", System.currentTimeMillis(), force)) return false
        val read = withContext(Dispatchers.IO) { runCatching { remote.codexModels(home) }.getOrNull() } ?: return false
        if (read == codexModels) return false
        app.memory.models = read
        codexModels = read
        return true
    }

    /** The unsent message of one session on this device. */
    fun draft(session: String): String = app.memory.draft(session)

    fun setDraft(text: String, session: String) = app.memory.setDraft(text, session)

    /** XFiles closed the session's Herdr tab after it sat idle; a message typed into it resumes it. */
    fun closedIdle(session: String): Boolean = app.memory.closedIdle(session)

    fun forgetClosedIdle(session: String) = app.memory.forgetClosedIdle(session)

    /**
     * Closes the tabs XFiles opened on this server whose agents have sat idle
     * past their prompt cache (Muxview's core decides which), and returns their session
     * ids. A few minutes apart at most, unless [force]d, as right after a tab
     * was opened. [keep]: agent or session ids to leave alone. Blocking.
     */
    fun closeIdleTabs(keep: Set<String> = emptySet(), force: Boolean = false): List<String> {
        val closed = runCatching { remote.closeIdleTabs(home, keep, force) }.getOrDefault(emptyList())
        app.memory.noteClosedIdle(closed)
        return closed
    }

    /**
     * A new session can start: Herdr keeps sessions running or Rex is there, and the
     * agent's command exists. A server without either says how to install Herdr instead.
     */
    val canStart: Boolean get() = remote.liveAllowed && home.binaryInstalled && !herdrMissing

    /**
     * Sessions whose logs have been read, by path. Reading the list again asks
     * the server only about logs that changed since. Touched on the main thread.
     */
    var knownSessions: Map<String, AgentSession> = emptyMap()
        private set

    /** Fills in the titles of rows as they come into view; set by the app screen. */
    var details: AgentDetailLoader? = null

    fun remember(sessions: List<AgentSession>) {
        val loaded = sessions.filter { it.detailsLoaded }
        if (loaded.isNotEmpty()) knownSessions = knownSessions + loaded.associateBy { it.path }
    }

    /** Whether the app has a file browser to show the host's files in. */
    val canShowFiles: Boolean get() = app.showFiles != null

    fun showFiles(path: String, open: Boolean = false) {
        app.showFiles?.invoke(path, open)
    }

    /** Puts a page over the one shown; set by the app screen. */
    var push: (AgentPage) -> Unit = {}

    /**
     * Opens a conversation from [from], or the open page that already shows
     * it, with Find on the words a search found.
     */
    fun open(pages: OpenPages, session: AgentPage.Session, from: OpenPage?) {
        val open = pageOf(session, pages)
        if (open != null) session.find?.let { open.session?.find = it }
        pages.show(open ?: sessionPage(this, pages, session), from)
    }

    /** The open page that shows the conversation. */
    fun pageOf(session: AgentPage.Session, pages: OpenPages): OpenPage? =
        pages.pages.firstOrNull { it.session?.shows(session, kind, remote.host.id) == true }

    /** After the agent of [session] started from New Session: a good moment to close the idle tabs, then its conversation. */
    fun openStarted(pages: OpenPages, session: AgentPage.Session, from: OpenPage?) {
        AfterStart.launch { closeIdleTabs(setOfNotNull(session.agent?.id), force = true) }
        open(pages, session, from)
    }

    /**
     * Opens one of the agent's text files to read and change: in the app's
     * own editor when it has a file browser, otherwise on [AgentFileScreen].
     */
    fun openFile(path: String) {
        val show = app.showFiles
        if (show != null) show(path, true) else push(AgentPage.File(path))
    }

    /** `~/.claude/skills/x/SKILL.md`: the way the person knows the folder. */
    fun displayPath(path: String): String {
        val home = home.path
        return AgentDisplay.path(if (path.startsWith(home)) "~/" + kind.folderName + path.removePrefix(home) else path)
    }
}

/** Outlives New Session's form, which goes as its conversation opens. */
private val AfterStart = CoroutineScope(SupervisorJob() + Dispatchers.IO)

/** When each server's Codex model list was last read this run. */
private object CodexModelsClock {
    private val last = HashMap<String, Long>()

    /** [key] is the server and the agent. */
    @Synchronized
    fun claim(key: String, nowMs: Long, force: Boolean): Boolean {
        val previous = last[key]
        if (!force && previous != null && nowMs - previous < 300_000) return false
        last[key] = nowMs
        return true
    }
}

/**
 * Fills in the titles of session rows as they come into view, a batch at a
 * time. A list holds hundreds of sessions, and reading every log at once
 * would keep the server busy for seconds; the first read covers only the
 * list's first page. Port of `AgentSessionDetailLoader` in the iOS app. Used
 * on the main thread.
 */
internal class AgentDetailLoader(
    private val context: AgentContext,
    private val scope: CoroutineScope,
    private val onLoaded: (List<AgentSession>) -> Unit,
) {
    private val waiting = LinkedHashMap<String, AgentSession>()

    /**
     * Asked about, by path and version, so a row that scrolls past twice is
     * read once. A failed read clears its entries; the next scroll asks again.
     */
    private val asked = HashSet<String>()
    private var running = false

    fun want(session: AgentSession) {
        val key = key(session)
        if (!session.needsDetails || key in asked) return
        waiting[key] = session
        startIfIdle()
    }

    private fun startIfIdle() {
        if (running || waiting.isEmpty()) return
        running = true
        scope.launch {
            // A fling settles into one batch instead of a read per row.
            delay(150)
            val batch = waiting.values
                .sortedWith(compareByDescending<AgentSession> { it.mtime }.thenByDescending { it.id })
                .take(BATCH_SIZE)
            for (session in batch) {
                val key = key(session)
                waiting.remove(key)
                asked.add(key)
            }
            val loaded = withContext(Dispatchers.IO) { runCatching { context.remote.withDetails(batch, batch) }.getOrNull() }
            running = false
            if (loaded != null) {
                val done = loaded.filter { it.detailsLoaded }
                // Ones the server did not get to may be asked about again.
                for (session in loaded) if (!session.detailsLoaded) asked.remove(key(session))
                context.remember(done)
                if (done.isNotEmpty()) onLoaded(done)
            } else {
                for (session in batch) asked.remove(key(session))
            }
            startIfIdle()
        }
    }

    companion object {
        const val BATCH_SIZE = 40

        private fun key(session: AgentSession) = "${session.path}|${session.mtime}|${session.size}"

        /** [into] with the loaded sessions put in, where the log is still the one that was read. */
        fun merge(loaded: List<AgentSession>, into: List<AgentSession>): List<AgentSession> {
            val byPath = LinkedHashMap<String, AgentSession>()
            for (session in loaded) byPath.putIfAbsent(session.path, session)
            return into.map { session ->
                val fresh = byPath[session.path]
                if (fresh != null && fresh.mtime == session.mtime && fresh.size == session.size) fresh else session
            }
        }
    }
}

@Composable
private fun AgentAppScreen(home: AgentHome, remote: AgentRemote, host: AgentAppHost) {
    val request = home to remote
    val context = remember(request) { AgentContext(home, remote, host) }
    val own = remember(request, host.openPages == null) { if (host.openPages == null) OwnPages() else null }
    if (own == null) {
        AgentListScreens(context, host.openPages ?: return, onList = true)
        return
    }
    DisposableEffect(own) { onDispose(own::closeAll) }
    val row = own.row
    // The conversations lie over the list, which stays as it was left under them.
    val motion = MaterialTheme.motionScheme
    val over by animateFloatAsState(if (row.shown) 1f else 0f, motion.defaultSpatialSpec(), label = "agent row")
    val place = LocalOpenPlace.current
    var form by remember(request) { mutableStateOf(false) }
    fun press(key: OpenKey): Boolean = row.press(key) || when (key) {
        OpenKey.Action.CLOSE -> row.current?.takeIf { row.shown }?.let(row::close) != null
        OpenKey.Action.NEW_SESSION -> context.canStart.also { if (it) form = true }
        OpenKey.Action.NEW_TERMINAL -> host.openTerminal?.invoke(null) != null
        else -> false
    }
    OpenLayer(visible = over < 1f, place = place.copy(shown = place.shown && !row.shown)) {
        AgentListScreens(context, own, onList = !row.shown)
    }
    val direction = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1 else 1
    val newSession = stringResource(R.string.agent_new_session)
    val terminal = stringResource(R.string.agent_open_terminal)
    OpenRowHost(
        row = row,
        visible = over > 0f,
        shown = place.shown && !form,
        modifier = Modifier.onPreviewKeyEvent { event ->
            event.type == KeyEventType.KeyDown && !form && OpenKeys.of(event.nativeKeyEvent, inTerminal = false)?.let(::press) == true
        }.graphicsLayer {
            alpha = over.coerceIn(0f, 1f)
            translationX = (1f - over) * size.width / 4 * direction
        },
        newItems = {
            listOfNotNull(
                OpenNew(newSession, Icons.Outlined.Edit, listOf(OpenNew.Choice(home.kind.displayName, mark = OpenMark.Agent(home.kind)) { form = true }))
                    .takeIf { context.canStart },
                host.openTerminal?.let { open ->
                    OpenNew(terminal, Icons.Outlined.Terminal, listOf(OpenNew.Choice(remote.host.name) { open(null) }))
                },
            )
        },
        onBack = own::back,
        onClose = row::close,
    )
    if (form) {
        AgentNewSessionForm(context, own, from = null) { form = false }
    }
}

/** The row an agent's screens keep for themselves, in an app that keeps none for them. */
private class OwnPages : OpenPages {
    val row = OpenRow()
    override val pages: List<OpenPage> get() = row.pages

    override fun show(page: OpenPage, from: OpenPage?) {
        if (page !in row.pages) {
            page.openedFrom = from
            row.insert(page, from)
        }
        row.select(page)
    }

    override fun back(page: OpenPage) {
        val origin = page.openedFrom?.takeIf { it in row.pages }
        if (origin != null) row.select(origin) else row.hide()
        if (page.isOver()) row.close(page)
    }

    override fun close(page: OpenPage) = row.close(page)

    fun closeAll() = row.pages.toList().forEach(row::close)
}

/**
 * New Session by itself over whatever shows, for the New menus of what is open: the folders the
 * agent worked in are read while it is up. Its conversation opens in the app's [AgentAppHost.openPages].
 */
@Composable
fun AgentNewSession(home: AgentHome, remote: AgentRemote, host: AgentAppHost, from: OpenPage?, onClose: () -> Unit) {
    val pages = host.openPages ?: return
    val context = remember(home, remote) { AgentContext(home, remote, host) }
    AgentScreens(host) { AgentNewSessionForm(context, pages, from, onClose) }
}

@Composable
private fun AgentNewSessionForm(context: AgentContext, pages: OpenPages, from: OpenPage?, onClose: () -> Unit) {
    var projects by remember { mutableStateOf(emptyList<AgentProject>()) }
    LaunchedEffect(context) {
        val found = withContext(Dispatchers.IO) { runCatching { context.remote.sessions(context.home, context.knownSessions) } }
        projects = AgentSessionScan.projects(found.getOrDefault(emptyList())).filter { it.cwd != null }
    }
    BackHandler(onBack = onClose)
    Surface(Modifier.fillMaxSize().testTag("xfiles_agent_new_form"), color = MaterialTheme.colorScheme.surface) {
        Box(Modifier.agentScreenInsets()) {
            AgentNewSessionScreen(context, projects, selected = null, onCancel = onClose) { agent, prompt, tappedAt ->
                context.openStarted(pages, AgentPage.Session(null, agent, prompt, startedAtMs = tappedAt), from)
                onClose()
            }
        }
    }
}

/** An agent's list and the screens pushed over it. Its conversations open in [pages]. */
@Composable
private fun AgentListScreens(
    context: AgentContext,
    pages: OpenPages,
    /** The list is what the person looks at, and not one of its conversations. */
    onList: Boolean,
) {
    val home = context.home
    val remote = context.remote
    val host = context.app
    val from = LocalOpenPage.current
    val shown = LocalOpenPlace.current.shown && onList
    var stack by remember(context) { mutableStateOf(listOf<AgentPage>(AgentPage.Home)) }
    var sessions by remember(context) { mutableStateOf<List<AgentSession>?>(null) }
    var loadError by remember(context) { mutableStateOf<String?>(null) }
    var reload by remember(context) { mutableIntStateOf(0) }
    // Kept here, above the pages: coming back from a pushed screen lands on the tab it was opened from.
    var tab by remember(context) { mutableStateOf(HomeTab.SESSIONS) }
    // Counts and current values for the Setup rows, in one exec; read again on every return to Setup.
    var setup by remember(context) { mutableStateOf<AgentSetupSummary?>(null) }
    // Sessions shown in the list, a page at a time; their titles are read as they come into view.
    var shownSessions by remember(context) { mutableIntStateOf(SESSIONS_PAGE) }
    val search = remember(context) { SessionSearch() }

    fun push(page: AgentPage) {
        if (page is AgentPage.Session) context.open(pages, page, from) else stack = stack + page
    }
    fun pop() { if (stack.size > 1) stack = stack.dropLast(1) else host.close() }
    SideEffect { context.push = ::push }

    val scope = rememberCoroutineScope()
    remember(context) {
        AgentDetailLoader(context, scope) { loaded -> sessions = sessions?.let { AgentDetailLoader.merge(loaded, it) } }
            .also { context.details = it }
    }

    // The list is read again whenever a pushed screen or a conversation is left: titles and times may have changed.
    LaunchedEffect(context, reload, stack.size, shown) {
        if (stack.size > 2 || !shown) return@LaunchedEffect
        val known = context.knownSessions
        val result = withContext(Dispatchers.IO) { runCatching { remote.sessions(home, known) } }
        result.onSuccess { context.remember(it); sessions = it; loadError = null }
            .onFailure { if (sessions == null) loadError = it.message ?: it.toString() }
    }

    LaunchedEffect(tab, stack.size, shown) {
        if (tab != HomeTab.SETUP || stack.size != 1 || !shown) return@LaunchedEffect
        val summary = withContext(Dispatchers.IO) {
            runCatching { AgentSetupSummary.parse(remote.run(AgentSetupSummary.command(home), timeoutSeconds = 30)) }.getOrNull()
        }
        if (summary != null) setup = summary
        // The model row names Codex's models as its list does.
        context.refreshCodexModels()
    }
    val projectNames = remember(sessions) {
        AgentSessionScan.projects(sessions.orEmpty()).associate { AgentPath.lastComponent(it.key) to it.name }
    }

    // In a tab the list is not left by Back: the tab's own × closes it.
    BackHandler(stack.size > 1 || !LocalOpenPlace.current.isTab) { pop() }

    Box(Modifier.fillMaxSize()) {
        AnimatedContent(
            targetState = stack,
            modifier = Modifier.fillMaxSize().agentScreenInsets(),
            contentKey = { it.last() },
            transitionSpec = pageMotion { it.size },
            label = "agent page",
        ) { screens ->
            when (val page = screens.last()) {
                AgentPage.Home -> AgentHome(
                    context = context,
                    sessions = sessions,
                    loadError = loadError,
                    tab = tab,
                    onTab = { tab = it },
                    shownSessions = shownSessions,
                    onMore = { shownSessions += SESSIONS_PAGE },
                    search = search,
                    onSearch = { text -> search.change(text, sessions.orEmpty(), remote, scope) },
                    setup = setup,
                    onOpen = ::push,
                    onNewSession = { push(AgentPage.NewSession(it)) },
                    onClose = { host.close() },
                )
                // Never on the stack: `push` opens it as a page of its own.
                is AgentPage.Session -> Unit
                is AgentPage.Project -> AgentProjectScreen(
                    context = context,
                    project = AgentSessionScan.projects(sessions.orEmpty()).firstOrNull { it.key == page.key },
                    onOpen = ::push,
                    onNewSession = { push(AgentPage.NewSession(it)) },
                    onBack = ::pop,
                )
                is AgentPage.NewSession -> AgentNewSessionScreen(
                    context = context,
                    projects = AgentSessionScan.projects(sessions.orEmpty()).filter { it.cwd != null },
                    selected = page.project,
                    onCancel = ::pop,
                    onStarted = { agent, prompt, tappedAt ->
                        context.openStarted(pages, AgentPage.Session(null, agent, prompt, startedAtMs = tappedAt), from)
                        reload++
                        // The conversation takes the form's place: Back from it goes where New Session was opened.
                        if (stack.lastOrNull() == page) stack = stack.dropLast(1)
                    },
                )
                AgentPage.Permissions -> AgentPermissionsScreen(context, onBack = ::pop)
                is AgentPage.Documents -> AgentDocumentListScreen(
                    context = context,
                    kind = page.kind,
                    projectNames = projectNames,
                    onOpen = { push(AgentPage.Document(page.kind, it)) },
                    onBack = ::pop,
                )
                is AgentPage.Document -> AgentDocumentEditorScreen(context, page.kind, page.summary, onDone = ::pop)
                AgentPage.Model -> ModelChoice(context, setup, onBack = ::pop)
                is AgentPage.CodexChoice -> CodexChoice(context, page.key, setup, onBack = ::pop)
                is AgentPage.File -> AgentFileScreen(context, page.path, onBack = ::pop)
                AgentPage.Plugins -> if (context.kind == AgentKind.CODEX) {
                    CodexPluginsScreen(context, setup?.codexPlugins.orEmpty(), onBack = ::pop)
                } else AgentPluginsScreen(
                    context = context,
                    installed = setup?.installedPlugins?.let(AgentPlugins::installed).orEmpty(),
                    enabled = setup?.settings?.let { runCatching { AgentClaudeSettings(it) }.getOrNull() }?.enabledPlugins.orEmpty(),
                    onBack = ::pop,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AgentHome(
    context: AgentContext,
    sessions: List<AgentSession>?,
    loadError: String?,
    tab: HomeTab,
    onTab: (HomeTab) -> Unit,
    shownSessions: Int,
    onMore: () -> Unit,
    search: SessionSearch,
    onSearch: (String) -> Unit,
    setup: AgentSetupSummary?,
    onOpen: (AgentPage) -> Unit,
    onNewSession: (AgentProject?) -> Unit,
    onClose: () -> Unit,
) {
    var live by remember { mutableStateOf<AgentLiveState?>(null) }
    // How much each finished or idle agent still runs in the background, by
    // agent id, as the bottom of its screen shows it.
    var backgrounds by remember { mutableStateOf(emptyMap<String, Int>()) }
    // Agents whose screen shows a picker Herdr reads as idle (Codex's
    // "Implement this plan?"), by agent id: shown as waiting.
    var asking by remember { mutableStateOf(emptySet<String>()) }
    var menu by remember { mutableStateOf(false) }

    val place = LocalOpenPlace.current
    // Who is working or waiting, from Herdr (or Rex), while the person looks at this screen.
    LaunchedEffect(context, place.shown) {
        if (!place.shown) return@LaunchedEffect
        var polls = 0
        while (true) {
            if (!context.remote.liveAllowed) {
                live = null
            } else {
                polls++
                val readsScreens = polls % 2 == 1
                val (state, screens) = withContext(Dispatchers.IO) {
                    val listed = runCatching { context.remote.liveState() }.getOrNull()
                    // A /new typed at the desk leaves Herdr, without its hook, naming the
                    // session before; the list shows the one the pane runs now.
                    val state = if (context.kind == AgentKind.CLAUDE && listed is AgentLiveState.Running) {
                        AgentLiveState.Running(context.remote.followClears(context.home, listed.agents))
                    } else {
                        listed
                    }
                    // Herdr calls an agent that ended its turn finished, even while it runs
                    // work in the background, and a Codex waiting at one of its pickers
                    // idle; their screens say. Every other poll.
                    val screens = if (readsScreens && state is AgentLiveState.Running) {
                        val resting = state.agents.filter { it.kind == context.kind && it.status.acceptsPrompt }
                        if (resting.isEmpty()) emptyMap() else runCatching { context.remote.restingScreens(resting) }.getOrNull()
                    } else {
                        null
                    }
                    state to screens
                }
                screens?.let { found ->
                    backgrounds = found.mapValues { it.value.background }.filterValues { it > 0 }
                    asking = found.filterValues { it.asking }.keys
                }
                if (state != null) {
                    live = markingAsking(state, asking)
                    context.herdrMissing = state == AgentLiveState.NotInstalled
                }
                // Tabs that sat idle past the prompt cache close, a few minutes apart at most;
                // the list then shows those sessions as not running.
                val closed = withContext(Dispatchers.IO) { context.closeIdleTabs() }
                if (closed.isNotEmpty()) {
                    withContext(Dispatchers.IO) { runCatching { context.remote.liveState() }.getOrNull() }?.let { live = it }
                }
            }
            delay(3_000)
        }
    }

    AgentFloatingScaffold(
        topBar = { scrollBehavior ->
            // The bar, the large title and the search field collapse as one, under the status-bar strip.
            CollapsingTopBar(scrollBehavior, Modifier.openSwipe(place.slide)) {
                TopAppBar(
                    windowInsets = TopAppBarDefaults.windowInsets.only(WindowInsetsSides.Horizontal),
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = Color.Transparent,
                        scrolledContainerColor = Color.Transparent,
                    ),
                    // The large title follows under the bar.
                    title = {},
                    // A tab has its own ×.
                    navigationIcon = {
                        if (!place.isTab) {
                            TooltipIconButton(
                                stringResource(R.string.agent_close),
                                Icons.Outlined.Close,
                                modifier = Modifier.testTag("xfiles_agent_close"),
                                onClick = onClose,
                            )
                        }
                    },
                    actions = {
                        // Only what the app around the screens offers: without a browser or a terminal, no menu.
                        val openTerminal = context.app.openTerminal
                        if (context.canShowFiles || openTerminal != null) {
                            TooltipIconButton(stringResource(R.string.agent_more), Icons.Outlined.MoreVert) { menu = true }
                            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                                if (context.canShowFiles) {
                                    DropdownMenuItem(
                                        text = { Text(stringResource(R.string.agent_show_files)) },
                                        onClick = { menu = false; context.showFiles(context.home.path, open = true) },
                                    )
                                }
                                if (openTerminal != null) {
                                    DropdownMenuItem(
                                        text = { Text(stringResource(R.string.agent_open_terminal)) },
                                        onClick = { menu = false; openTerminal(null) },
                                    )
                                }
                            }
                        }
                    },
                )
                AgentTitle(context.kind, context.hostName)
                // The search field rides with the bar, so it keeps its focus and words
                // while the list under it scrolls or turns into results.
                if (tab == HomeTab.SESSIONS && sessions != null) {
                    SessionSearchField(search.query, "xfiles_agent_search", onSearch)
                }
            }
        },
        // A server without Herdr or Rex cannot start one; its card says how to install Herdr.
        bottomBar = { HomeToolbar(tab, onTab, onNewSession = if (context.canStart) ({ onNewSession(null) }) else null) },
    ) { padding ->
        when (tab) {
            HomeTab.SESSIONS -> SessionsTab(
                context = context,
                sessions = sessions,
                loadError = loadError,
                live = live,
                backgrounds = backgrounds,
                // The app only opens where Herdr keeps sessions running or Rex is there, but
                // the server may not have the program yet. Herdr's session hook is not offered here: it
                // changes the agent's own settings, so a running session's screen asks for
                // it when the person wants that session's whole conversation.
                herdrMissing = live == AgentLiveState.NotInstalled,
                shownSessions = shownSessions,
                onMore = onMore,
                search = search,
                padding = padding,
                onOpen = onOpen,
            )
            HomeTab.PROJECTS -> ProjectsTab(context, sessions, padding, onOpen)
            HomeTab.SETUP -> SetupTab(context, setup, padding, onOpen)
        }
    }
}

@Composable
internal fun SessionSearchField(query: String, tag: String, onSearch: (String) -> Unit) {
    Surface(color = Color.Transparent) {
        TextField(
            value = query,
            onValueChange = onSearch,
            singleLine = true,
            shape = CircleShape,
            colors = TextFieldDefaults.colors(
                focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                focusedIndicatorColor = Color.Transparent,
                unfocusedIndicatorColor = Color.Transparent,
            ),
            placeholder = { Text(stringResource(R.string.agent_search_sessions)) },
            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
            trailingIcon = if (query.isEmpty()) null else {
                {
                    TooltipIconButton(
                        stringResource(R.string.agent_close),
                        Icons.Outlined.Close,
                        modifier = Modifier.testTag(tag + "_clear"),
                    ) { onSearch("") }
                }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            modifier = Modifier.fillMaxWidth().padding(horizontal = GroupInset, vertical = 8.dp).testTag(tag),
        )
    }
}

@Composable
private fun SessionsTab(
    context: AgentContext,
    sessions: List<AgentSession>?,
    loadError: String?,
    live: AgentLiveState?,
    backgrounds: Map<String, Int>,
    herdrMissing: Boolean,
    shownSessions: Int,
    onMore: () -> Unit,
    search: SessionSearch,
    padding: PaddingValues,
    onOpen: (AgentPage) -> Unit,
) {
    if (sessions == null) {
        Column(Modifier.fillMaxSize().padding(padding), Arrangement.Center, Alignment.CenterHorizontally) {
            if (loadError != null) Text(loadError, Modifier.padding(24.dp), color = MaterialTheme.colorScheme.error)
            else LoadingIndicator()
        }
        return
    }
    val agents = (live as? AgentLiveState.Running)?.agents.orEmpty()
    val match = remember(sessions, agents) { AgentLiveMatch.match(sessions, agents, context.kind) }
    val android = LocalContext.current
    if (search.isSearching && sessions.isNotEmpty()) {
        SearchResults(context, sessions, match, search, android, padding, onOpen)
    } else {
        SessionList(context, sessions, match, backgrounds, herdrMissing, shownSessions, onMore, android, padding, onOpen)
    }
}

/** The sessions a search found, newest first, each with the words around the match. */
@Composable
private fun SearchResults(
    context: AgentContext,
    sessions: List<AgentSession>,
    match: AgentLiveMatch.Result,
    search: SessionSearch,
    android: android.content.Context,
    padding: PaddingValues,
    onOpen: (AgentPage) -> Unit,
) {
    val query = search.query.trim()
    val found = sessions.filter { it.id in search.hits || AgentSessionSearch.titleMatches(it, query) }
    LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_results"), contentPadding = listPadding(padding)) {
        if (found.isNotEmpty()) item(key = "results-top") { Spacer(Modifier.height(8.dp)) }
        itemsIndexed(found, key = { _, it -> "result-" + it.id }) { index, session ->
            WantDetails(context, session)
            val agent = match.bySession[session.id]
            SessionRow(
                session, agent, session.projectName.orEmpty(), android, Segment(index, found.size),
                snippet = search.hits[session.id]?.snippet, query = query,
                tag = "xfiles_agent_result_" + session.id.take(8),
            ) {
                // The session opens with the words found, as Find shows them.
                onOpen(AgentPage.Session(session, agent, find = query))
            }
        }
        when (val progress = search.progress) {
            is SearchProgress.Running -> item(key = "progress") {
                Row(
                    Modifier.fillMaxWidth().padding(16.dp).testTag("xfiles_agent_search_progress"),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    LoadingIndicator(Modifier.size(SmallIndicator))
                    Text(
                        stringResource(R.string.agent_search_progress, minOf(progress.done, progress.total), progress.total),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            is SearchProgress.Failed -> item(key = "failed") {
                Text(
                    stringResource(R.string.agent_search_failed, progress.message),
                    Modifier.padding(16.dp),
                    color = MaterialTheme.colorScheme.error,
                )
            }
            SearchProgress.Finished -> if (found.isEmpty()) {
                item(key = "none") {
                    Text(
                        stringResource(R.string.agent_search_none),
                        Modifier.padding(24.dp).testTag("xfiles_agent_search_none"),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            SearchProgress.Idle -> {}
        }
    }
}

@Composable
private fun SessionList(
    context: AgentContext,
    sessions: List<AgentSession>,
    match: AgentLiveMatch.Result,
    backgrounds: Map<String, Int>,
    herdrMissing: Boolean,
    shownSessions: Int,
    onMore: () -> Unit,
    android: android.content.Context,
    padding: PaddingValues,
    onOpen: (AgentPage) -> Unit,
) {
    val liveSessions = sessions.filter { it.id in match.bySession }
    val older = sessions.filter { it.id !in match.bySession }
    val rest = older.take(shownSessions)
    // Running, with a session id, but its log is not listed yet (a session started a moment ago).
    val listedIds = remember(sessions) { sessions.map { it.id }.toSet() }
    val notListed = match.bySession.filterKeys { it !in listedIds }.toSortedMap().values.toList()
    val nowCount = liveSessions.size + notListed.size + match.unmatched.size
    // Rows that come into "Now", and the Herdr banner, go above whatever is on screen. A LazyColumn
    // keeps the row at its top in place when rows are added above it, so a list at its top kept
    // "Today" there and the new rows slid away under the bars, which stayed out. That happened every
    // time a session page was left: the list is back before Herdr's first answer, then every
    // running agent arrives at once. A list at its top stays at its top; the request is made here,
    // in composition, so it applies before the new rows are measured.
    val listState = rememberLazyListState()
    val head = nowCount to herdrMissing
    val shownHead = remember { arrayOf(head) }
    if (shownHead[0] != head) {
        shownHead[0] = head
        if (Snapshot.withoutReadObservation { listState.firstVisibleItemIndex } == 0) listState.requestScrollToItem(0)
    }
    val days = remember(rest) { byDay(rest) }
    LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_sessions"), state = listState, contentPadding = listPadding(padding)) {
        if (herdrMissing) {
            item(key = "banner") {
                BannerCard(
                    title = stringResource(R.string.agent_mux_tip_missing_title, stringResource(R.string.agent_mux_herdr)),
                    body = appString(R.string.agent_keep_body, context.hostName),
                    action = context.app.installHerdr?.let { stringResource(R.string.agent_mux_tip_how_install) },
                    busy = false,
                    error = null,
                    tag = "xfiles_agent_install_herdr",
                    // The app's guide checks the server and shows the install command for it.
                    onAction = { context.app.installHerdr?.invoke() },
                )
            }
        }
        if (nowCount > 0) {
            item(key = "now") { GroupHeader(stringResource(R.string.agent_now)) }
            itemsIndexed(liveSessions, key = { _, it -> "live-" + it.id }) { index, session ->
                WantDetails(context, session)
                val agent = match.bySession[session.id]
                SessionRow(
                    session, agent, session.projectName.orEmpty(), android, Segment(index, nowCount),
                    background = agent?.let { backgrounds[it.id] } ?: 0,
                ) {
                    onOpen(AgentPage.Session(session, agent))
                }
            }
            // Pane ids repeat across Herdr sessions; the id carries the session.
            itemsIndexed(notListed + match.unmatched, key = { _, it -> "pane-" + it.id }) { index, agent ->
                LiveOnlyRow(agent, Segment(liveSessions.size + index, nowCount), background = backgrounds[agent.id] ?: 0) {
                    onOpen(AgentPage.Session(null, agent))
                }
            }
        }
        if (sessions.isEmpty() && nowCount == 0) {
            item(key = "empty") {
                Text(
                    stringResource(R.string.agent_no_sessions),
                    Modifier.padding(24.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        days.forEach { (day, list) ->
            item(key = "day-$day") { GroupHeader(day) }
            itemsIndexed(list, key = { _, it -> it.id }) { index, session ->
                WantDetails(context, session)
                SessionRow(session, null, session.projectName.orEmpty(), android, Segment(index, list.size), tag = "xfiles_agent_session_" + session.id.take(8)) {
                    onOpen(AgentPage.Session(session, null))
                }
            }
        }
        // The end of the rows shown so far; the next page comes as it scrolls in.
        if (older.size > rest.size) {
            item(key = "more") {
                LoadingMoreRow()
                LaunchedEffect(shownSessions) { onMore() }
            }
        }
    }
}

/** Sessions, newest first, under the day each was last written ("Today"). */
internal fun byDay(sessions: List<AgentSession>): List<Pair<String, List<AgentSession>>> = sessions.groupBy { session ->
    DateUtils.getRelativeTimeSpanString(
        (session.mtime * 1000).toLong(), System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS,
        DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR,
    ).toString()
}.toList()

/** The end of the rows shown so far, while the next page comes. */
@Composable
internal fun LoadingMoreRow() {
    Row(
        Modifier.fillMaxWidth().padding(16.dp).testTag("xfiles_agent_loading_more"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        LoadingIndicator(Modifier.size(SmallIndicator))
        Text(
            stringResource(R.string.agent_sessions_loading_more),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** A page of the session list. */
internal const val SESSIONS_PAGE = 50

/** A row on screen asks for its title, once per version of its log. */
@Composable
private fun WantDetails(context: AgentContext, session: AgentSession) {
    LaunchedEffect(session.path, session.mtime, session.size, session.detailsLoaded) {
        context.details?.want(session)
    }
}

@Composable
private fun BannerCard(
    title: String,
    body: String,
    /** Null: the card only tells. */
    action: String?,
    busy: Boolean,
    error: String?,
    tag: String,
    onAction: () -> Unit,
) {
    // The app's own tip card: rounded, on a raised tone, its action at the end.
    Surface(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        shape = RoundedCornerShape(28.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(Modifier.padding(start = 24.dp, end = 12.dp, top = 20.dp, bottom = 8.dp)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(end = 12.dp),
            )
            Spacer(Modifier.height(6.dp))
            Text(
                body,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(end = 12.dp),
            )
            if (error != null) {
                Spacer(Modifier.height(6.dp))
                Text(
                    error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(end = 12.dp),
                )
            }
            Spacer(Modifier.height(if (action != null) 8.dp else 12.dp))
            if (action != null) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton(onClick = onAction, enabled = !busy, modifier = Modifier.testTag(tag)) {
                        if (busy) {
                            LoadingIndicator(Modifier.size(SmallIndicator))
                            Spacer(Modifier.width(8.dp))
                        }
                        Text(action)
                    }
                }
            }
        }
    }
}

@Composable
internal fun SectionHeader(text: String) {
    // In the accent colour, as the app's Settings heads its sections.
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 6.dp),
    )
}

/** A list row's distance from the screen's edges; its text keeps 16 dp from them. */
private val RowGutter = 8.dp

/** Rows are rounded like the browser's and Settings' rows, with no line between them. */
private val RowShape = RoundedCornerShape(12.dp)

/**
 * A row of a list: in from the edges and rounded, so a press shows as a
 * rounded tint rather than an edge-to-edge band. Pad its content by 8 dp
 * across after this, so its text lines up with headers and footnotes.
 */
internal fun Modifier.agentRow(
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    onClickLabel: String? = null,
): Modifier = fillMaxWidth()
    .padding(horizontal = RowGutter)
    .clip(RowShape)
    .then(if (onClick != null) Modifier.clickable(enabled = enabled, onClickLabel = onClickLabel, onClick = onClick) else Modifier)

/** How screens follow one another: one that lies deeper comes in from the end, and leaves towards it. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun <T> pageMotion(depth: (T) -> Int): AnimatedContentTransitionScope<T>.() -> ContentTransform {
    val motion = MaterialTheme.motionScheme
    val shift = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1 else 1
    return {
        val spatial = motion.defaultSpatialSpec<IntOffset>()
        val effects = motion.defaultEffectsSpec<Float>()
        when {
            depth(targetState) > depth(initialState) ->
                (slideInHorizontally(spatial) { shift * it / 4 } + fadeIn(effects)) togetherWith fadeOut(effects)
            depth(targetState) < depth(initialState) ->
                (fadeIn(effects) togetherWith (slideOutHorizontally(spatial) { shift * it / 4 } + fadeOut(effects)))
                    .apply { targetContentZIndex = -1f }
            else -> fadeIn(effects) togetherWith fadeOut(effects)
        }
    }
}

/** The size of a loading indicator inside a row or a button, as the browser's rows use. */
internal val SmallIndicator = 24.dp

/** A list's padding under a floating bar: clear of the bar at rest, and of the gesture bar at the end. */
internal fun listPadding(padding: PaddingValues) = PaddingValues(
    top = padding.calculateTopPadding(),
    bottom = padding.calculateBottomPadding() + 8.dp,
)

/**
 * A page whose bar floats over its content, as the app's viewers' bars do: the content scrolls
 * under it, and the bar collapses with the content and comes back with it, never faster than the
 * content ([rememberFloatingTopBarBehavior], Material's own enterAlways). [topBar] is handed the
 * behaviour for its [FloatingTopAppBar] (or a [CollapsingTopBar]); [scrollableState] is the page's list when
 * it opens away from its start. [content] gets the padding that keeps its first row clear of the
 * bar (shrinking as the bar collapses) and its last clear of the gesture bar ([bottomBar]'s height
 * instead, when there is one: it floats over the content too).
 */
@Composable
internal fun AgentFloatingScaffold(
    topBar: @Composable (TopAppBarScrollBehavior) -> Unit,
    modifier: Modifier = Modifier,
    scrollableState: ScrollableState? = null,
    bottomBar: @Composable () -> Unit = {},
    content: @Composable (PaddingValues) -> Unit,
) {
    val scrollBehavior = rememberFloatingTopBarBehavior(scrollableState = scrollableState)
    // The bars blur the content under them, as on iOS.
    val backdrop = rememberBackdrop()
    CompositionLocalProvider(LocalBackdrop provides backdrop) {
        Scaffold(
            modifier = modifier.fillMaxSize(),
            containerColor = MaterialTheme.colorScheme.surface,
            topBar = { topBar(scrollBehavior) },
            bottomBar = bottomBar,
        ) { padding ->
            // Only the page's own scrolling moves the bar: the message field in the bottom bar
            // scrolling its text must leave the page where it is.
            Box(
                Modifier
                    .fillMaxSize()
                    .backdropSource(backdrop)
                    // Inside what the bars blur, so the blur is of the page as it shows.
                    .background(MaterialTheme.colorScheme.surface)
                    .nestedScroll(scrollBehavior.nestedScrollConnection),
                propagateMinConstraints = true,
            ) {
                content(padding)
            }
        }
    }
}

/** The words and color for a session's state, shared by the lists and the session screen. */
@Composable
internal fun statusLabel(status: HerdrAgentStatus): Pair<String, Color> = when (status) {
    HerdrAgentStatus.BLOCKED -> stringResource(R.string.agent_waiting) to MaterialTheme.colorScheme.tertiary
    HerdrAgentStatus.WORKING -> stringResource(R.string.agent_working) to MaterialTheme.colorScheme.primary
    HerdrAgentStatus.DONE -> stringResource(R.string.agent_finished) to MaterialTheme.colorScheme.onSurfaceVariant
    HerdrAgentStatus.IDLE, HerdrAgentStatus.UNKNOWN -> stringResource(R.string.agent_ready) to MaterialTheme.colorScheme.onSurfaceVariant
}

/** "Finished · 2 in the background" for an agent that ended its turn with work still running. */
@Composable
private fun statusWords(status: HerdrAgentStatus, background: Int): Pair<String, Color> {
    val (label, color) = statusLabel(status)
    if (background <= 0 || !status.acceptsPrompt) return label to color
    return stringResource(R.string.agent_status_background, label, background) to color
}

/**
 * A session in its group: what its agent is doing ahead of its words when it runs, its title, its
 * state and project under it, and its time at the end. `background`: how much the agent still runs
 * in the background, for one that ended its turn.
 */
@Composable
internal fun SessionRow(
    session: AgentSession,
    agent: HerdrAgent?,
    projectName: String?,
    android: android.content.Context,
    segment: Segment,
    background: Int = 0,
    /** The words a search found, shown under the row's own line with the match in bold. */
    snippet: String? = null,
    query: String = "",
    tag: String? = null,
    enabled: Boolean = true,
    /** The tap started network work: a spinner where the time goes. */
    busy: Boolean = false,
    /** Why the last tap came to nothing. */
    error: String? = null,
    onClick: () -> Unit,
) {
    val time = remember(session.mtime) { DateFormat.getTimeFormat(android).format(java.util.Date((session.mtime * 1000).toLong())) }
    Row(
        Modifier.segmentRow(segment, MaterialTheme.colorScheme.surfaceContainer, enabled, onClick)
            .then(if (tag != null) Modifier.testTag(tag) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        agent?.let { AgentStateBadge(it.status) }
        Column(Modifier.weight(1f)) {
            Text(
                // A title not read yet shows as a quiet mark, not as "Untitled".
                session.displayTitle ?: if (session.needsDetails) "…" else stringResource(R.string.agent_untitled),
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            val project = projectName?.takeIf { it.isNotEmpty() }
            if (agent != null || project != null) {
                StatusLine(agent?.let { statusWords(it.status, background) }, project)
            }
            if (snippet != null) {
                val words = "…$snippet…"
                val bold = TranscriptSearch.ranges(query, words)
                Text(
                    buildAnnotatedString {
                        append(words)
                        for (range in bold) {
                            addStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.onSurface), range.first, range.last + 1)
                        }
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
            if (error != null) {
                Text(
                    error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(top = 2.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        if (busy) LoadingIndicator(Modifier.size(SmallIndicator))
        else Text(time, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun LiveOnlyRow(agent: HerdrAgent, segment: Segment, background: Int = 0, onClick: () -> Unit) {
    val (label, color) = statusWords(agent.status, background)
    Row(
        Modifier.segmentRow(segment, MaterialTheme.colorScheme.surfaceContainer, onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        AgentStateBadge(agent.status)
        Column(Modifier.weight(1f)) {
            Text(
                agent.sessionTitle ?: stringResource(R.string.agent_untitled),
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            StatusLine(label to color, agent.cwd?.let(AgentPath::lastComponent))
        }
    }
}

/** A row's second line: what its agent is doing, in the state's colour, then its project. */
@Composable
private fun StatusLine(status: Pair<String, Color>?, project: String?) {
    Text(
        buildAnnotatedString {
            status?.let { (label, color) ->
                withStyle(SpanStyle(color = color, fontWeight = FontWeight.SemiBold)) { append(label) }
            }
            if (project != null) {
                if (status != null) append(" · ")
                append(project)
            }
        },
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun ProjectsTab(context: AgentContext, sessions: List<AgentSession>?, padding: PaddingValues, onOpen: (AgentPage) -> Unit) {
    val projects = remember(sessions) { AgentSessionScan.projects(sessions.orEmpty()) }
    LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_projects"), contentPadding = listPadding(padding)) {
        if (projects.isEmpty()) {
            item {
                Text(stringResource(R.string.agent_no_sessions), Modifier.padding(24.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        } else {
            item(key = "top") { Spacer(Modifier.height(8.dp)) }
        }
        itemsIndexed(projects, key = { _, it -> it.key }) { index, project ->
            // The project's name and folder come from its newest log.
            project.sessions.firstOrNull()?.let { WantDetails(context, it) }
            Row(
                Modifier.segmentRow(Segment(index, projects.size), MaterialTheme.colorScheme.surfaceContainer) { onOpen(AgentPage.Project(project.key)) }
                    .padding(start = 16.dp, end = 20.dp, top = 12.dp, bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                FolderBadge()
                Column(Modifier.weight(1f)) {
                    Text(project.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    project.cwd?.let(AgentDisplay::path)?.let {
                        Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                Text(project.sessions.size.toString(), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
internal fun NavRow(
    icon: ImageVector?,
    title: String,
    detail: String? = null,
    value: String? = null,
    tag: String? = null,
    detailLines: Int = 1,
    /** The tap started network work: a spinner where the value goes. */
    busy: Boolean = false,
    destructive: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
    /** In a group (the home's Setup and a project's page): its icon in a circle, on the group's tone. */
    segment: Segment? = null,
    onClick: () -> Unit,
) {
    val tint = if (destructive) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        (if (segment != null) {
            Modifier.segmentRow(segment, MaterialTheme.colorScheme.surfaceContainer, onClick = onClick).padding(start = 16.dp, end = 20.dp, top = 8.dp, bottom = 8.dp)
        } else {
            Modifier.agentRow(onClick).padding(horizontal = 8.dp, vertical = 12.dp)
        }).then(if (tag != null) Modifier.testTag(tag) else Modifier),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (segment != null) 16.dp else 14.dp),
    ) {
        if (icon != null) {
            if (segment != null) IconBadge(icon, destructive) else Icon(icon, contentDescription = null, tint = tint)
        }
        Column(Modifier.weight(1f)) {
            Text(
                title,
                style = MaterialTheme.typography.bodyLarge,
                color = if (destructive) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!detail.isNullOrEmpty()) {
                Text(
                    detail,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = detailLines,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        when {
            busy -> LoadingIndicator(Modifier.size(SmallIndicator))
            trailing != null -> trailing()
            value != null -> Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun SetupTab(context: AgentContext, setup: AgentSetupSummary?, padding: PaddingValues, onOpen: (AgentPage) -> Unit) {
    val kind = context.kind
    val home = context.home.path
    fun file(name: String) = AgentPath.appending(home, name)
    val claude = remember(setup) {
        setup?.settings?.takeIf { kind == AgentKind.CLAUDE }?.let { runCatching { AgentClaudeSettings(it) }.getOrNull() }
    }
    val config = remember(setup) { if (kind == AgentKind.CODEX && setup != null) setup.settings?.let { String(it, Charsets.UTF_8) }.orEmpty() else null }
    val plugins = remember(setup) { setup?.installedPlugins?.let(AgentPlugins::installed).orEmpty() }
    // Codex reads AGENTS.override.md instead of AGENTS.md when it has text.
    val instructions = if (kind == AgentKind.CODEX && setup?.codexOverride == true) "AGENTS.override.md" else kind.instructionsFileName
    // The Antigravity CLI reads Gemini's GEMINI.md, beside its own folder.
    val instructionsShown = if (kind == AgentKind.AGY) AgentDisplay.path("~/.gemini/GEMINI.md") else instructions
    val instructionsPath = if (kind == AgentKind.CODEX) file(instructions) else kind.instructionsPath(home)
    fun count(of: AgentDocumentKind): Int? = setup?.let { it.count(of) + if (of == AgentDocumentKind.SKILL) it.syncedSkills else 0 }

    @Composable
    fun codexValue(key: String): String? = config?.let {
        if (!CodexConfigToml.editable(key, it)) stringResource(R.string.agent_codex_custom)
        else AgentSettingsCopy.codexTitle(CodexConfigToml.value(key, it), key)
    }

    fun openCodex(key: String) {
        // Set another way (a table, or default_permissions over the sandbox): the file is the place to change it.
        if (config != null && !CodexConfigToml.editable(key, config)) context.openFile(file("config.toml"))
        else onOpen(AgentPage.CodexChoice(key))
    }

    // Each group's rows, each drawn once it knows where it sits in its group.
    val instructionRows = buildList<@Composable (Segment) -> Unit> {
        add { s ->
            NavRow(
                Icons.AutoMirrored.Outlined.InsertDriveFile,
                stringResource(R.string.agent_global_instructions),
                value = instructionsShown,
                tag = "xfiles_agent_setup_instructions",
                segment = s,
            ) { context.openFile(instructionsPath) }
        }
        val memory: @Composable (Segment) -> Unit = { s ->
            NavRow(
                Icons.Outlined.Psychology,
                stringResource(R.string.agent_memory),
                value = count(AgentDocumentKind.MEMORY)?.let { pluralStringResource(R.plurals.agent_notes_count, it, it) },
                tag = "xfiles_agent_setup_memory",
                segment = s,
            ) { onOpen(AgentPage.Documents(AgentDocumentKind.MEMORY)) }
        }
        val rules: @Composable (Segment) -> Unit = { s ->
            NavRow(Icons.AutoMirrored.Outlined.ListAlt, stringResource(R.string.agent_rules), value = count(AgentDocumentKind.RULE)?.toString(),
                tag = "xfiles_agent_setup_rule", segment = s) { onOpen(AgentPage.Documents(AgentDocumentKind.RULE)) }
        }
        when (kind) {
            AgentKind.CLAUDE -> {
                add(memory)
                if ((count(AgentDocumentKind.RULE) ?: 0) > 0) add(rules)
            }
            // Grok Build reads rules as Claude Code does; the row shows once there are some.
            AgentKind.GROK -> if ((count(AgentDocumentKind.RULE) ?: 0) > 0) add(rules)
            // Codex writes memories only where the feature is on; the row shows once there are some.
            AgentKind.CODEX -> if ((count(AgentDocumentKind.MEMORY) ?: 0) > 0) add(memory)
            AgentKind.AGY -> {}
        }
    }
    val extendRows = buildList<@Composable (Segment) -> Unit> {
        add { s ->
            NavRow(Icons.Outlined.AutoAwesome, stringResource(R.string.agent_skills), value = count(AgentDocumentKind.SKILL)?.toString(),
                tag = "xfiles_agent_setup_skill", segment = s) { onOpen(AgentPage.Documents(AgentDocumentKind.SKILL)) }
        }
        val subagents: @Composable (Segment) -> Unit = { s ->
            NavRow(Icons.Outlined.Groups, stringResource(R.string.agent_subagents), value = count(AgentDocumentKind.SUBAGENT)?.toString(),
                tag = "xfiles_agent_setup_subagent", segment = s) { onOpen(AgentPage.Documents(AgentDocumentKind.SUBAGENT)) }
        }
        when (kind) {
            AgentKind.CLAUDE -> {
                add(subagents)
                // Commands became skills; the row shows while there are some.
                if ((count(AgentDocumentKind.COMMAND) ?: 0) > 0) {
                    add { s ->
                        NavRow(Icons.Outlined.Terminal, stringResource(R.string.agent_commands), value = count(AgentDocumentKind.COMMAND)?.toString(),
                            tag = "xfiles_agent_setup_command", segment = s) { onOpen(AgentPage.Documents(AgentDocumentKind.COMMAND)) }
                    }
                }
                if (plugins.isNotEmpty()) {
                    add { s ->
                        NavRow(Icons.Outlined.Extension, stringResource(R.string.agent_plugins), value = plugins.size.toString(),
                            tag = "xfiles_agent_setup_plugins", segment = s) { onOpen(AgentPage.Plugins) }
                    }
                }
            }
            AgentKind.GROK -> if ((count(AgentDocumentKind.SUBAGENT) ?: 0) > 0) add(subagents)
            else -> if (!setup?.codexPlugins.isNullOrEmpty()) {
                add { s ->
                    NavRow(Icons.Outlined.Extension, stringResource(R.string.agent_plugins), value = setup?.codexPlugins?.size?.toString(),
                        tag = "xfiles_agent_setup_plugins", segment = s) { onOpen(AgentPage.Plugins) }
                }
            }
        }
    }
    val settingsRows = buildList<@Composable (Segment) -> Unit> {
        // Grok's and the Antigravity CLI's settings are their files as they are; there are no forms for them.
        if (kind == AgentKind.CLAUDE || kind == AgentKind.CODEX) {
            add { s ->
                NavRow(
                    Icons.Outlined.Memory,
                    stringResource(R.string.agent_model),
                    value = when {
                        setup == null -> null
                        kind == AgentKind.CLAUDE -> AgentSettingsCopy.modelTitle(claude?.selectedModel)
                        else -> modelTitle(config?.let { CodexConfigToml.value(CodexConfigToml.MODEL, it) }, kind, context.codexModels)
                    },
                    tag = "xfiles_agent_setup_model",
                    segment = s,
                ) { onOpen(AgentPage.Model) }
            }
        }
        if (kind == AgentKind.CLAUDE) {
            add { s ->
                NavRow(
                    Icons.Outlined.PanTool,
                    stringResource(R.string.agent_permissions),
                    value = if (setup == null) null else AgentSettingsCopy.modeTitle(claude?.permissionMode),
                    tag = "xfiles_agent_permissions_row",
                    segment = s,
                ) { onOpen(AgentPage.Permissions) }
            }
        } else if (kind == AgentKind.CODEX) {
            add { s ->
                NavRow(Icons.Outlined.VerifiedUser, stringResource(R.string.agent_approvals), value = codexValue(CodexConfigToml.APPROVAL_POLICY),
                    tag = "xfiles_agent_setup_approvals", segment = s) { openCodex(CodexConfigToml.APPROVAL_POLICY) }
            }
            add { s ->
                NavRow(Icons.Outlined.Inventory2, stringResource(R.string.agent_sandbox), value = codexValue(CodexConfigToml.SANDBOX_MODE),
                    tag = "xfiles_agent_setup_sandbox", segment = s) { openCodex(CodexConfigToml.SANDBOX_MODE) }
            }
        }
        context.app.keepSessions?.let { keep ->
            add { s ->
                NavRow(
                    icon = Icons.Outlined.Terminal,
                    title = stringResource(R.string.agent_keep_sessions),
                    value = keep.value,
                    tag = "xfiles_agent_keep_sessions",
                    segment = s,
                    onClick = keep.open,
                )
            }
        }
        add { s ->
            NavRow(Icons.AutoMirrored.Outlined.InsertDriveFile, kind.settingsFileName, tag = "xfiles_agent_setup_settings_file", segment = s) {
                context.openFile(file(kind.settingsFileName))
            }
        }
    }

    LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_setup"), contentPadding = listPadding(padding)) {
        rowGroup("instructions", R.string.agent_instructions, instructionRows)
        rowGroup("extend", R.string.agent_extend, extendRows)
        rowGroup("settings", R.string.agent_settings, settingsRows)
        item(key = "saved-to") {
            Text(
                stringResource(R.string.agent_saved_to, AgentDisplay.path("~/${kind.folderName}"), context.hostName),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = GroupInset + 16.dp, end = GroupInset + 16.dp, top = 12.dp, bottom = 8.dp),
            )
        }
        if (context.canShowFiles) {
            item(key = "show-files") {
                NavRow(Icons.Outlined.Folder, stringResource(R.string.agent_show_files), AgentDisplay.path("~/${kind.folderName}"), segment = Segment(0, 1)) {
                    context.showFiles(home)
                }
            }
        }
    }
}

/** A group of rows under its heading; nothing when it has none. */
private fun LazyListScope.rowGroup(key: String, title: Int, rows: List<@Composable (Segment) -> Unit>) {
    if (rows.isEmpty()) return
    item(key = "$key-head") { GroupHeader(stringResource(title)) }
    itemsIndexed(rows, key = { index, _ -> "$key-$index" }) { index, row -> row(Segment(index, rows.size)) }
}

/** The model picker: Claude Code's aliases in settings.json, or Codex's model in config.toml. */
@Composable
private fun ModelChoice(context: AgentContext, setup: AgentSetupSummary?, onBack: () -> Unit) {
    if (context.kind == AgentKind.CLAUDE) {
        val settings = setup?.settings?.let { runCatching { AgentClaudeSettings(it) }.getOrNull() } ?: AgentClaudeSettings()
        AgentChoiceScreen(
            title = stringResource(R.string.agent_model),
            footer = stringResource(R.string.agent_saved_to, "settings.json", context.hostName),
            options = settings.offeredModels.map {
                AgentChoice(it, AgentSettingsCopy.modelTitle(it), AgentSettingsCopy.modelDetail(it, context.kind))
            },
            selected = settings.selectedModel,
            allowsOther = true,
            tag = "xfiles_agent_model",
            apply = { model -> AgentSettingsCopy.editSettings(context) { AgentClaudeSettings.applying(model, it) } },
            onBack = onBack,
        )
    } else {
        val current = setup?.settings?.let { CodexConfigToml.value(CodexConfigToml.MODEL, String(it, Charsets.UTF_8)) }
        // The models Codex's `/model` lists, in its words; Other… takes any other name.
        val listed = context.codexModels?.listed.orEmpty().map { AgentChoice(it.slug, it.displayName, it.summary) }
        AgentChoiceScreen(
            title = stringResource(R.string.agent_model),
            footer = stringResource(R.string.agent_saved_to, "config.toml", context.hostName),
            options = listOf(AgentChoice(null, AgentSettingsCopy.modelTitle(null), AgentSettingsCopy.modelDetail(null, AgentKind.CODEX))) + listed,
            selected = current,
            allowsOther = true,
            tag = "xfiles_agent_model",
            apply = { model -> AgentSettingsCopy.editConfig(context) { CodexConfigToml.setting(CodexConfigToml.MODEL, model, it) } },
            onBack = onBack,
        )
    }
}

/** Codex's approvals or sandbox, one key of config.toml. */
@Composable
private fun CodexChoice(context: AgentContext, key: String, setup: AgentSetupSummary?, onBack: () -> Unit) {
    val current = setup?.settings?.let { CodexConfigToml.value(key, String(it, Charsets.UTF_8)) }
    val values = listOf<String?>(null) + AgentSettingsCopy.known(key)
    AgentChoiceScreen(
        title = stringResource(if (key == CodexConfigToml.APPROVAL_POLICY) R.string.agent_approvals else R.string.agent_sandbox),
        footer = stringResource(R.string.agent_saved_to, "config.toml", context.hostName),
        options = values.map { AgentChoice(it, AgentSettingsCopy.codexTitle(it, key), AgentSettingsCopy.codexDetail(it, key)) },
        selected = current,
        allowsOther = false,
        tag = if (key == CodexConfigToml.APPROVAL_POLICY) "xfiles_agent_approvals" else "xfiles_agent_sandbox",
        apply = { value -> AgentSettingsCopy.editConfig(context) { CodexConfigToml.setting(key, value, it) } },
        onBack = onBack,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AgentProjectScreen(
    context: AgentContext,
    project: AgentProject?,
    onOpen: (AgentPage) -> Unit,
    onNewSession: (AgentProject?) -> Unit,
    onBack: () -> Unit,
) {
    val android = LocalContext.current
    AgentFloatingScaffold(
        topBar = { scrollBehavior ->
            FloatingTopAppBar(
                scrollBehavior = scrollBehavior,
                title = { Text(project?.name.orEmpty()) },
                navigationIcon = { AgentBackButton(onBack) },
            )
        },
    ) { padding ->
        if (project == null) return@AgentFloatingScaffold
        val actions = buildList<@Composable (Segment) -> Unit> {
            project.cwd?.let { cwd ->
                if (context.canShowFiles) {
                    add { s ->
                        NavRow(Icons.Outlined.Folder, stringResource(R.string.agent_show_in_files), AgentDisplay.path(cwd), tag = "xfiles_agent_show_folder", segment = s) {
                            context.showFiles(cwd)
                        }
                    }
                }
                if (context.canStart) {
                    add { s ->
                        NavRow(Icons.Outlined.Edit, stringResource(R.string.agent_new_session), tag = "xfiles_agent_project_new", segment = s) {
                            onNewSession(project)
                        }
                    }
                }
            }
        }
        LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_project"), contentPadding = listPadding(padding)) {
            if (actions.isNotEmpty()) {
                item(key = "top") { Spacer(Modifier.height(8.dp)) }
                itemsIndexed(actions, key = { index, _ -> "action-$index" }) { index, row -> row(Segment(index, actions.size)) }
            }
            item(key = "count") {
                GroupHeader(pluralStringResource(R.plurals.agent_session_count, project.sessions.size, project.sessions.size))
            }
            itemsIndexed(project.sessions, key = { _, it -> it.id }) { index, session ->
                WantDetails(context, session)
                SessionRow(session, null, null, android, Segment(index, project.sessions.size)) { onOpen(AgentPage.Session(session, null)) }
            }
        }
    }
}

/** The way back from a pushed screen, its name shown on a long press. */
@Composable
internal fun AgentBackButton(onBack: () -> Unit) {
    TooltipIconButton(
        stringResource(R.string.agent_back),
        Icons.AutoMirrored.Outlined.ArrowBack,
        modifier = Modifier.testTag("xfiles_agent_back"),
        onClick = onBack,
    )
}

/** Herdr's agents, with a Codex that waits at a picker shown as waiting. */
private fun markingAsking(state: AgentLiveState, asking: Set<String>): AgentLiveState {
    if (asking.isEmpty() || state !is AgentLiveState.Running) return state
    return AgentLiveState.Running(
        state.agents.map { if (it.id in asking && it.status.acceptsPrompt) it.withStatus(HerdrAgentStatus.BLOCKED) else it },
    )
}
