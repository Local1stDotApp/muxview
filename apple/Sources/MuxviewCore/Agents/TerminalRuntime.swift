import Foundation

/// herdr-core's terminals or Rex's: neither keeps the session a terminal
/// runs (it is read off the process, `AgentProcessSession`) nor has hooks,
/// so the clients drive an agent in either the same way, through the
/// commands each takes.
enum TerminalRuntime: Sendable {
    case core
    case rex

    func get(_ address: String) -> String {
        switch self {
        case .core: return HerdrCore.get(address)
        case .rex: return Rex.get(address)
        }
    }

    /// The agent in a `get` reply; nil when the terminal runs none.
    func agent(_ output: String) throws -> HerdrAgent? {
        switch self {
        case .core: return try HerdrCore.agent(output)
        case .rex: return try Rex.agent(output)
        }
    }

    func terminalState(_ output: String) -> (finished: Bool, shellOnly: Bool)? {
        switch self {
        case .core: return HerdrCore.terminalState(output)
        case .rex: return Rex.terminalState(output)
        }
    }

    func send(_ address: String, text: String) -> String {
        switch self {
        case .core: return HerdrCore.send(address, text: text)
        case .rex: return Rex.send(address, text: text)
        }
    }

    func keys(_ address: String, keys: [String]) -> String {
        switch self {
        case .core: return HerdrCore.keys(address, keys: keys)
        case .rex: return Rex.keys(address, keys: keys)
        }
    }

    func check(_ output: String) throws {
        switch self {
        case .core: try HerdrCore.check(output)
        case .rex: try Rex.check(output)
        }
    }

    /// The screen, or with `lines` that many lines of history above it too.
    func read(_ address: String, lines: Int? = nil) -> String {
        switch self {
        case .core: return HerdrCore.read(address, lines: lines)
        case .rex: return Rex.read(address, lines: lines)
        }
    }

    /// A `read`'s text; with `ansi`, with its colours where they are kept
    /// (Rex keeps them; core does not, see `AgentScreens.inputBox`).
    func screen(_ output: String, ansi: Bool) throws -> String {
        switch self {
        case .core: return try HerdrCore.screen(output)
        case .rex: return try Rex.screen(output, ansi: ansi)
        }
    }

    func close(_ address: String) -> String {
        switch self {
        case .core: return HerdrCore.close(address)
        case .rex: return Rex.close(address)
        }
    }
}
