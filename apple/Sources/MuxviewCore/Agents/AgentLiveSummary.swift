import Foundation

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

    /// Counts per agent kind; panes running something else are left out.
    public static func byKind(_ agents: [HerdrAgent]) -> [AgentKind: AgentLiveSummary] {
        var result: [AgentKind: AgentLiveSummary] = [:]
        for agent in agents {
            guard let kind = agent.kind else { continue }
            switch agent.status {
            case .blocked: result[kind, default: AgentLiveSummary()].waiting += 1
            case .working: result[kind, default: AgentLiveSummary()].working += 1
            case .idle, .done, .unknown: break
            }
        }
        return result
    }
}
