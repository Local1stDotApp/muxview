import Foundation
import MuxviewFFI

/// herdr-core (`hc`), Herdr's terminal runtime: the terminals of the Herdr
/// desktop app, and of `hc run` at the desk (herdr-core 0.1.23).
///
/// Core knows an agent by what the agent itself reports (OSC 7501: Claude
/// Code, Codex, Grok Build and the Antigravity CLI all do, once the terminal
/// answers their check), not by reading its screen, and it has no hooks: the
/// session a terminal runs is read off its process (`AgentProcessSession`).
///
/// Its agents are `HerdrAgent`s of the session `HerdrCore.session`, a name no
/// Herdr session can have, with the terminal's address (`t7`) as their pane.
public enum HerdrCore {
    /// The session core agents carry.
    public static let session = herdrConstants().coreSession

    /// `@hc/t7`: the SSH terminal attaches to core terminal `t7`.
    public static func attachSession(_ address: String) -> String { herdrCoreAttachSession(address: address) }

    /// The address in an `attachSession`, or nil for a Herdr session.
    public static func attachAddress(_ session: String?) -> String? {
        herdrCoreAttachAddress(session: session)
    }
}
