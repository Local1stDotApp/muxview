package app.local1st.muxview.agent

import app.local1st.muxview.ffi.agentsLiveSummary

/**
 * How many of one agent's sessions on a server need the person or are
 * busy, for the meta line of its app row.
 */
data class AgentLiveSummary(
    /** At an approval or question dialog. */
    val waiting: Int = 0,
    val working: Int = 0,
) {
    val isQuiet: Boolean get() = waiting == 0 && working == 0

    companion object {
        /** The counts for each agent's app row; an agent with neither is left out. */
        fun byKind(agents: List<HerdrAgent>): Map<AgentKind, AgentLiveSummary> =
            if (agents.isEmpty()) {
                emptyMap()
            } else {
                agentsLiveSummary(agents.map { it.toFfi() })
                    .associate { it.kind.toKind() to AgentLiveSummary(it.waiting, it.working) }
            }
    }
}
