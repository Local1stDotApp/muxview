import Foundation

/// What comes after a pick in one of Codex's pickers.
public enum CodexPickStep: Equatable, Sendable {
    /// Codex shows another step (a model's reasoning levels, "More
    /// reasoning…", the Full Access question, or the list again after Cancel).
    case picker(CodexScreens.Picker)
    /// Codex is back at its box; its footer as it reads now.
    case done(CodexScreens.Footer?)
}

/// Changing a running Codex session from the phone through Codex's own
/// `/model` and `/permissions` pickers and Shift+Tab, as at the desk (see
/// `CodexScreens`). The app shows each step's rows in Codex's words and
/// presses the keys for the row picked. Nothing is written: where Codex's
/// Enter would also save the pick as the default (`enter default`), only
/// `s` (this session only) is pressed, and a step that offers no `s` is
/// left. Every call blocks; run it off the main actor.
extension AgentRemote {
    /// Codex's footer now; nil while its box is not on screen. `tries` reads
    /// again while a picker is still closing.
    public func codexFooter(_ agent: HerdrAgent, tries: Int = 1) throws -> CodexScreens.Footer? {
        try codexWait(agent, tries: tries) { CodexScreens.footer(screen: $0) }
    }

    /// One look at a resting Codex's screen: a picker or question it waits
    /// at though Herdr reads it as idle, what it runs in the background, and
    /// its footer.
    public func codexScreen(_ agent: HerdrAgent) throws -> CodexScreens.Look {
        CodexScreens.look(screen: try screen(agent))
    }

    /// Types `command` (`/model`, `/permissions`) into an idle Codex whose
    /// box is empty and returns the picker it opens.
    public func openCodexPicker(_ agent: HerdrAgent, command: String) throws -> CodexScreens.Picker {
        let now = try current(agent)
        guard now.status.acceptsPrompt else {
            throw HerdrError(code: HerdrError.agentBlocked, message: "Codex is busy. Try again when it’s waiting for you.")
        }
        let ansi = try readScreen(agent, ansi: true)
        // Without colours (herdr-core) its hint reads as text; see `AgentScreens`.
        let read = !agent.screenHasColours
            ? AgentScreens.inputBox(kind: .codex, ansiScreen: ansi, plain: true).map(\.isEmpty)
            : CodexScreens.inputIsEmpty(ansiScreen: ansi)
        guard let empty = read else { throw codexMenuUp() }
        guard empty else {
            // The command would join what is typed there.
            throw HerdrError(code: HerdrError.inputNotEmpty, message: "Codex’s own input box holds text, so nothing was changed. Clear it in the terminal, then try again.")
        }
        try type(agent, command)
        guard let picker = try codexWait(agent, tries: 15, { CodexScreens.picker(screen: $0) }) else { throw codexMenuUp() }
        return picker
    }

    /// Picks `row` of `shown`, the step the app showed: `s` where Codex
    /// offers it, else Enter. Returns what Codex shows next.
    public func pickCodexRow(_ agent: HerdrAgent, in shown: CodexScreens.Picker, row: Int) throws -> CodexPickStep {
        guard var picker = try codexWait(agent, { CodexScreens.picker(screen: $0) }),
              Self.sameStep(picker, shown), shown.rows.indices.contains(row)
        else { throw codexMenuUp() }
        for _ in 0..<3 {
            guard let at = picker.cursor, at != row else { break }
            try sendKeys(agent, keys: CodexScreens.moves(from: at, to: row))
            picker = try codexWait(agent, { CodexScreens.picker(screen: $0).flatMap { $0.cursor != at ? $0 : nil } }) ?? picker
        }
        guard picker.cursor == row else {
            try? closeCodexPicker(agent)
            throw codexMenuUp()
        }
        // The keys line as it reads with the cursor on the row. "More
        // reasoning…" opens the higher levels and saves nothing; on a level,
        // Enter would save it in config.toml, so only `s` is pressed.
        let key: String
        if picker.moreRow == row {
            key = "enter"
        } else if picker.offersSessionOnly {
            key = "s"
        } else if picker.enterSavesDefault {
            try? closeCodexPicker(agent)
            throw HerdrError(code: Self.choiceMissing, message: "Codex’s menu has no “\(shown.rows[row].label)”, so nothing was changed.")
        } else {
            key = "enter"
        }
        try sendKeys(agent, keys: [key])
        // A level picked with `s`: Codex is back at its box a moment before
        // its footer names the new level (and model), so the footer is read
        // until it does.
        let picked = key == "s" ? picker.levels[row] : nil
        let pickedModel = key == "s" ? picker.reasoningModel : nil
        let pickedDefault = picker.rows[row].isDefault
        var lastFooter: CodexScreens.Footer?
        // Up to about 5 s: Codex 0.173 shows a new effort big in the footer's
        // place (`M A X`) for about 2.5 s first.
        let next: CodexPickStep? = try codexWait(agent, tries: 25) { screen in
            if let step = CodexScreens.picker(screen: screen) {
                return Self.sameStep(step, picker) ? nil : .picker(step)
            }
            guard let footer = CodexScreens.footer(screen: screen) else { return nil }
            lastFooter = footer
            return Self.footer(footer, shows: picked, model: pickedModel, isDefault: pickedDefault) ? .done(footer) : nil
        }
        if let next { return next }
        // The box is back but its footer still reads otherwise: what it says.
        if let lastFooter { return .done(lastFooter) }
        try? closeCodexPicker(agent)
        throw codexMenuUp()
    }

