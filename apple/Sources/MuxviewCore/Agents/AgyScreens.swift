import Foundation

/// The Antigravity CLI's own screens (1.5.22), as `herdr agent read --source
/// visible` prints them.
///
/// The input box is a `>` line between two full-width rules, over a footer
/// that says what the keys do and, on the right, the mode, the model and the
/// effort:
///
///     ──────────────────────────────────────────
///     > what was typed
///     ──────────────────────────────────────────
///     ? for shortcuts            auto · Gemini 4 Neon · high
///
/// An empty box may show a hint in grey ("Auto mode: edits & safe commands
/// auto-approved"). While the CLI works, a braille spinner and what it does
/// ("Generating...", "Running command...") sit over the box, a tip under
/// them, and the footer reads "esc to cancel". A permission request
/// replaces the box with numbered choices (`> 1. Yes, run command`) that a
/// digit picks, as in Claude Code; turns are set apart by shorter rules.
public enum AgyScreens {
    /// The box, from a screen read with `--format ansi`; nil when it is not
    /// on screen (a dialog replaced it).
    public static func inputBox(ansiScreen: String) -> ClaudeInputBox? {
        let rows = ansiScreen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { StyledLine(String($0)) }
        guard let (top, bottom) = box(rows.map { String($0.plain) }) else { return nil }
        let inside = rows[(top + 1)..<bottom]
        guard let first = inside.first, first.plain.first == ">" else { return nil }
        let start = first.plain.count > 1 && first.plain[1] == " " ? 2 : 1
        var texts = [first.text(from: start)]
        for row in inside.dropFirst() {
            texts.append(String(row.plain).trimmingCharacters(in: .whitespaces))
        }
        while let last = texts.last, last.trimmingCharacters(in: .whitespaces).isEmpty { texts.removeLast() }
        if texts.isEmpty || (inside.count == 1 && first.isFaintOnly(from: start)) {
            return ClaudeInputBox(text: "", lines: 1)
        }
        return ClaudeInputBox(text: texts.joined(separator: "\n"), lines: inside.count)
    }

    /// The spinner's line over the box while the CLI works ("Generating...",
    /// "Running command..."), with the tip under it as a note. Nil when none
    /// shows.
    public static func activity(screen: String) -> ClaudeScreens.Activity? {
        let lines = GrokScreens.plainLines(screen)
        let end = box(lines)?.top ?? lines.count
        for index in stride(from: end - 1, through: max(0, end - 10), by: -1) {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard let mark = trimmed.unicodeScalars.first, GrokScreens.isSpinner(mark) else { continue }
            let verb = String(trimmed.unicodeScalars.drop { GrokScreens.isSpinner($0) }).trimmingCharacters(in: .whitespaces)
            guard !verb.isEmpty else { continue }
            let notes = lines[(index + 1)..<end]
                .map { $0.trimmingCharacters(in: .whitespaces) }
                .filter { !$0.isEmpty && !isRule($0) }
                .map { $0.hasPrefix("└ ") ? String($0.dropFirst(2)) : $0 }
            return ClaudeScreens.Activity(verb: verb, elapsed: nil, details: [], notes: notes)
        }
        return nil
    }

    /// The footer under the box. Nil when the box is not on screen.
    public static func statusLines(screen: String) -> [String]? {
        let lines = GrokScreens.plainLines(screen)
        guard let (_, bottom) = box(lines) else { return nil }
        return lines[(bottom + 1)...].map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    /// What the footer's right side says the session runs: "auto · Gemini 4
    /// Neon · high". `mode` by Claude Code's names (`accept-edits` is
    /// `acceptEdits`); the default mode shows none and reads `default`.
    public struct Footer: Equatable, Sendable {
        public let mode: String
        public let model: String
        public let effort: String?
    }

    /// The footer's mode, model and effort; nil when the box is not on
    /// screen (a picker or a dialog is up).
    public static func footer(screen: String) -> Footer? {
        let lines = GrokScreens.plainLines(screen)
        guard let (_, bottom) = box(lines),
              let line = lines[(bottom + 1)...].first(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty })
        else { return nil }
        // The right side, set apart from the key hints by a run of spaces.
        guard let right = line.components(separatedBy: "  ").map({ $0.trimmingCharacters(in: .whitespaces) })
            .last(where: { !$0.isEmpty }), right.contains(" · ")
        else { return nil }
        let parts = right.components(separatedBy: " · ")
        switch parts.count {
        case 3: return Footer(mode: mode(parts[0]), model: parts[1], effort: parts[2].lowercased())
        case 2: return Footer(mode: "default", model: parts[0], effort: parts[1].lowercased())
        default: return nil
        }
    }

    static func mode(_ shown: String) -> String {
        switch shown.lowercased() {
        case "accept-edits": return "acceptEdits"
        case let other: return other
        }
    }

