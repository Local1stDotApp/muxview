package app.local1st.muxview.ui

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus

/** What a page's dot, tab and card say of what runs on it. */
enum class OpenTone { IDLE, WORKING, WAITING }

/** What a page wears on its card and its tab. */
sealed interface OpenMark {
    /** A conversation of [kind]'s, or its list. */
    data class Agent(val kind: AgentKind) : OpenMark

    data object Terminal : OpenMark

    /** The app's own, drawn to fill the modifier's size. */
    class Drawn(val draw: @Composable (Modifier) -> Unit) : OpenMark
}

/** The agent a page out of sight stands for, so its mark stays true (see [OpenPagesFollower]). */
class OpenFollow(internal val remote: AgentRemote, internal val agent: HerdrAgent)

/**
 * A screen the person keeps open beside others: a conversation, a terminal, or one of the app's
 * own. It stays composed until it is closed, and says about itself what a dot, a tab and a card
 * show. Mirrors `OpenPage` in MuxviewUI on iOS.
 */
@Stable
class OpenPage(
    val mark: OpenMark,
    /** What the page is, to find it when it is asked for again. */
    val key: String,
    title: String,
    /** The server it is on, by name and by the app's id. */
    val server: String = "",
    val serverId: String = "",
    val content: @Composable () -> Unit,
) {
    /** The order pages were made in, which never changes: hosts compose them by it. */
    val id: Long = made++

    var title by mutableStateOf(title)

    /** Its title in a list that has its server above it already. */
    var shortTitle by mutableStateOf<String?>(null)

    /** Under the title: a project, or the server. */
    var detail by mutableStateOf(server)

    /** What it does now, in words ("Waiting for you"); null: nothing to say. */
    var status by mutableStateOf<String?>(null)
    var tone by mutableStateOf(OpenTone.IDLE)

    /**
     * The same of a conversation's agent, [HerdrAgentStatus.BLOCKED] whenever it asks something;
     * null while no agent runs it.
     */
    var agentStatus by mutableStateOf<HerdrAgentStatus?>(null)
        private set

    /** What the conversation's agent does, in the page's mark and in [words]. */
    internal fun tell(now: HerdrAgentStatus?, words: String?) {
        agentStatus = now
        status = words
        tone = when (now) {
            HerdrAgentStatus.BLOCKED -> OpenTone.WAITING
            HerdrAgentStatus.WORKING -> OpenTone.WORKING
            else -> OpenTone.IDLE
        }
    }

    /** It is dark whatever the theme, as a terminal is: what floats over it follows. */
    var isDark by mutableStateOf(false)

    /** How it looked when it was last in view; null before that, or where none can be taken. */
    var picture by mutableStateOf<ImageBitmap?>(null)
        internal set
    internal var camera: (suspend () -> ImageBitmap?)? = null

    /** False where no picture can be taken, as of a video: its card shows its mark. */
    var takesPicture = true

    /** Where the bar at its foot begins, in px from the window's top: the tip about the swipe goes above it. */
    var barTop by mutableFloatStateOf(0f)

    /** The page that opened it, and where its way back leads while that one is open. */
    var openedFrom: OpenPage? = null

    /** What it runs has ended, as a shell does: going back closes it. */
    var isOver: () -> Boolean = { false }

    /** The person went back from it to a list or the files. */
    var onLeft: () -> Unit = {}

    /** It was closed for good: end what runs for it. */
    var onClosed: () -> Unit = {}

    /** Gives it the keyboard, when a key brought it to the front. */
    var takeFocus: () -> Unit = {}

    /** The agent to ask about while the page is out of sight, and what its server said of it. */
    var follows by mutableStateOf<OpenFollow?>(null)
    internal var onLiveAgent: ((HerdrAgent?, asking: Boolean) -> Unit)? = null

    /** A conversation; the others are terminals and the app's own. */
    val isSession: Boolean get() = session != null
    internal var session: SessionPage? = null

    /** What a conversation's page shows, for an app that lists what is open. */
    data class Conversation(
        val kind: AgentKind,
        /** The running agent it follows, by [HerdrAgent.id]. */
        val agent: String?,
        /** The session's id, once it has one. */
        val session: String?,
        /** Null until the conversation has a title of its own. */
        val title: String?,
    )

    val conversation: Conversation? get() = session?.let { Conversation(it.context.kind, it.agentId, it.sessionId, it.ownTitle) }

    /** Remembers how the page looks. Where that can't be done it keeps the picture it has. */
    suspend fun takePicture() {
        if (!takesPicture) return
        runCatching { camera?.invoke() }.getOrNull()?.let { picture = it }
    }

    private companion object {
        var made = 0L
    }
}