    /// Whether the footer names the level and model just picked. Codex's
    /// default level may read as "default".
    static func footer(_ footer: CodexScreens.Footer, shows effort: String?, model: String?, isDefault: Bool) -> Bool {
        if let model, footer.model.caseInsensitiveCompare(model) != .orderedSame { return false }
        guard let effort else { return true }
        return footer.effort == effort || (footer.effort == nil && isDefault)
    }

    /// Esc until Codex is back at its box, as at the desk; each Esc goes
    /// back one step.
    public func closeCodexPicker(_ agent: HerdrAgent) throws {
        for _ in 0..<4 {
            // A question drawn over the conversation leaves the box under it.
            guard CodexScreens.picker(screen: try screen(agent)) != nil else { return }
            try sendKeys(agent, keys: ["esc"])
            Thread.sleep(forTimeInterval: 0.3)
        }
    }

    /// Shift+Tab until the footer shows Plan mode `on` (or off). Codex cycles
    /// Default and Plan. Returns the footer as it reads then.
    public func setCodexPlan(_ agent: HerdrAgent, on: Bool) throws -> CodexScreens.Footer {
        let now = try current(agent)
        guard now.status != .blocked else {
            throw HerdrError(code: HerdrError.agentBlocked, message: "Codex is busy. Try again when it’s waiting for you.")
        }
        guard var footer = try codexFooter(agent) else { throw codexMenuUp() }
        for _ in 0..<3 {
            if footer.plan == on { return footer }
            try sendKeys(agent, keys: ["shift+tab"])
            let before = footer.plan
            guard let flipped = try codexWait(agent, tries: 25, { CodexScreens.footer(screen: $0).flatMap { $0.plan != before ? $0 : nil } }) else {
                throw codexMenuUp()
            }
            footer = try codexSettled(agent, from: flipped)
        }
        guard footer.plan == on else { throw codexMenuUp() }
        return footer
    }

    // MARK: - Steps

    /// The same step: what the app showed is what Codex still shows.
    private static func sameStep(_ a: CodexScreens.Picker, _ b: CodexScreens.Picker) -> Bool {
        a.title == b.title && a.rows.map(\.label) == b.rows.map(\.label)
    }

    /// The footer once Codex has redrawn it. Codex 0.169 keeps a model and
    /// effort for each of Default and Plan mode: as Plan mode ends, the
    /// footer first loses its "Plan mode" with Plan's effort still in it,
    /// then comes back with Default's ("Model changed to gpt-6-luna max for
    /// Default mode."). Read until three reads in a row agree, `first` being
    /// the first of them. (Found by the Android walk.) Codex 0.173 shows the
    /// new effort big in the footer's place for about 2.5 s on the way.
    private func codexSettled(_ agent: HerdrAgent, from first: CodexScreens.Footer) throws -> CodexScreens.Footer {
        var last: CodexScreens.Footer? = first
        var same = 1
        for _ in 0..<25 {
            Thread.sleep(forTimeInterval: 0.2)
            let now = CodexScreens.footer(screen: try screen(agent))
            same = now != nil && now == last ? same + 1 : 1
            last = now
            if same >= 3, let now { return now }
        }
        return last ?? first
    }

    private func codexMenuUp() -> HerdrError {
        HerdrError(code: Self.menuMissing, message: "Codex didn’t show its menu, so nothing was changed. Try again, or change it in its terminal.")
    }

    private func codexWait<T>(_ agent: HerdrAgent, tries: Int = 10, _ parse: (String) -> T?) throws -> T? {
        for attempt in 0..<tries {
            if attempt > 0 { Thread.sleep(forTimeInterval: 0.2) }
            if let found = parse(try screen(agent)) { return found }
        }
        return nil
    }
}
