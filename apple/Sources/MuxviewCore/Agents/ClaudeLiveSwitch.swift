import Foundation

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

    /// The mode Claude Code's footer shows now; nil when its input box is
    /// not on screen (a menu or a dialog is up).
    public func permissionMode(_ agent: HerdrAgent) throws -> String? {
        try liveMode(screen(agent))
    }

    /// The mode and effort Claude Code shows now, from one read of its
    /// screen; nil when its input box is not on screen.
    /// `tries` reads again while a menu or a question is still closing.
    public func liveSettings(_ agent: HerdrAgent, tries: Int = 1) throws -> ClaudeLiveSettings? {
        try waitFor(agent, tries: tries) { [self] screen in
            liveMode(screen).map {
                ClaudeLiveSettings(
                    mode: $0, effort: ClaudeScreens.effortIndicator(screen: screen),
                    background: ClaudeScreens.background(screen: screen) ?? .none
                )
            }
        }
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
        try requireNotBlocked(agent)
        guard var current = try permissionMode(agent) else { throw menuUp() }
        var seen: [String] = []
        for _ in 0...ClaudeScreens.modeCycle.count {
            if current == mode { return true }
            if seen.contains(current) { return false }
            seen.append(current)
            try sendKeys(agent, keys: ["shift+tab"])
            let before = current
            guard let next = try waitFor(agent, { [self] screen in liveMode(screen).flatMap { $0 != before ? $0 : nil } }) else {
                throw menuUp()
            }
            current = next
        }
        return current == mode
    }

    /// Picks `alias` (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
    /// `/model` picker for this session only.
    public func switchModel(_ agent: HerdrAgent, to alias: String) throws -> ClaudeSwitchOutcome {
        try openPicker(agent, command: "/model")
        guard var picker = try waitFor(agent, { ClaudeScreens.modelPicker(screen: $0) }) else { throw menuUp() }
        guard picker.offersSessionOnly, let target = picker.index(ofModel: alias) else {
            try? sendKeys(agent, keys: ["esc"])
            throw HerdrError(code: Self.choiceMissing, message: "Claude Code’s menu has no “\(alias)”, so nothing was changed.")
        }
        if picker.rows[target].isCurrent {
            // Already the session's model, whatever the log said last.
            try sendKeys(agent, keys: ["esc"])
            return .done(effort: picker.effort)
        }
        for _ in 0..<3 {
            guard let at = picker.cursor, at != target else { break }
            try sendKeys(agent, keys: ClaudeScreens.moves(from: at, to: target, back: "up", forward: "down"))
            picker = try waitFor(agent, { ClaudeScreens.modelPicker(screen: $0).flatMap { $0.cursor != at ? $0 : nil } }) ?? picker
        }
        guard picker.cursor == target else { return try giveUp(agent) }
        try sendKeys(agent, keys: ["s"])
        return try afterPick(agent, effort: picker.effort)
    }

    /// Sets `level` (`low` … `max`) in Claude Code's `/effort` slider for
    /// this session only.
    public func switchEffort(_ agent: HerdrAgent, to level: String) throws -> ClaudeSwitchOutcome {
        try openPicker(agent, command: "/effort")
        guard var slider = try waitFor(agent, { ClaudeScreens.effortSlider(screen: $0) }) else { throw menuUp() }
        guard slider.offersSessionOnly, let target = slider.levels.firstIndex(of: level) else {
            try? sendKeys(agent, keys: ["esc"])
            throw HerdrError(code: Self.choiceMissing, message: "Claude Code’s menu has no “\(level)”, so nothing was changed.")
        }
        if slider.selected == target {
            try sendKeys(agent, keys: ["esc"])
            return .done(effort: level)
        }
        for _ in 0..<3 {
            if slider.selected == target { break }
            let before = slider.selected
            // From automatic (no mark) the slider is walked down to its first level.
            let keys = before.map { ClaudeScreens.moves(from: $0, to: target, back: "left", forward: "right") }
                ?? Array(repeating: "left", count: slider.levels.count)
            try sendKeys(agent, keys: keys)
            slider = try waitFor(agent, { ClaudeScreens.effortSlider(screen: $0).flatMap { $0.selected != before ? $0 : nil } }) ?? slider
        }
        guard slider.selected == target else { return try giveUp(agent) }
        try sendKeys(agent, keys: ["s"])
        return try afterPick(agent, effort: level)
    }

    /// Answers the question a switch brought up, by the choice's digit.
    /// Claude Code's "No, go back" returns to the picker it came from; that
    /// is closed without a pick, as Esc does at the desk, so Claude Code is
    /// at its prompt again either way.
    public func answer(_ agent: HerdrAgent, key: String) throws {
        try sendKeys(agent, keys: [key])
        let backInPicker: Bool? = try waitFor(agent, tries: 15) { screen in
            if ClaudeScreens.question(screen: screen) != nil { return nil }
            if ClaudeInputBox.parse(screen: screen) != nil { return false }
            if ClaudeScreens.modelPicker(screen: screen) != nil || ClaudeScreens.effortSlider(screen: screen) != nil { return true }
            return nil
        }
        if backInPicker == true { try sendKeys(agent, keys: ["esc"]) }
    }

    /// Ends Claude Code in its pane with `/exit` and starts it again on the
    /// same session with `options` on its command line: what a person does
    /// at the desk to turn on something Claude Code takes only at start
    /// (Bypass permissions). The conversation carries on.
    public func restart(
        _ agent: HerdrAgent, sessionId: String, options: AgentStartOptions, label: String
    ) throws -> HerdrAgent {
        try requireIdleAndEmpty(agent)
        if agent.knownByProcess {
            let arguments = HerdrCLI.agentArguments(kind: .claude, resume: sessionId, options: options)
            return try restartInTerminal(agent, kind: .claude, sessionId: sessionId, arguments: arguments, cwd: agent.cwd, label: label)
        }
        let herdr = try cli(for: agent)
        try HerdrReply.check(try run(herdr.prompt(target: agent.target, text: "/exit"), timeout: 20))
        var gone = false
        for _ in 0..<40 {
            Thread.sleep(forTimeInterval: 0.25)
            guard let agents = try? HerdrReply.agents(try run(herdr.agentList(), timeout: 12)) else { continue }
            if !agents.contains(where: { $0.paneId == agent.paneId }) { gone = true; break }
        }
        guard gone else { throw HerdrError(code: Self.restartFailed, message: "Claude Code didn’t exit, so it wasn’t restarted.") }
        let arguments = HerdrCLI.agentArguments(kind: .claude, resume: sessionId, options: options)
        do {
            return try startAgent(
                herdr, name: HerdrCLI.agentName(sessionId: sessionId), kind: .claude,
                paneId: agent.paneId, arguments: arguments, sessionId: sessionId
            )
        } catch {
            // The pane closed with Claude Code (it was the pane's own command): a new one.
            guard let cwd = agent.cwd else { throw error }
            return try start(kind: .claude, cwd: cwd, label: label, resume: sessionId, options: options)
        }
    }

    /// What each Claude Code runs in the background, by agent id, from one
    /// read of the bottom of their screens. An agent whose screen shows no
    /// input box (a dialog is up) is left out.
    public func backgrounds(of agents: [HerdrAgent]) throws -> [String: ClaudeScreens.Background] {
        guard herdr != nil, !agents.isEmpty else { return [:] }
        let screens = HerdrReply.screenBottoms(try run(HerdrCLI.screenBottoms(of: agents), timeout: 15))
        return screens.compactMapValues { ClaudeScreens.background(screen: $0) }
    }

    /// What the screens of agents that ended their turn say, in one `exec`,
    /// by agent id: how much each runs in the background, and whether a
    /// Codex waits at a picker Herdr reads as idle. A list shows these.
    public func restingScreens(of agents: [HerdrAgent]) throws -> [String: AgentRestingScreen] {
        guard herdr != nil, !agents.isEmpty else { return [:] }
        let screens = HerdrReply.screenBottoms(try run(HerdrCLI.screenBottoms(of: agents), timeout: 15))
        var found: [String: AgentRestingScreen] = [:]
        for agent in agents {
            guard let screen = screens[agent.id] else { continue }
            switch agent.kind {
            case .claude?:
                guard let work = ClaudeScreens.background(screen: screen) else { continue }
                found[agent.id] = AgentRestingScreen(background: work.count, asking: false)
            case .codex?:
                let look = CodexScreens.look(screen: screen)
                found[agent.id] = AgentRestingScreen(background: look.background ?? 0, asking: look.dialog != nil)
            case .grok?:
                // Its trust question, which Herdr reads as idle.
                found[agent.id] = AgentRestingScreen(background: 0, asking: GrokScreens.dialog(screen: screen) != nil)
            case .agy?, nil:
                continue
            }
        }
        return found
    }

    // MARK: - Steps

    /// Types a slash command into an idle Claude Code whose box is empty.
    /// A box with text in it is left alone: the command would join that text.
    private func openPicker(_ agent: HerdrAgent, command: String) throws {
        try requireIdleAndEmpty(agent)
        try type(agent, command)
    }

    private func requireIdleAndEmpty(_ agent: HerdrAgent) throws {
        let now = try current(agent)
        guard now.status.acceptsPrompt else {
            throw HerdrError(code: HerdrError.agentBlocked, message: "Claude Code is busy. Try again when it’s waiting for you.")
        }
        guard let box = try inputBox(agent) else { throw menuUp() }
        guard box.isEmpty else {
            throw HerdrError(code: HerdrError.inputNotEmpty, message: "Claude Code’s own input box holds text, so nothing was changed. Clear it in the terminal, then try again.")
        }
    }

    private func requireNotBlocked(_ agent: HerdrAgent) throws {
        let now = try current(agent)
        guard now.status != .blocked else {
            throw HerdrError(code: HerdrError.agentBlocked, message: "Claude Code is busy. Try again when it’s waiting for you.")
        }
    }

    /// After `s`: the picker closes, or Claude Code asks first.
    private func afterPick(_ agent: HerdrAgent, effort: String?) throws -> ClaudeSwitchOutcome {
        let outcome: ClaudeSwitchOutcome? = try waitFor(agent, tries: 15) { screen in
            if let question = ClaudeScreens.question(screen: screen) { return .question(question, effort: effort) }
            return ClaudeInputBox.parse(screen: screen) != nil ? .done(effort: effort) : nil
        }
        guard let outcome else { return try giveUp(agent) }
        return outcome
    }

    /// The picker did not do what was asked: it is closed without a pick.
    private func giveUp<T>(_ agent: HerdrAgent) throws -> T {
        try? sendKeys(agent, keys: ["esc"])
        throw menuUp()
    }

    private func menuUp() -> HerdrError {
        HerdrError(code: Self.menuMissing, message: "Claude Code didn’t show its menu, so nothing was changed. Try again, or change it in its terminal.")
    }

    /// Reads the screen until `parse` finds what it looks for; nil when it
    /// never does. The agent redraws a moment after a key lands.
    private func waitFor<T>(_ agent: HerdrAgent, tries: Int = 10, _ parse: (String) -> T?) throws -> T? {
        for attempt in 0..<tries {
            if attempt > 0 { Thread.sleep(forTimeInterval: 0.2) }
            if let found = parse(try screen(agent)) { return found }
        }
        return nil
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
