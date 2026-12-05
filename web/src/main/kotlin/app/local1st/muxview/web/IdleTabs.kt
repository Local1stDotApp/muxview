package app.local1st.muxview.web

import io.ktor.server.application.Application
import io.ktor.server.application.log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * Closes the Herdr tabs Muxview opened (named as XFiles names its own, so
 * each tidies up after the other) once their agents have sat idle past the
 * prompt cache. XFiles' apps can do it only while they are open; the server is
 * always up, so it looks every few minutes. A session a page shows is left
 * alone, and a tab Muxview did not open is never closed.
 */
fun Application.closeIdleTabs(state: WebState, everyMillis: Long = 5 * 60_000L) {
    launch(Dispatchers.IO) {
        while (isActive) {
            delay(everyMillis)
            for (host in state.hosts.all) {
                if (!host.config.herdr) continue
                val homes = runCatching { host.homes() }.getOrNull() ?: continue
                for (home in homes) {
                    val keep = state.streams.shown(host.config.id, home.kind)
                    runCatching { host.remote.closeIdleTabs(home, keep) }
                        .onSuccess { closed -> if (closed.isNotEmpty()) log.info("Closed ${closed.size} idle tab(s) on ${host.config.id}") }
                }
            }
        }
    }
}
