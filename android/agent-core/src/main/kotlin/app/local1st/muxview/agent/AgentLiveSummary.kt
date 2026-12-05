package app.local1st.muxview.agent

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
        /** Counts per agent kind; panes running something else are left out. */
        fun byKind(agents: List<HerdrAgent>): Map<AgentKind, AgentLiveSummary> {
            val result = LinkedHashMap<AgentKind, AgentLiveSummary>()
            for (agent in agents) {
                val kind = agent.kind ?: continue
                val summary = result[kind] ?: AgentLiveSummary()
                when (agent.status) {
                    HerdrAgentStatus.BLOCKED -> result[kind] = summary.copy(waiting = summary.waiting + 1)
                    HerdrAgentStatus.WORKING -> result[kind] = summary.copy(working = summary.working + 1)
                    HerdrAgentStatus.IDLE, HerdrAgentStatus.DONE, HerdrAgentStatus.UNKNOWN -> Unit
                }
            }
            return result
        }
    }
}