    /// The `/model` picker ("Switch Model"): the models, the one under `>`
    /// the cursor and the one marked "(current)", and under them the effort
    /// slider for the model under the cursor.
    public struct ModelPicker: Equatable, Sendable {
        public let rows: [GrokScreens.Picker.Row]
        public let cursor: Int?
        public let slider: EffortSlider?
    }

    /// An effort slider (`◂ ●━━━◉───○ ▸` over "low medium high"): the
    /// levels, and the one under `◉`.
    public struct EffortSlider: Equatable, Sendable {
        public let levels: [String]
        public let selected: Int?
    }

    public static func modelPicker(screen: String) -> ModelPicker? {
        let lines = GrokScreens.plainLines(screen)
        guard let title = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "Switch Model" }) else { return nil }
        var rows: [GrokScreens.Picker.Row] = []
        var cursor: Int?
        var index = title + 1
        while index < lines.count {
            let line = lines[index]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            index += 1
            if trimmed.isEmpty || trimmed.hasPrefix("Search:") || isRule(line) || trimmed.allSatisfy({ $0 == "─" }) { continue }
            if trimmed.hasPrefix("Effort") || trimmed.hasPrefix("Keyboard:") { break }
            var label = trimmed
            if label.hasPrefix("> ") {
                cursor = rows.count
                label = String(label.dropFirst(2))
            }
            let current = label.hasSuffix("(current)")
            if current { label = String(label.dropLast("(current)".count)) }
            rows.append(.init(label: label.trimmingCharacters(in: .whitespaces), mark: current ? "(current)" : nil))
        }
        guard !rows.isEmpty else { return nil }
        return ModelPicker(rows: rows, cursor: cursor, slider: slider(lines[title...]))
    }

    /// The `/effort` slider ("Set Effort").
    public static func effortSlider(screen: String) -> EffortSlider? {
        let lines = GrokScreens.plainLines(screen)
        guard let title = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "Set Effort" }) else { return nil }
        return slider(lines[title...])
    }

    static func slider(_ lines: ArraySlice<String>) -> EffortSlider? {
        guard let at = lines.firstIndex(where: { $0.contains("◂") && $0.contains("▸") }), at + 1 < lines.endIndex else { return nil }
        let marks = lines[at].filter { "●◉○".contains($0) }
        let levels = lines[at + 1].split(separator: " ").map(String.init)
        guard !levels.isEmpty, marks.count == levels.count else { return nil }
        return EffortSlider(levels: levels, selected: marks.firstIndex(of: "◉").map { marks.distance(from: marks.startIndex, to: $0) })
    }

    /// The box's two rules: the last full-width pair with the box's `>`
    /// line between them and only the footer under them. A dialog's rule has
    /// the dialog under it; the rules between turns are shorter.
    static func box(_ lines: [String]) -> (top: Int, bottom: Int)? {
        let width = lines.map { isRule($0) ? $0.trimmingCharacters(in: .whitespaces).count : 0 }.max() ?? 0
        guard width >= 20 else { return nil }
        func full(_ line: String) -> Bool { isRule(line) && line.trimmingCharacters(in: .whitespaces).count == width }
        guard let bottom = lines.lastIndex(where: full),
              let top = lines[..<bottom].lastIndex(where: full),
              bottom - top > 1,
              lines[top + 1].trimmingCharacters(in: .whitespaces).hasPrefix(">"),
              lines[(bottom + 1)...].filter({ !$0.trimmingCharacters(in: .whitespaces).isEmpty }).count <= 3
        else { return nil }
        return (top, bottom)
    }

    static func isRule(_ line: String) -> Bool {
        let marks = line.filter { $0 != " " }
        return marks.count >= 20 && marks.allSatisfy { $0 == "─" }
    }
}

/// The screens of every kind of agent, for the parts XFiles reads the same
/// way whichever agent draws them.
public enum AgentScreens {
    /// The input box, from a screen read with `--format ansi`.
    /// `plain`: the screen came without its colours (herdr-core keeps none
    /// for a reader), so a hint in an empty box reads like typed text; the
    /// agents' own hints are known by their words.
    public static func inputBox(kind: AgentKind, ansiScreen: String, plain: Bool = false) -> ClaudeInputBox? {
        let box: ClaudeInputBox?
        switch kind {
        case .claude: box = ClaudeInputBox.parse(screen: ansiScreen)
        case .codex: box = CodexScreens.inputBox(ansiScreen: ansiScreen)
        case .grok: box = GrokScreens.inputBox(ansiScreen: ansiScreen)
        case .agy: box = AgyScreens.inputBox(ansiScreen: ansiScreen)
        }
        guard plain, let found = box, found.lines == 1, isHint(kind: kind, found.text) else { return box }
        return ClaudeInputBox(text: "", lines: 1)
    }

