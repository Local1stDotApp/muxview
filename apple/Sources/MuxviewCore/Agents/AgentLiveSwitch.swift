import Foundation
import MuxviewFFI

/// What a step of an agent's own picker lets the person choose.
public enum AgentLiveChoice: String, Equatable, Sendable {
    case model, window, effort
}

/// One step of a Grok Build or Antigravity CLI picker as the app shows it:
/// what its rows are, and the rows in the agent's words.
public struct AgentLiveStep: Equatable, Sendable {
    public let choice: AgentLiveChoice
    public let rows: [String]
    /// The row the agent marks as what the session runs now, and its word
    /// for it ("(current)", Grok Build's `/effort` "(active)").
    public let current: Int?
    public let mark: String

    public init(choice: AgentLiveChoice, rows: [String], current: Int?, mark: String = "(current)") {
        self.choice = choice
        self.rows = rows
        self.current = current
        self.mark = mark
    }

    init(choice: AgentLiveChoice, rows: [GrokScreens.Picker.Row]) {
        let current = rows.firstIndex(where: \.isCurrent)
        self.init(choice: choice, rows: rows.map(\.label), current: current, mark: current.flatMap { rows[$0].mark } ?? "(current)")
    }
}

/// How a pick in such a step ended: another step, or the agent back at its
/// box running what was picked.
public enum AgentLiveOutcome: Equatable, Sendable {
    case step(AgentLiveStep)
    case done(AgentLiveLook?)
}

/// What a Grok Build's or an Antigravity CLI's screen says the session
/// runs: its mode (by `--permission-mode`'s names), model and effort.
public struct AgentLiveLook: Equatable, Sendable {
    public let mode: String
    public let model: String
    public let effort: String?

    public init(mode: String, model: String, effort: String?) {
        self.mode = mode
        self.model = model
        self.effort = effort
    }
}

/// What can be switched in a running session.
public enum AgentLiveSwitch: Equatable, Sendable {
    case mode, model
}

extension AgentKind {
    /// Whether a running session's mode, model and effort are switched
    /// through the agent's own keys and pickers here (Claude Code and Codex
    /// have theirs, see `ClaudeLiveSwitch` and `CodexLiveSwitch`).
    public var switchesLive: Bool { liveSwitchInfo(kind: ffi).switchesLive }

    /// The modes Shift+Tab goes through in a running session, in its order.
    /// Grok Build: Always-Approve, Normal, Plan, Auto-review. The Antigravity
    /// CLI: Auto, Plan, its default, Accept edits.
    public var liveModes: [String] { liveSwitchInfo(kind: ffi).liveModes }

    /// The file the agent itself writes when a running session's mode or
    /// model is switched, as it does at the desk; nil when the switch stays
    /// with the session. Grok Build 1.0.92 saves its mode (all but Plan),
    /// model and effort in `config.toml`; the Antigravity CLI 1.5.22 its
    /// model and effort in `settings.json`, never its mode.
    public func liveSwitchSaves(_ what: AgentLiveSwitch) -> String? {
        MuxviewFFI.liveSwitchSaves(kind: ffi, what: what == .mode ? .mode : .model)
    }

    /// The file Shift+Tab from `current` to `target` makes the agent save
    /// in: every mode it stops at on the way is saved, but Grok Build's
    /// Plan. Nil when none is, or `current` is not known to be one of them
    /// (then the file is named, to be safe).
    public func liveModeSaves(from current: String?, to target: String) -> String? {
        MuxviewFFI.liveModeSaves(kind: ffi, current: current, target: target)
    }
}

/// Changing a running Grok Build or Antigravity CLI from the phone with the
/// keys a person uses at the desk: Shift+Tab for the mode, the agent's own
/// `/model` and `/effort` pickers for the model and effort, each step shown
/// in the agent's words. Both save some of these as their defaults, as at
/// the desk (`AgentKind.liveSwitchSaves`); the app asks before. Every call
/// blocks; run it off the main actor.
extension AgentRemote {
    /// The mode, model and effort the screen shows; nil when the box is not
    /// on screen (a picker or a dialog is up). `tries` reads again while a
    /// picker is still closing.
    public func liveLook(_ agent: HerdrAgent, tries: Int = 1) throws -> AgentLiveLook? {
        try core { try $0.liveLook(agent: agent.ffi, tries: Int32(clamping: tries)) }.map(AgentLiveLook.init)
    }

    public static func liveLook(kind: AgentKind, screen: String) -> AgentLiveLook? {
        liveLookOn(kind: kind.ffi, screen: screen).map(AgentLiveLook.init)
    }

    /// The picker step on the screen, if one of `/model` or `/effort` is up.
    static func step(kind: AgentKind, screen: String) -> AgentLiveStep? {
        liveStepOn(kind: kind.ffi, screen: screen).map(AgentLiveStep.init)
    }

    /// Presses Shift+Tab until the screen shows `mode`. Returns what it
    /// shows then; throws when a whole round passes without it.
    public func setLiveMode(_ agent: HerdrAgent, to mode: String) throws -> AgentLiveLook {
        AgentLiveLook(try core { try $0.setLiveMode(agent: agent.ffi, mode: mode) })
    }

    /// Types `/model` (or `/effort`, for `.effort`) into an idle agent whose
    /// box is empty and returns the first step of the picker it opens.
    public func openLivePicker(_ agent: HerdrAgent, for choice: AgentLiveChoice) throws -> AgentLiveStep {
        AgentLiveStep(try core { try $0.openLivePicker(agent: agent.ffi, choice: choice.ffi) })
    }

    /// Picks `row` of `shown`, the step the app showed. Grok Build goes on
    /// to its next step or switches; in the Antigravity CLI's `/model` a
    /// model only moves the cursor, and its effort slider is the next step.
    public func pickLiveRow(_ agent: HerdrAgent, in shown: AgentLiveStep, row: Int) throws -> AgentLiveOutcome {
        AgentLiveOutcome(try core { try $0.pickLiveRow(agent: agent.ffi, shown: shown.ffi, row: Int32(clamping: row)) })
    }

    /// Closes the picker without a pick, as at the desk: Esc, and for Grok
    /// Build the command it leaves in its box taken out. Only the app's own
    /// `/model` or `/effort` is, with what Grok wrote after it as its steps
    /// went on (`/model Grok 4.7`): anything else there was typed by the person.
    public func closeLivePicker(_ agent: HerdrAgent) throws {
        try core { try $0.closeLivePicker(agent: agent.ffi) }
    }
}
