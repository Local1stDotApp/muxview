import Foundation
import MuxviewFFI

/// What Claude Code's screen shows about the running session.
public struct ClaudeLiveSettings: Equatable, Sendable {
    public let mode: String
    /// Nil when Claude Code shows no effort (automatic).
    public let effort: String?
    /// What runs in the background.
    public let background: ClaudeScreens.Background

    public init(mode: String, effort: String?, background: ClaudeScreens.Background = .none) {
        self.mode = mode
        self.effort = effort
        self.background = background
    }
}

/// How a switch through one of Claude Code's pickers ended. `effort` is
/// what the session runs at afterwards, as the picker showed it: a new
/// model comes with its own default.
public enum ClaudeSwitchOutcome: Equatable, Sendable {
    case done(effort: String?)
    /// Claude Code asks before it switches ("Switch model? … full history
    /// gets re-read"). The question is up; `answer(_:key:)` picks a choice.
    case question(ClaudeScreens.Question, effort: String?)
}

/// Changing a running Claude Code session from the phone, with the keys a
/// person uses at the desk (see `ClaudeScreens`). Nothing is written: the
/// pickers' `s` key applies a pick to this session only, and Shift+Tab never
/// saves. Every call blocks; run it off the main actor.
extension AgentRemote {
    public static let menuMissing = "menu_missing"
    public static let choiceMissing = "choice_missing"
    /// Claude Code did not exit, so it was not started again.
    public static let restartFailed = "restart_failed"

    /// The mode and effort Claude Code shows now, from one read of its
    /// screen; nil when its input box is not on screen.
    /// `tries` reads again while a menu or a question is still closing.
    public func liveSettings(_ agent: HerdrAgent, tries: Int = 1) throws -> ClaudeLiveSettings? {
        try core { try $0.liveSettings(agent: agent.ffi, tries: Int32(clamping: tries)) }.map(ClaudeLiveSettings.init)
    }

    private func liveMode(_ screen: String) -> String? {
        guard ClaudeInputBox.parse(screen: screen) != nil else { return nil }
        // A footer that names no mode is Manual, as versions before 2.1.3xx draw it.
        return ClaudeScreens.permissionMode(screen: screen) ?? "default"
    }

    /// Presses Shift+Tab until the footer shows `mode`. False when a whole
    /// round passes without it: Claude Code offers Bypass only when it was
    /// started with it allowed.
    public func switchPermissionMode(_ agent: HerdrAgent, to mode: String) throws -> Bool {
        try core { try $0.switchPermissionMode(agent: agent.ffi, mode: mode) }
    }

    /// Picks `alias` (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
    /// `/model` picker for this session only.
    public func switchModel(_ agent: HerdrAgent, to alias: String) throws -> ClaudeSwitchOutcome {
        ClaudeSwitchOutcome(try core { try $0.switchModel(agent: agent.ffi, alias: alias) })
    }

    /// Sets `level` (`low` … `max`) in Claude Code's `/effort` slider for
    /// this session only.
    public func switchEffort(_ agent: HerdrAgent, to level: String) throws -> ClaudeSwitchOutcome {
        ClaudeSwitchOutcome(try core { try $0.switchEffort(agent: agent.ffi, level: level) })
    }

    /// Answers the question a switch brought up, by the choice's digit.
    /// Claude Code's "No, go back" returns to the picker it came from; that
    /// is closed without a pick, as Esc does at the desk, so Claude Code is
    /// at its prompt again either way.
    public func answer(_ agent: HerdrAgent, key: String) throws {
        try core { try $0.answer(agent: agent.ffi, key: key) }
    }

    /// Ends Claude Code in its pane with `/exit` and starts it again on the
    /// same session with `options` on its command line: what a person does
    /// at the desk to turn on something Claude Code takes only at start
    /// (Bypass permissions). The conversation carries on.
    public func restart(
        _ agent: HerdrAgent, sessionId: String, options: AgentStartOptions, label: String
    ) throws -> HerdrAgent {
        HerdrAgent(try core {
            try $0.restart(agent: agent.ffi, sessionId: sessionId, options: options.ffi, label: label)
        })
    }

    /// What the screens of agents that ended their turn say, in one `exec`,
    /// by agent id: how much each runs in the background, and whether a
    /// Codex waits at a picker Herdr reads as idle. A list shows these.
    public func restingScreens(of agents: [HerdrAgent]) throws -> [String: AgentRestingScreen] {
        try core { try $0.restingScreens(agents: agents.map(\.ffi)) }.mapValues(AgentRestingScreen.init)
    }
}

/// An agent that ended its turn, as its screen shows it.
public struct AgentRestingScreen: Equatable, Sendable {
    /// Commands or agents it still runs in the background.
    public let background: Int
    /// It waits at a question Herdr does not see (Codex's pickers).
    public let asking: Bool

    public init(background: Int, asking: Bool) {
        self.background = background
        self.asking = asking
    }
}
