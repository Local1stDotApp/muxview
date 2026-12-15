import Foundation
import MuxviewFFI

/// Rex, Superlogical's terminal and its server (`rex`, 1.0.1): the
/// terminals of Rex for Mac and of `rex` on any machine.
///
/// Rex knows the program in each terminal by its process (`process`) and by
/// what the program reports itself (OSC 7501, `program_status`): Claude
/// Code, Codex, Grok Build and the Antigravity CLI all report, once the
/// terminal answers their check. It has no hooks: the session a terminal
/// runs is read off its process (`AgentProcessSession`), as for herdr-core.
///
/// Its agents are `HerdrAgent`s of the session `Rex.session`, a name no
/// Herdr session can have, with the terminal block's ID as their pane. Rex
/// has no command that shows a block in a terminal from outside, so a Rex
/// agent has no terminal to open (`HerdrAgent.canOpenTerminal`).
public enum Rex {
    /// The session Rex agents carry.
    public static let session = herdrConstants().rexSession

    /// `$rx`: where Superlogical's `rex` is, told from another program of
    /// that name. No single quote in it, so a script that is itself one
    /// single-quoted argument (a client's terminal check) takes it as it is.
    public static let resolve = herdrConstants().rexResolve
}
