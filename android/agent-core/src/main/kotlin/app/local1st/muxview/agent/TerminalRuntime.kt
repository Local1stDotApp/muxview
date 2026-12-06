package app.local1st.muxview.agent

/**
 * herdr-core's terminals or Rex's: neither keeps the session a terminal runs
 * (it is read off the process, [AgentProcessSession]) nor has hooks, so the
 * clients drive an agent in either the same way, through the commands each
 * takes. The Swift original is `TerminalRuntime.swift`.
 */
internal enum class TerminalRuntime {
    CORE,
    REX,
    ;

    fun get(address: String): String = when (this) {
        CORE -> HerdrCore.get(address)
        REX -> Rex.get(address)
    }

    /** The agent in a [get] reply; null when the terminal runs none. */
    @Throws(HerdrError::class)
    fun agent(output: String): HerdrAgent? = when (this) {
        CORE -> HerdrCore.agent(output)
        REX -> Rex.agent(output)
    }

    fun terminalState(output: String): HerdrCore.TerminalState? = when (this) {
        CORE -> HerdrCore.terminalState(output)
        REX -> Rex.terminalState(output)
    }

    fun send(address: String, text: String): String = when (this) {
        CORE -> HerdrCore.send(address, text)
        REX -> Rex.send(address, text)
    }

    fun keys(address: String, keys: List<String>): String = when (this) {
        CORE -> HerdrCore.keys(address, keys)
        REX -> Rex.keys(address, keys)
    }

    @Throws(HerdrError::class)
    fun check(output: String) = when (this) {
        CORE -> HerdrCore.check(output)
        REX -> Rex.check(output)
    }

    /** The screen, or with [lines] that many lines of history above it too. */
    fun read(address: String, lines: Int? = null): String = when (this) {
        CORE -> HerdrCore.read(address, lines)
        REX -> Rex.read(address, lines)
    }

    /**
     * A [read]'s text; with [ansi], with its colours where they are kept (Rex
     * keeps them; core does not, see [AgentScreens.inputBox]).
     */
    @Throws(HerdrError::class)
    fun screen(output: String, ansi: Boolean): String = when (this) {
        CORE -> HerdrCore.screen(output)
        REX -> Rex.screen(output, ansi)
    }

    fun close(address: String): String = when (this) {
        CORE -> HerdrCore.close(address)
        REX -> Rex.close(address)
    }
}
