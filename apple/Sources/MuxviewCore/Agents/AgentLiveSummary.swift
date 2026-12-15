import Foundation
import MuxviewFFI

/// How many of one agent's sessions on a server need the person or are
/// busy, for the meta line of its app row.
public struct AgentLiveSummary: Equatable, Sendable {
    /// At an approval or question dialog.
    public var waiting: Int
    public var working: Int

    public init(waiting: Int = 0, working: Int = 0) {
        self.waiting = waiting
        self.working = working
    }

    public var isQuiet: Bool { waiting == 0 && working == 0 }

    /// The counts for each agent's app row; an agent with neither is left out.
    public static func byKind(_ agents: [HerdrAgent]) -> [AgentKind: AgentLiveSummary] {
        guard !agents.isEmpty else { return [:] }
        return Dictionary(uniqueKeysWithValues: agentsLiveSummary(agents: agents.map(\.ffi)).map {
            (AgentKind($0.kind), AgentLiveSummary(waiting: Int($0.waiting), working: Int($0.working)))
        })
    }
}
