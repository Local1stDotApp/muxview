package app.local1st.muxview.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.restingScreens
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Keeps the marks of the open conversations that are out of sight: a hidden one reads nothing
 * itself, so its server is asked once for all of them which agents work and which wait, as the
 * session list does. [hidden]: the pages out of sight now. Only while [active] and on screen.
 */
@Composable
fun OpenPagesFollower(active: Boolean, hidden: () -> List<OpenPage>) {
    val now by rememberUpdatedState(hidden)
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val rounds = remember { Rounds() }
    LaunchedEffect(active, lifecycle) {
        if (!active) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                launch { rounds.look { now() } }
                delay(3_000)
            }
        }
    }
}

private class Rounds {
    private var count = 0

    /** Servers whose last answer is still on its way. */
    private val asking = HashSet<String>()

    /** Agents at a picker of their own, by server, as last read. */
    private val pickers = HashMap<String, Set<String>>()

    suspend fun look(hidden: () -> List<OpenPage>) = kotlinx.coroutines.coroutineScope {
        count += 1
        // An agent that rests may be asking by its own picker, which only its screen says; read
        // every other time, as the list does.
        val readsScreens = count % 2 == 1
        hidden().mapNotNull { page -> page.follows?.takeIf { it.remote.liveAllowed }?.let { page to it } }
            .groupBy { (_, follow) -> follow.remote.host.id }
            .filterKeys(asking::add)
            .forEach { (server, pages) ->
                launch {
                    try {
                        val answer = withContext(Dispatchers.IO) {
                            runCatching { ask(pages.first().second.remote, pages.map { it.second.agent.id }.toSet(), readsScreens) }.getOrNull()
                        } ?: return@launch
                        answer.second?.let { pickers[server] = it }
                        val still = hidden()
                        for ((page, follow) in pages) {
                            if (still.none { it === page }) continue
                            val id = follow.agent.id
                            page.onLiveAgent?.invoke(answer.first.firstOrNull { it.id == id }, id in pickers[server].orEmpty())
                        }
                    } finally {
                        asking -= server
                    }
                }
            }
    }

    /** The server's agents, and those of [ids] at a picker when [readsScreens]. Blocking. */
    private fun ask(remote: AgentRemote, ids: Set<String>, readsScreens: Boolean): Pair<List<HerdrAgent>, Set<String>?> {
        val agents = (remote.liveState() as? AgentLiveState.Running)?.agents ?: return emptyList<HerdrAgent>() to emptySet()
        if (!readsScreens) return agents to null
        val resting = agents.filter { it.id in ids && it.status.acceptsPrompt }
        val screens = if (resting.isEmpty()) emptyMap() else remote.restingScreens(resting)
        return agents to screens.filterValues { it.asking }.keys
    }
}
