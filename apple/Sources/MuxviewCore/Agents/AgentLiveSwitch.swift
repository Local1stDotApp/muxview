import Foundation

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
    public var switchesLive: Bool { self == .grok || self == .agy }

    /// The modes Shift+Tab goes through in a running session, in its order.
    /// Grok Build: Always-Approve, Normal, Plan, Auto-review. The Antigravity
    /// CLI: Auto, Plan, its default, Accept edits.
    public var liveModes: [String] {
        switch self {
        case .grok: return [AgentStartOptions.bypassMode, "default", "plan", "auto"]
        case .agy: return ["auto", "plan", "default", "acceptEdits"]
        case .claude, .codex: return []
        }
    }

    /// The file the agent itself writes when a running session's mode or
    /// model is switched, as it does at the desk; nil when the switch stays
    /// with the session. Grok Build 1.0.92 saves its mode (all but Plan),
    /// model and effort in `config.toml`; the Antigravity CLI 1.5.22 its
    /// model and effort in `settings.json`, never its mode.
    public func liveSwitchSaves(_ what: AgentLiveSwitch) -> String? {
        switch (self, what) {
        case (.grok, _): return "~/.grok/config.toml"
        case (.agy, .model): return "~/.gemini/antigravity-cli/settings.json"
        default: return nil
        }
    }

    /// The file Shift+Tab from `current` to `target` makes the agent save
    /// in: every mode it stops at on the way is saved, but Grok Build's
    /// Plan. Nil when none is, or `current` is not known to be one of them
    /// (then the file is named, to be safe).
    public func liveModeSaves(from current: String?, to target: String) -> String? {
        guard let file = liveSwitchSaves(.mode) else { return nil }
        let modes = liveModes
        guard let current, let start = modes.firstIndex(of: current), modes.contains(target), current != target else {
            return current == target ? nil : file
        }
        var index = start
        repeat {
            index = (index + 1) % modes.count
            if modes[index] != "plan" { return file }
        } while modes[index] != target
        return nil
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
        guard let kind = agent.kind else { return nil }
        return try liveWait(agent, tries: tries) { Self.liveLook(kind: kind, screen: $0) }
    }

    public static func liveLook(kind: AgentKind, screen: String) -> AgentLiveLook? {
        switch kind {
        case .grok: return GrokScreens.look(screen: screen).map { AgentLiveLook(mode: $0.mode, model: $0.model, effort: $0.effort) }
        case .agy: return AgyScreens.footer(screen: screen).map { AgentLiveLook(mode: $0.mode, model: $0.model, effort: $0.effort) }
        case .claude, .codex: return nil
        }
    }

    /// Presses Shift+Tab until the screen shows `mode`. Returns what it
    /// shows then; throws when a whole round passes without it.
    public func setLiveMode(_ agent: HerdrAgent, to mode: String) throws -> AgentLiveLook {
        guard let kind = agent.kind else { throw liveMenuUp(agent) }
        let now = try current(agent)
        guard now.status != .blocked else { throw liveBusy(agent) }
        guard var look = try liveLook(agent) else { throw liveMenuUp(agent) }
        var seen: [String] = []
        for _ in 0...max(kind.liveModes.count, 4) {
            if look.mode == mode { return look }
            if seen.contains(look.mode) { break }
            seen.append(look.mode)
            try sendKeys(agent, keys: ["shift+tab"])
            let before = look.mode
            guard let next = try liveWait(agent, { Self.liveLook(kind: kind, screen: $0).flatMap { $0.mode != before ? $0 : nil } }) else {
                throw liveMenuUp(agent)
            }
            look = next
        }
        guard look.mode == mode else {
            throw HerdrError(code: Self.choiceMissing, message: "\(kind.displayName) has no “\(mode)” here, so nothing was changed.")
        }
        return look
    }

    /// Types `/model` (or `/effort`, for `.effort`) into an idle agent whose
    /// box is empty and returns the first step of the picker it opens.
    public func openLivePicker(_ agent: HerdrAgent, for choice: AgentLiveChoice) throws -> AgentLiveStep {
        guard let kind = agent.kind, kind.switchesLive else { throw liveMenuUp(agent) }
        let now = try current(agent)
        guard now.status.acceptsPrompt else { throw liveBusy(agent) }
        guard let box = try inputBox(agent) else { throw liveMenuUp(agent) }
        guard box.isEmpty else {
            throw HerdrError(code: HerdrError.inputNotEmpty, message: "\(kind.displayName)’s own input box holds text, so nothing was changed. Clear it in the terminal, then try again.")
        }
        try type(agent, choice == .effort ? "/effort" : "/model")
        guard let step = try liveWait(agent, tries: 15, { Self.step(kind: kind, screen: $0) }) else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        return step
    }

    /// Picks `row` of `shown`, the step the app showed. Grok Build goes on
    /// to its next step or switches; in the Antigravity CLI's `/model` a
    /// model only moves the cursor, and its effort slider is the next step.
    public func pickLiveRow(_ agent: HerdrAgent, in shown: AgentLiveStep, row: Int) throws -> AgentLiveOutcome {
        guard let kind = agent.kind, shown.rows.indices.contains(row) else { throw liveMenuUp(agent) }
        switch kind {
        case .grok: return try pickGrok(agent, in: shown, row: row)
        case .agy: return try pickAgy(agent, in: shown, row: row)
        case .claude, .codex: throw liveMenuUp(agent)
        }
    }

    /// Closes the picker without a pick, as at the desk: Esc, and for Grok
    /// Build the command it leaves in its box taken out. Only the app's own
    /// `/model` or `/effort` is, with what Grok wrote after it as its steps
    /// went on (`/model Grok 4.7`): anything else there was typed by the person.
    public func closeLivePicker(_ agent: HerdrAgent) throws {
        guard let kind = agent.kind else { return }
        for _ in 0..<4 {
            guard Self.step(kind: kind, screen: try screen(agent)) != nil else { break }
            try sendKeys(agent, keys: ["esc"])
            Thread.sleep(forTimeInterval: 0.3)
        }
        guard kind == .grok, let box = try liveWait(agent, { [self] _ in try? inputBox(agent) }) else { return }
        let left = box.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard ["/model", "/effort"].contains(where: { left == $0 || left.hasPrefix($0 + " ") }) else { return }
        try sendKeys(agent, keys: box.clearingKeys)
    }

    // MARK: - Steps

    static func step(kind: AgentKind, screen: String) -> AgentLiveStep? {
        switch kind {
        case .grok:
            // Not the list of commands that shows while one is typed.
            guard let picker = GrokScreens.picker(screen: screen),
                  picker.command.hasPrefix("/model") || picker.command.hasPrefix("/effort"),
                  !picker.rows.contains(where: { $0.label.hasPrefix("/") })
            else { return nil }
            return AgentLiveStep(choice: picker.choice, rows: picker.rows)
        case .agy:
            if let picker = AgyScreens.modelPicker(screen: screen) {
                return AgentLiveStep(choice: .model, rows: picker.rows)
            }
            if let slider = AgyScreens.effortSlider(screen: screen) {
                return AgentLiveStep(choice: .effort, rows: slider.levels, current: slider.selected)
            }
            return nil
        case .claude, .codex:
            return nil
        }
    }

    private func pickGrok(_ agent: HerdrAgent, in shown: AgentLiveStep, row: Int) throws -> AgentLiveOutcome {
        // A step that changed since it was shown (or is gone) is not picked
        // from; the picker is closed as Cancel would.
        guard var picker = try liveWait(agent, { GrokScreens.picker(screen: $0) }),
              picker.rows.map(\.label) == shown.rows
        else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        for _ in 0..<3 {
            guard let at = picker.cursor, at != row else { break }
            try sendKeys(agent, keys: ClaudeScreens.moves(from: at, to: row, back: "up", forward: "down"))
            picker = try liveWait(agent, { GrokScreens.picker(screen: $0).flatMap { $0.cursor != at ? $0 : nil } }) ?? picker
        }
        guard picker.cursor == row else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        try sendKeys(agent, keys: ["enter"])
        let before = picker
        let next: AgentLiveOutcome? = try liveWait(agent, tries: 20) { screen in
            if let step = GrokScreens.picker(screen: screen) {
                guard step != before else { return nil }
                return .step(AgentLiveStep(choice: step.choice, rows: step.rows))
            }
            // Back at an empty box: the command ran.
            guard GrokScreens.inputBox(ansiScreen: screen)?.isEmpty == true, let look = GrokScreens.look(screen: screen) else { return nil }
            return .done(AgentLiveLook(mode: look.mode, model: look.model, effort: look.effort))
        }
        guard let next else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        return next
    }

    private func pickAgy(_ agent: HerdrAgent, in shown: AgentLiveStep, row: Int) throws -> AgentLiveOutcome {
        let screen = try self.screen(agent)
        if shown.choice == .model, var picker = AgyScreens.modelPicker(screen: screen), picker.rows.map(\.label) == shown.rows {
            // A model moves the cursor; the slider under the list is then that model's.
            for _ in 0..<3 {
                guard let at = picker.cursor, at != row else { break }
                try sendKeys(agent, keys: ClaudeScreens.moves(from: at, to: row, back: "up", forward: "down"))
                picker = try liveWait(agent, { AgyScreens.modelPicker(screen: $0).flatMap { $0.cursor != at ? $0 : nil } }) ?? picker
            }
            guard picker.cursor == row, let slider = picker.slider else {
                try? closeLivePicker(agent)
                throw liveMenuUp(agent)
            }
            return .step(AgentLiveStep(choice: .effort, rows: slider.levels, current: slider.selected))
        }
        // The effort: in `/model` under the model picked, or `/effort`'s own slider.
        func slider(_ screen: String) -> AgyScreens.EffortSlider? {
            AgyScreens.modelPicker(screen: screen)?.slider ?? AgyScreens.effortSlider(screen: screen)
        }
        guard shown.choice == .effort, var now = slider(screen), now.levels == shown.rows else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        for _ in 0..<3 {
            guard let at = now.selected, at != row else { break }
            try sendKeys(agent, keys: ClaudeScreens.moves(from: at, to: row, back: "left", forward: "right"))
            now = try liveWait(agent, { slider($0).flatMap { $0.selected != at ? $0 : nil } }) ?? now
        }
        guard now.selected == row else {
            try? closeLivePicker(agent)
            throw liveMenuUp(agent)
        }
        try sendKeys(agent, keys: ["enter"])
        let look = try liveWait(agent, tries: 20) { AgyScreens.footer(screen: $0) }
        return .done(look.map { AgentLiveLook(mode: $0.mode, model: $0.model, effort: $0.effort) })
    }

    private func liveMenuUp(_ agent: HerdrAgent) -> HerdrError {
        HerdrError(code: Self.menuMissing, message: "\(agent.kind?.displayName ?? "Herdr") didn’t show its menu, so nothing was changed. Try again, or change it in its terminal.")
    }

    private func liveBusy(_ agent: HerdrAgent) -> HerdrError {
        HerdrError(code: HerdrError.agentBlocked, message: "\(agent.kind?.displayName ?? "Herdr") is busy. Try again when it’s waiting for you.")
    }

    /// Reads the screen until `parse` finds what it looks for; nil when it
    /// never does. The agent redraws a moment after a key lands.
    private func liveWait<T>(_ agent: HerdrAgent, tries: Int = 10, _ parse: (String) -> T?) throws -> T? {
        for attempt in 0..<tries {
            if attempt > 0 { Thread.sleep(forTimeInterval: 0.2) }
            if let found = parse(try screen(agent)) { return found }
        }
        return nil
    }
}