/**
 * Where an app keeps the pages its screens open: the conversations of the agent lists beside its
 * own terminals, in one row or in tabs. An app without one gets a row for each agent's screens.
 */
interface OpenPages {
    /** Every page open now. */
    val pages: List<OpenPage>

    /** Puts [page] in view, opening it when it isn't. [from]: the page that asked, or null for another screen. */
    fun show(page: OpenPage, from: OpenPage?)

    /** The way back in [page]'s header. */
    fun back(page: OpenPage)

    /** Closes [page] for good. */
    fun close(page: OpenPage)
}

/**
 * How a page shows just now, for what it draws in its bars and what it leaves undone while nobody
 * sees it. The default is a screen on its own.
 */
data class OpenPlace(
    /** In view and in use. Otherwise the page asks its server nothing and moves nothing. */
    val shown: Boolean = true,
    /** What floats over the page's top, under the status bar: a pane's tabs. */
    val topRoom: Dp = 0.dp,
    /** It is a tab, whose strip has the way to the others and to close it. */
    val isTab: Boolean = false,
    /** The row it is in, whose dots its header shows. */
    val row: OpenRow? = null,
    /** What a sideways drag on its bars moves. */
    val slide: OpenSlide? = null,
)

/** See [OpenPlace]. */
val LocalOpenPlace = compositionLocalOf { OpenPlace() }

/** The page a screen is on; null for one that isn't an open page. */
val LocalOpenPage = staticCompositionLocalOf<OpenPage?> { null }

/** What TalkBack says for the page: its name, and what it waits for or does. */
@Composable
fun openPageName(page: OpenPage): String {
    val name = if (page.mark == OpenMark.Terminal) stringResource(R.string.agent_open_terminal_on, page.title) else page.title
    return when (page.tone) {
        OpenTone.WAITING -> name + ", " + stringResource(R.string.agent_waiting)
        OpenTone.WORKING -> name + ", " + stringResource(R.string.agent_working)
        OpenTone.IDLE -> name
    }
}

/** [mark], in [color] where it has none of its own. */
@Composable
fun OpenMarkIcon(mark: OpenMark, modifier: Modifier = Modifier, color: Color = LocalContentColor.current) {
    when (mark) {
        is OpenMark.Agent -> AgentMarkIcon(AgentMark.of(mark.kind), color, modifier)
        OpenMark.Terminal -> Icon(Icons.Outlined.Terminal, contentDescription = null, modifier = modifier, tint = color)
        is OpenMark.Drawn -> mark.draw(modifier)
    }
}

/** The colours of what is open, beside the theme's. */
object OpenColors {
    /** Something waits for the person, as on iOS. */
    val waiting = Color(0xFFF2711C)

    /** Open, with nothing going on. */
    val idle = Color(0xFF9E998F)
}

/** The key of an agent's list as an open page (see [agentListPage]). */
fun agentListKey(serverId: String, kind: AgentKind): String = "list/$serverId/${kind.rawValue}"

/**
 * An agent's list as an open page, for an app that shows its pages as tabs. The conversations it
 * opens go to the host's [AgentAppHost.openPages].
 */
fun agentListPage(home: AgentHome, remote: AgentRemote, host: AgentAppHost): OpenPage = OpenPage(
    mark = OpenMark.Agent(home.kind),
    key = agentListKey(remote.host.id, home.kind),
    title = home.kind.displayName,
    server = remote.host.name,
    serverId = remote.host.id,
) { AgentApp(home, remote, host) }

/**
 * The conversation of a running agent: the one of the host's open pages that shows it, or a new
 * page. [session]: what the app has read of its session.
 */
fun agentSessionPage(agent: HerdrAgent, session: AgentSession?, home: AgentHome, remote: AgentRemote, host: AgentAppHost, pages: OpenPages): OpenPage {
    val asked = AgentPage.Session(session, agent)
    val context = AgentContext(home, remote, host)
    return context.pageOf(asked, pages) ?: sessionPage(context, pages, asked)
}
