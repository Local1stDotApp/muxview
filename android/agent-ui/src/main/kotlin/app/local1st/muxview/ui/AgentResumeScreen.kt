package app.local1st.muxview.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentConversation
import app.local1st.muxview.agent.AgentSession
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/**
 * The folder's other sessions, for a `/resume` typed in a conversation: a tap
 * goes back to one. [words]: what was typed after the command, to look for.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentResumeScreen(
    conversation: AgentConversation,
    words: String,
    /** The session picked, while the agent goes back to it. */
    resuming: String?,
    /** The session it did not go back to, and why. */
    failed: Pair<String, String>?,
    onPick: (AgentSession) -> Unit,
    onClose: () -> Unit,
) {
    val android = LocalContext.current
    var text by remember { mutableStateOf(words) }
    val query = text.trim()
    var limit by remember(query) { mutableIntStateOf(SESSIONS_PAGE) }
    var found by remember(query) { mutableStateOf<AgentConversation.Resumable?>(null) }
    var error by remember(query) { mutableStateOf<String?>(null) }
    // Other words, or a longer list, leave the answer still on its way unread.
    LaunchedEffect(query, limit) {
        // Once the typing pauses.
        if (found == null && query != words) delay(300)
        withContext(Dispatchers.IO) { runCatching { conversation.resumable(query, limit) } }
            .onSuccess { found = it }
            .onFailure { error = it.message ?: it.toString() }
    }
    BackHandler(onBack = onClose)

    AgentFloatingScaffold(
        topBar = { scrollBehavior ->
            FloatingTopAppBar(
                scrollBehavior = scrollBehavior,
                title = { Text(stringResource(R.string.agent_resume_title)) },
                navigationIcon = {
                    TooltipIconButton(
                        stringResource(R.string.agent_cancel),
                        Icons.Outlined.Close,
                        modifier = Modifier.testTag("xfiles_agent_resume_cancel"),
                        onClick = onClose,
                    )
                },
                foot = { SessionSearchField(text, "xfiles_agent_resume_search") { text = it } },
            )
        },
    ) { padding ->
        val shown = found
        val days = remember(shown) { byDay(shown?.sessions.orEmpty()) }
        LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_resume"), contentPadding = listPadding(padding)) {
            days.forEach { (day, list) ->
                item(key = "day-$day") { GroupHeader(day) }
                itemsIndexed(list, key = { _, it -> it.id }) { index, session ->
                    SessionRow(
                        session, shown?.running?.get(session.id.lowercase()), null, android, Segment(index, list.size),
                        tag = "xfiles_agent_resume_" + session.id.take(8),
                        enabled = resuming == null,
                        busy = resuming == session.id,
                        error = failed?.takeIf { it.first == session.id }?.second,
                    ) { onPick(session) }
                }
            }
            val reason = error
            when {
                reason != null -> item(key = "failed") {
                    Text(reason, Modifier.padding(24.dp).testTag("xfiles_agent_resume_error"), color = MaterialTheme.colorScheme.error)
                }
                shown == null -> item(key = "loading") {
                    Row(Modifier.fillMaxWidth().padding(24.dp), horizontalArrangement = Arrangement.Center) { LoadingIndicator() }
                }
                shown.sessions.isEmpty() -> item(key = "none") {
                    Text(
                        stringResource(if (query.isEmpty()) R.string.agent_resume_none else R.string.agent_search_none),
                        Modifier.padding(24.dp).testTag("xfiles_agent_resume_none"),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                // The next page comes as the end scrolls in.
                shown.more -> item(key = "more") {
                    LoadingMoreRow()
                    LaunchedEffect(shown) { limit = shown.sessions.size + SESSIONS_PAGE }
                }
            }
        }
    }
}