    /// What an agent shows in its empty box: Claude Code's suggestion
    /// (`Try "how does <filepath> work?"`), Codex's "Ask Codex to do
    /// anything", the Antigravity CLI's mode ("Auto mode: … (shift+tab to
    /// cycle)"). Grok Build shows none.
    public static func isHint(kind: AgentKind, _ text: String) -> Bool {
        let shown = text.trimmingCharacters(in: .whitespaces)
        switch kind {
        case .claude: return shown.hasPrefix("Try \"") && shown.hasSuffix("\"")
        case .codex: return shown == "Ask Codex to do anything"
        case .agy: return shown.hasSuffix("(shift+tab to cycle)") && shown.contains(" mode")
        case .grok: return false
        }
    }

    /// The line the agent shows while it works, which its log never holds.
    public static func activity(kind: AgentKind, screen: String) -> ClaudeScreens.Activity? {
        switch kind {
        case .claude: return ClaudeScreens.activity(screen: screen)
        case .codex: return CodexScreens.activity(screen: screen)
        case .grok: return GrokScreens.activity(screen: screen)
        case .agy: return AgyScreens.activity(screen: screen)
        }
    }

    /// What the agent shows around its box besides what was typed.
    public static func statusLines(kind: AgentKind, screen: String) -> [String]? {
        switch kind {
        case .claude: return ClaudeScreens.statusLines(screen: screen)
        case .codex: return CodexScreens.statusLines(screen: screen)
        case .grok: return GrokScreens.statusLines(screen: screen)
        case .agy: return AgyScreens.statusLines(screen: screen)
        }
    }

    /// The dialog a blocked agent waits at, as its terminal draws it.
    public static func dialog(kind: AgentKind, screen: String) -> String {
        if kind == .codex, let question = CodexScreens.dialog(screen: screen),
           question.trimmingCharacters(in: .whitespaces).hasPrefix("Question ") {
            // Codex's question tool ("Question 1/1") opens at its question.
            return question
        }
        if kind == .grok, let dialog = GrokScreens.dialog(screen: screen) { return dialog }
        return AgentScreenText.dialog(fromScreen: screen)
    }

    /// A dialog the agent shows while Herdr reads it as idle: Codex's
    /// pickers and questions, Grok's trust question. A message typed then
    /// would answer it. Nil when none is up, and for agents whose every
    /// dialog Herdr reads as blocked.
    public static func idleDialog(kind: AgentKind, screen: String) -> String? {
        switch kind {
        case .codex: return CodexScreens.dialog(screen: screen)
        case .grok: return GrokScreens.dialog(screen: screen)
        case .claude, .agy: return nil
        }
    }

    /// The keys that pick a dialog's choices.
    public static func choiceKeys(kind: AgentKind, in dialog: String) -> [String] {
        kind == .grok ? GrokScreens.choiceKeys(in: dialog) : AgentScreenText.choiceKeys(in: dialog)
    }

    /// The keys a dialog's buttons press, with their labels: those that pick
    /// its choices, then the ones its terminal offers around them (arrows
    /// where no choice has a key, Esc, Enter). Grok Build's Esc only moves
    /// to its scrollback, and one of its choices has no key: its own Tab
    /// (the next choice), Enter (the one marked `(●)`) and Ctrl+C (cancel,
    /// as its key hints say) stand in.
    public static func dialogKeys(kind: AgentKind, in dialog: String) -> [(label: String, key: String)] {
        var keys = choiceKeys(kind: kind, in: dialog).map { (label: $0, key: $0) }
        guard kind != .grok else {
            if dialog.contains("Tab:") { keys.append((label: "tab", key: "tab")) }
            keys.append((label: "⏎", key: "enter"))
            if dialog.contains("Ctrl+c:cancel") { keys.append((label: "ctrl+c", key: "ctrl+c")) }
            return keys
        }
        if keys.isEmpty { keys = [(label: "↑", key: "up"), (label: "↓", key: "down")] }
        keys.append((label: "esc", key: "esc"))
        keys.append((label: "⏎", key: "enter"))
        return keys
    }

    /// What a dialog's button sends: its key, except a numbered choice in a
    /// Codex list that takes no digits (`CodexScreens.picksWithArrows`),
    /// where the arrows move from the marked choice to it and Enter picks
    /// it, as at the desk. A digit sent there did nothing.
    public static func keysPressed(for key: String, kind: AgentKind, in dialog: String) -> [String] {
        guard kind == .codex, let target = Int(key), CodexScreens.picksWithArrows(dialog),
              let marked = AgentScreenText.markedChoice(in: dialog)
        else { return [key] }
        let steps = target - marked
        return Array(repeating: steps > 0 ? "down" : "up", count: abs(steps)) + ["enter"]
    }
}
