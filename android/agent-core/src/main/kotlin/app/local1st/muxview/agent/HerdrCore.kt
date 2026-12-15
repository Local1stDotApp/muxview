package app.local1st.muxview.agent

import app.local1st.muxview.ffi.herdrCoreAttachAddress
import app.local1st.muxview.ffi.herdrCoreAttachSession

/**
 * herdr-core (`hc`), Herdr's terminal runtime: the terminals of the Herdr
 * desktop app, and of `hc run` at the desk (herdr-core 0.1.23). The Swift
 * original is `apple/Sources/MuxviewCore/Agents/HerdrCore.swift`; the commands are
 * byte for byte alike.
 *
 * Core knows an agent by what the agent itself reports (OSC 7501: Claude
 * Code, Codex, Grok Build and the Antigravity CLI all do, once the terminal
 * answers their check), not by reading its screen, and it has no hooks: the
 * session a terminal runs is read off its process (by Muxview's core).
 *
 * Its agents are [HerdrAgent]s of the session [SESSION], a name no Herdr
 * session can have, with the terminal's address (`t7`) as their pane.
 */
object HerdrCore {
    /** The session core agents carry. */
    val SESSION: String get() = herdrCoreConstants.coreSession

    /** `@hc/t7`: the SSH terminal attaches to core terminal `t7`. */
    fun attachSession(address: String): String = herdrCoreAttachSession(address)

    /** The address in an [attachSession], or null for a Herdr session. */
    fun attachAddress(session: String?): String? = herdrCoreAttachAddress(session)
}
