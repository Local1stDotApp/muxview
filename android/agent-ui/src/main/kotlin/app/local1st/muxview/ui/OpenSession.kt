package app.local1st.muxview.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus

/** The conversation an open page shows now; a `/new` puts another in its place. */
@Stable
internal class SessionPage(val context: AgentContext, args: AgentPage.Session) {
    var args by mutableStateOf(args)

    /** The conversation and the agent, as its screen knows them by now. */
    var sessionId by mutableStateOf(args.session?.id ?: args.agent?.sessionId?.lowercase())
    var agentId by mutableStateOf(args.agent?.id)

    /** The conversation's title, once it has one. */
    var ownTitle by mutableStateOf(args.session?.displayTitle ?: args.agent?.sessionTitle)

    /** Words to show in it, from a search of the list. */
    var find by mutableStateOf<String?>(null)

    /**
     * The message the agent was started for, until it is sent. A new activity (another font size,
     * another language) makes the screen anew, which would send it again if it kept this itself.
     */
    var firstMessage by mutableStateOf(args.startedWith)

    /** It is the conversation [asked] is about, of [kind] on the server with [serverId]. */
    fun shows(asked: AgentPage.Session, kind: AgentKind, serverId: String): Boolean {
        if (context.kind != kind || context.remote.host.id != serverId) return false
        val id = asked.session?.id ?: asked.agent?.sessionId?.lowercase()
        return if (id != null) id == sessionId else asked.agent != null && asked.agent.id == agentId
    }
}

/** A conversation as an open page. Its way back, and what it opens beside it, go through [pages]. */
internal fun sessionPage(context: AgentContext, pages: OpenPages, args: AgentPage.Session): OpenPage {
    val session = SessionPage(context, args)
    val page = OpenPage(
        mark = OpenMark.Agent(context.kind),
        // A conversation is found by what it shows now, which a /new changes.
        key = "session/" + System.identityHashCode(session),
        title = session.ownTitle ?: context.kind.displayName,
        server = context.hostName,
        serverId = context.remote.host.id,
    ) { SessionPageScreen(session, pages) }
    page.session = session
    page.detail = projectOf(args.session, args.agent)
    // Until its screen looks for itself.
    page.tell(args.agent?.status, words = null)
    return page
}

private fun projectOf(session: AgentSession?, agent: HerdrAgent?): String =
    session?.projectName ?: (session?.cwd ?: agent?.cwd)?.let(AgentPath::lastComponent).orEmpty()

@Composable
private fun SessionPageScreen(session: SessionPage, pages: OpenPages) {
    val page = LocalOpenPage.current ?: return
    AgentScreens(session.context.app) {
        // One composition for each conversation: after a /new nothing is carried over.
        AnimatedContent(
            targetState = session.args,
            modifier = Modifier.fillMaxSize().agentScreenInsets(),
            transitionSpec = pageMotion { 0 },
            label = "conversation",
        ) { args ->
            AgentSessionScreen(
                session.context, session, args,
                onBack = { pages.back(page) },
                // Only while it is the conversation shown: one on its way out replaces nothing.
                onReplace = { next ->
                    if (session.args == args) {
                        // The session `/resume` went back to may have a page of its own; one is enough.
                        if (next.agent?.sessionId != null) session.context.pageOf(next, pages)?.takeIf { it !== page }?.let(pages::close)
                        session.args = next
                    }
                },
                onOpen = { next -> session.context.open(pages, next, page) },
            )
        }
    }
}

/** Tells [page] what its conversation is and does, for its dot, its tab and its card, and takes over the agent while it is out of sight. */
@Composable
internal fun TellPage(page: OpenPage, shown: AgentSession?, agent: HerdrAgent?, asks: Boolean, context: AgentContext) {
    val status = agent?.let { if (asks) HerdrAgentStatus.BLOCKED else it.status }
    val words = HerdrAgentStatus.entries.associateWith { statusLabel(it).first }
    val title = shown?.displayTitle ?: agent?.sessionTitle ?: context.kind.displayName
    val detail = projectOf(shown, agent)
    val visible = LocalOpenPlace.current.shown
    LaunchedEffect(title, detail, status, words, visible) {
        page.title = title
        page.detail = detail
        // Out of sight, its server says (below) and not the last look.
        if (visible) page.tell(status, words[status])
    }
    SideEffect { page.follows = agent?.let { OpenFollow(context.remote, it) } }
    SideEffect {
        page.onLiveAgent = { live, asking ->
            val now = when {
                live == null -> null
                live.status == HerdrAgentStatus.BLOCKED || (asking && live.status.acceptsPrompt) -> HerdrAgentStatus.BLOCKED
                else -> live.status
            }
            page.tell(now, words[now])
        }
    }
}
