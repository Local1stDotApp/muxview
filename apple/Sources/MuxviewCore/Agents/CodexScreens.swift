import Foundation

/// Codex CLI's own screens (0.169), as `herdr agent read --source visible`
/// prints them: the footer under its input box, and the pickers `/model` and
/// `/permissions` open. XFiles reads them to change a running session with
/// the keys a person uses at the desk.
///
/// The footer reads `GPT-6-Luna high · ~ · thread name`, with "Plan mode
/// (⇧tab to cycle)" at the end of the line under it while Plan mode is on.
/// A picker is a numbered list over a line of keys (`enter select · esc
/// back`); `›` marks the row the cursor is on, `(current)` the session's
/// value and `(default)` the one its settings name. Codex draws some (the
/// Full Access question) over the conversation, from a column to the right,
/// so rows are read from the column of that keys line.
public enum CodexScreens {
    public struct Footer: Equatable, Sendable {
        /// The model as Codex names it ("GPT-6-Luna").
        public let model: String
        /// `model_reasoning_effort`; nil where Codex shows "default".
        public let effort: String?
        public let plan: Bool

        public init(model: String, effort: String?, plan: Bool) {
            self.model = model
            self.effort = effort
            self.plan = plan
        }
    }

    /// The footer under Codex's input box; nil when the box is not free: a
    /// picker is up, or a question Codex draws over the conversation with
    /// the box still under it.
    public static func footer(screen: String) -> Footer? {
        let lines = plainLines(screen)
        guard !lines.contains(where: isKeysLine), let at = footerIndex(lines) else { return nil }
        let first = lines[at].components(separatedBy: " · ")[0].trimmingCharacters(in: .whitespaces)
        var words = first.split(separator: " ").map(String.init)
        var effort: String?
        if let last = words.last, effortWords.contains(last.lowercased()) {
            words.removeLast()
            effort = last.lowercased() == "default" ? nil : last.lowercased()
        }
        guard !words.isEmpty else { return nil }
        // Under it: the rest of a wrapped thread name, then the key hints,
        // Plan mode at their end (not a thread name that says "Plan mode").
        let plan = lines[(at + 1)...].contains { isShortcutsLine($0) && $0.contains("Plan mode") }
        return Footer(model: words.joined(separator: " "), effort: effort, plan: plan)
    }

    /// Whether Codex's input box holds nothing typed, from a screen read with
    /// `--format ansi`. Nil when the box is not on screen.
    public static func inputIsEmpty(ansiScreen: String) -> Bool? {
        inputBox(ansiScreen: ansiScreen)?.isEmpty
    }

    /// Codex's input box, from a screen read with `--format ansi`; nil when
    /// the box is not free (a picker or a question is up).
    ///
    /// Herdr types a message after whatever the box holds, as with Claude
    /// Code, so the box is read and emptied before each message. Codex draws
    /// it as a `›` line over its footer, the lines after the first two
    /// columns in, on a shaded band with a blank line under it. An empty box
    /// shows a hint in dim text ("Ask Codex to do anything").
    public static func inputBox(ansiScreen: String) -> ClaudeInputBox? {
        let rows = ansiScreen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { StyledLine(String($0)) }
        let lines = rows.map { String($0.plain).replacingOccurrences(of: "\u{00A0}", with: " ") }
        guard !lines.contains(where: isKeysLine), let at = footerIndex(lines), let box = boxIndex(lines, above: at) else { return nil }
        let first = rows[box]
        // The prompt mark and the space after it.
        let start = min(2, first.plain.count)
        var texts = [first.text(from: start)]
        for row in rows[(box + 1)..<at] {
            texts.append(row.plain.isEmpty ? "" : row.text(from: min(2, row.plain.count)))
        }
        while let last = texts.last, last.trimmingCharacters(in: .whitespaces).isEmpty { texts.removeLast() }
        // Nothing, or the hint an empty box shows.
        if texts.isEmpty || (texts.count == 1 && first.isDimOnly(from: start)) {
            return ClaudeInputBox(text: "", lines: 1)
        }
        return ClaudeInputBox(text: texts.joined(separator: "\n"), lines: texts.count)
    }

    // MARK: - Background terminals

    /// How many commands Codex keeps running in the background, as the line
    /// over its box says: `1 background terminal running · /ps to view ·
    /// /stop to close`. Herdr reads such a Codex as idle. Nil when the box
    /// is not on screen (a picker or a question is up).
    public static func backgroundTerminals(screen: String) -> Int? {
        let lines = plainLines(screen)
        guard !lines.contains(where: isKeysLine), let at = footerIndex(lines), let box = boxIndex(lines, above: at) else { return nil }
        for line in lines[max(0, box - 4)..<box].reversed() {
            let words = line.trimmingCharacters(in: .whitespaces).split(separator: " ")
            guard words.count >= 3, let count = Int(words[0]),
                  words[1] == "background", words[2].hasPrefix("terminal")
            else { continue }
            return count
        }
        return 0
    }

    /// The conversation over Codex's input box, from a read of its screen
    /// (with scrollback): the lines above the box, without the blank lines
    /// and the background line right over it. Nil when the box is not on
    /// screen (a picker, a question or a full-screen view is up).
    public static func conversation(screen: String) -> [String]? {
        let lines = plainLines(screen)
        guard !lines.contains(where: isKeysLine), let at = footerIndex(lines), let box = boxIndex(lines, above: at) else { return nil }
        var end = box
        while end > 0 {
            let line = lines[end - 1].trimmingCharacters(in: .whitespaces)
            let words = line.split(separator: " ")
            let isBackground = words.count >= 3 && Int(words[0]) != nil && words[1] == "background" && words[2].hasPrefix("terminal")
            guard line.isEmpty || isBackground else { break }
            end -= 1
        }
        return Array(lines[..<end]).map { line in
            var trimmed = line
            while trimmed.last == " " { trimmed.removeLast() }
            return trimmed
        }
    }

    /// Codex is in a turn: its status line (`• Working (3s • esc to interrupt)`)
    /// sits over the box.
    public static func isWorking(screen: String) -> Bool {
        plainLines(screen).suffix(12).contains { $0.contains("esc to interrupt") }
    }

    /// The status line over the box while Codex works, which its log never
    /// holds: `• Working (1m 05s • esc to interrupt)`, "Working" giving way
    /// to what it is thinking about. Nil when none shows.
    public static func activity(screen: String) -> ClaudeScreens.Activity? {
        for line in plainLines(screen).suffix(14).reversed() {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            guard let open = trimmed.range(of: " ("), let close = trimmed.range(of: ")", range: open.upperBound..<trimmed.endIndex),
                  trimmed[open.upperBound..<close.lowerBound].contains("to interrupt")
            else { continue }
            let parts = trimmed[open.upperBound..<close.lowerBound].components(separatedBy: " • ")
            var elapsed: Int?
            var details: [String] = []
            for part in parts {
                if elapsed == nil, details.isEmpty, let seconds = ClaudeScreens.seconds(part) { elapsed = seconds } else { details.append(part) }
            }
            var after = trimmed[close.upperBound...].trimmingCharacters(in: .whitespaces)
            if after.hasPrefix("·") { after = after.dropFirst().trimmingCharacters(in: .whitespaces) }
            var activity = ClaudeScreens.Activity(verb: String(trimmed[..<open.lowerBound]), elapsed: elapsed, details: details, notes: [])
            activity.codex = true
            activity.trailing = after.isEmpty ? nil : after
            return activity
        }
        return nil
    }

    /// What Codex shows under its input box: its footer (the model, the
    /// context left, the goal, Plan mode). Nil when the box is not free.
    public static func statusLines(screen: String) -> [String]? {
        let lines = plainLines(screen)
        guard !lines.contains(where: isKeysLine), let at = footerIndex(lines) else { return nil }
        return lines[at...].map { line -> String in
            var kept = line
            while kept.last == " " { kept.removeLast() }
            return kept.trimmingCharacters(in: .whitespaces)
        }.filter { !$0.isEmpty }
    }

    /// "59s", "1m 05s", "2h 03m 09s", as Codex's status line counts.
    public static func elapsed(_ seconds: Int) -> String {
        if seconds < 60 { return "\(seconds)s" }
        if seconds < 3600 { return "\(seconds / 60)m " + String(format: "%02ds", seconds % 60) }
        return "\(seconds / 3600)h " + String(format: "%02dm %02ds", (seconds % 3600) / 60, seconds % 60)
    }

    // MARK: - One look

    /// What one read of a resting Codex's screen says.
    public struct Look: Equatable, Sendable {
        /// The picker or question it waits at (see `dialog(screen:)`).
        public let dialog: String?
        /// Commands it keeps running; nil while the box is not on screen.
        public let background: Int?
        public let footer: Footer?

        public init(dialog: String?, background: Int?, footer: Footer?) {
            self.dialog = dialog
            self.background = background
            self.footer = footer
        }
    }

    public static func look(screen: String) -> Look {
        Look(dialog: dialog(screen: screen), background: backgroundTerminals(screen: screen), footer: footer(screen: screen))
    }

    // MARK: - Waiting at a picker

    /// A Codex list whose numbered choices take no digits: 0.17x's folder
    /// trust question ("Folder access … Trust this folder?") ignores them,
    /// and its keys line offers only `enter continue · esc back`; the
    /// arrows move between its choices. Its plan picker (`enter select`),
    /// approvals and questions do take digits.
    public static func picksWithArrows(_ dialog: String) -> Bool {
        dialog.split(whereSeparator: \.isNewline).contains { line in
            let words = line.trimmingCharacters(in: .whitespaces)
            return words.hasPrefix("enter continue") && words.contains("esc")
        }
    }

    /// The picker or question Codex waits at, as a dialog to show and
    /// answer: from its question down to its line of keys. Codex draws some
    /// of them ("Implement this plan?" after a plan) while Herdr reads it as
    /// idle, so a turn that ended on one would otherwise look finished, and
    /// a message typed then would land in the picker. Nil when none is up.
    public static func dialog(screen: String) -> String? {
        let lines = plainLines(screen).map { line -> String in
            var end = line.endIndex
            while end > line.startIndex, line[line.index(before: end)].isWhitespace { end = line.index(before: end) }
            return String(line[..<end])
        }
        guard let keysAt = lines.lastIndex(where: isAnyKeysLine) else { return nil }
        guard let firstChoice = lines[..<keysAt].lastIndex(where: { choiceNumber($0) == 1 }) else { return nil }
        // The question: the lines right over the choices, up to a blank one.
        var start = firstChoice
        var index = firstChoice - 1
        while index >= 0, lines[index].trimmingCharacters(in: .whitespaces).isEmpty { index -= 1 }
        while index >= 0, !lines[index].trimmingCharacters(in: .whitespaces).isEmpty {
            start = index
            index -= 1
        }
        var kept: [String] = []
        for line in lines[start...keysAt] where !(line.isEmpty && (kept.last?.isEmpty ?? true)) {
            kept.append(line)
        }
        return kept.joined(separator: "\n")
    }

    /// The choice number on a picker row: `› 1. Yes`, `  2. No`.
    private static func choiceNumber(_ raw: String) -> Int? {
        var line = raw.trimmingCharacters(in: .whitespaces)
        if line.hasPrefix("›") { line = line.dropFirst().trimmingCharacters(in: .whitespaces) }
        let digits = line.prefix { $0.isASCII && $0.isNumber }
        guard !digits.isEmpty, line.dropFirst(digits.count).hasPrefix(". ") else { return nil }
        return Int(digits)
    }

    /// A picker's keys (`enter select · esc back`) or a question's (`tab to
    /// add notes | enter to submit answer | esc to interrupt`).
    private static func isAnyKeysLine(_ line: String) -> Bool {
        if isKeysLine(line) { return true }
        let words = line.trimmingCharacters(in: .whitespaces)
        return words.contains("enter to ") && words.contains("esc to ")
    }

    // MARK: - Pickers

    public struct Picker: Equatable, Sendable {
        public struct Row: Equatable, Sendable {
            public let number: Int
            /// "Extra high", without the "(current)" mark.
            public let label: String
            /// The words after it, wrapped lines joined.
            public let detail: String
            public let isCurrent: Bool
            public let isDefault: Bool

            public init(number: Int, label: String, detail: String, isCurrent: Bool, isDefault: Bool) {
                self.number = number
                self.label = label
                self.detail = detail
                self.isCurrent = isCurrent
                self.isDefault = isDefault
            }
        }

        /// The lines above the rows: "Select Reasoning Level for GPT-6-Luna".
        public let title: String
        public let rows: [Row]
        /// Index into `rows` of the row the cursor is on.
        public let cursor: Int?
        /// The keys line offers `s`: the pick holds for this session only.
        public let offersSessionOnly: Bool
        /// The keys line says `enter default`: Enter would also save the pick
        /// as the default in `config.toml`.
        public let enterSavesDefault: Bool

        public init(title: String, rows: [Row], cursor: Int?, offersSessionOnly: Bool, enterSavesDefault: Bool) {
            self.title = title
            self.rows = rows
            self.cursor = cursor
            self.offersSessionOnly = offersSessionOnly
            self.enterSavesDefault = enterSavesDefault
        }

        public var current: Int? { rows.firstIndex(where: \.isCurrent) }

        public func index(of label: String) -> Int? {
            rows.firstIndex { $0.label.caseInsensitiveCompare(label) == .orderedSame }
        }

        /// `/model`'s first step: the models.
        public var isModelList: Bool { title.localizedCaseInsensitiveContains("model and effort") }

        /// A model's reasoning levels; "More reasoning…" opens the higher ones.
        public var isReasoning: Bool {
            title.localizedCaseInsensitiveContains("reasoning level") || title.localizedCaseInsensitiveContains("advanced reasoning")
        }

        public var isPermissions: Bool { title.localizedCaseInsensitiveContains("permissions") }

        /// The model whose levels a reasoning step lists ("… for GPT-6-Luna").
        public var reasoningModel: String? {
            guard let range = title.range(of: " for ", options: .caseInsensitive) else { return nil }
            let name = title[range.upperBound...].trimmingCharacters(in: .whitespaces)
            return name.isEmpty ? nil : name
        }

        /// The row that opens the higher levels ("More reasoning…").
        public var moreRow: Int? { rows.firstIndex { $0.label.hasPrefix("More reasoning") } }

        /// Each level row's `model_reasoning_effort` value, by row index.
        public var levels: [Int: String] {
            var found: [Int: String] = [:]
            for (index, row) in rows.enumerated() {
                if let value = CodexScreens.effortValue(row.label) { found[index] = value }
            }
            return found
        }
    }

    /// The picker or question on screen; nil when there is none.
    public static func picker(screen: String) -> Picker? {
        let lines = plainLines(screen)
        // The keys line closes the picker: `enter select · esc back`.
        guard let keysAt = lines.lastIndex(where: { isKeysLine($0) }) else { return nil }
        let keys = lines[keysAt]
        let column = keys.prefix { $0 == " " }.count
        var rows: [Picker.Row] = []
        var cursor: Int?
        var titleLines: [String] = []
        var index = keysAt - 1
        var pending: [String] = []
        // Rows read bottom up: a row's wrapped description lines come under it.
        var reversed: [(row: Picker.Row, cursor: Bool)] = []
        while index >= 0 {
            let line = slice(lines[index], from: column - 2)
            if let choice = numberedRow(line) {
                let detail = ([choice.detail] + pending.reversed()).filter { !$0.isEmpty }.joined(separator: " ")
                reversed.append((Picker.Row(
                    number: choice.number, label: choice.label, detail: detail,
                    isCurrent: choice.isCurrent, isDefault: choice.isDefault
                ), choice.hasCursor))
                pending = []
            } else if !reversed.isEmpty, line.trimmingCharacters(in: .whitespaces).isEmpty, pending.isEmpty {
                // The blank line over the first row: the title is above it.
                index -= 1
                break
            } else if !line.trimmingCharacters(in: .whitespaces).isEmpty {
                pending.append(line.trimmingCharacters(in: .whitespaces))
            } else if reversed.isEmpty {
                pending = []
            }
            index -= 1
        }
        guard !reversed.isEmpty else { return nil }
        for (offset, item) in reversed.reversed().enumerated() {
            rows.append(item.row)
            if item.cursor { cursor = offset }
        }
        // Rows are numbered from 1 without a gap.
        guard rows.enumerated().allSatisfy({ $0.element.number == $0.offset + 1 }) else { return nil }
        // The title: the lines over the rows up to a blank one (or the top).
        while index >= 0 {
            let line = slice(lines[index], from: column).trimmingCharacters(in: .whitespaces)
            if line.isEmpty {
                if !titleLines.isEmpty { break }
            } else {
                titleLines.insert(line, at: 0)
            }
            index -= 1
        }
        return Picker(
            title: titleLines.joined(separator: " "),
            rows: rows,
            cursor: cursor,
            offersSessionOnly: keys.contains("s session"),
            enterSavesDefault: keys.contains("enter default")
        )
    }

    /// `model_reasoning_effort` for a level's name in `/model`.
    public static func effortValue(_ label: String) -> String? {
        switch label.lowercased() {
        case "none": return "none"
        case "minimal": return "minimal"
        case "low": return "low"
        case "medium": return "medium"
        case "high": return "high"
        case "extra high": return "xhigh"
        case "max": return "max"
        case "ultra": return "ultra"
        default: return nil
        }
    }

    /// The keys that move a picker's cursor from row `from` to row `to`.
    public static func moves(from: Int, to: Int) -> [String] {
        to >= from ? Array(repeating: "down", count: to - from) : Array(repeating: "up", count: from - to)
    }

    // MARK: - Lines

    /// The words the footer may end its model on.
    private static let effortWords: Set<String> = Set(CodexModelCatalog.effortOrder + ["default"])

    private static func plainLines(_ screen: String) -> [String] {
        screen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { String($0).replacingOccurrences(of: "\u{00A0}", with: " ").replacingOccurrences(of: "\r", with: "") }
    }

    /// The footer line: two spaces in, ` · ` between its parts, under the
    /// input box's `›` line (a blank line may sit between them), and at the
    /// bottom of the screen: the shortcuts line may follow it, nothing else.
    private static func footerIndex(_ lines: [String]) -> Int? {
        guard let last = lines.lastIndex(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }) else { return nil }
        // Up from the bottom, past the shortcuts line under the footer (`←
        // for agents · ? for shortcuts`, the same shape) and the end of a
        // thread name that wrapped onto the next line (Codex 0.173), to the
        // line right under the blank one beneath the box. While Codex shows
        // a new effort big in the footer's place (`M A X`), there is none.
        for index in stride(from: last, through: max(1, last - 4), by: -1) {
            let line = lines[index]
            guard line.hasPrefix("  "), !line.hasPrefix("   "), line.contains(" · "), !isShortcutsLine(line),
                  lines[index - 1].trimmingCharacters(in: .whitespaces).isEmpty
            else { continue }
            if boxIndex(lines, above: index) != nil { return index }
        }
        return nil
    }

    /// The key hints under the footer (`← for agents · ? for shortcuts`,
    /// Plan mode at their end while it is on).
    private static func isShortcutsLine(_ line: String) -> Bool {
        line.trimmingCharacters(in: .whitespaces).hasPrefix("←")
    }

    /// The `›` line of the input box, right over the footer.
    /// A box with more lines than this is read as no box: the walk up from
    /// the footer must not reach a message in the conversation.
    private static let boxLines = 14

    private static func boxIndex(_ lines: [String], above footer: Int) -> Int? {
        // Up from the footer: the blank line under the box, then the lines a
        // message of several lines takes (two columns in), to its `›` line.
        for index in stride(from: footer - 1, through: max(0, footer - boxLines), by: -1) {
            let line = lines[index]
            if line.hasPrefix("›") { return numberedRow(line) == nil ? index : nil }
            if !line.isEmpty, !line.hasPrefix("  ") { return nil }
        }
        return nil
    }

    private static func isKeysLine(_ line: String) -> Bool {
        let words = line.trimmingCharacters(in: .whitespaces)
        return words.hasPrefix("enter ") && words.contains("esc")
    }

    /// The line from `column` on; a shorter line reads as empty.
    private static func slice(_ line: String, from column: Int) -> String {
        let characters = Array(line)
        let start = max(0, column)
        guard start < characters.count else { return "" }
        return String(characters[start...])
    }

    /// `› 3. High (current)    Greater reasoning depth` → its parts.
    private static func numberedRow(_ raw: String) -> (number: Int, label: String, detail: String, hasCursor: Bool, isCurrent: Bool, isDefault: Bool)? {
        var line = Substring(raw)
        var hasCursor = false
        if line.hasPrefix("› ") {
            hasCursor = true
            line = line.dropFirst(2)
        } else if line.hasPrefix("  ") {
            line = line.dropFirst(2)
        } else {
            return nil
        }
        let digits = line.prefix { $0.isASCII && $0.isNumber }
        guard !digits.isEmpty, let number = Int(digits), line.dropFirst(digits.count).hasPrefix(". ") else { return nil }
        let rest = String(line.dropFirst(digits.count + 2))
        // The label ends where two spaces start the description.
        let parts = rest.components(separatedBy: "  ")
        var label = parts[0].trimmingCharacters(in: .whitespaces)
        let detail = parts.dropFirst().joined(separator: "  ").trimmingCharacters(in: .whitespaces)
        var isCurrent = false
        var isDefault = false
        for (mark, flag) in [(" (current)", 0), (" (default)", 1)] where label.hasSuffix(mark) {
            label = String(label.dropLast(mark.count))
            if flag == 0 { isCurrent = true } else { isDefault = true }
        }
        // Both marks: "Medium (default) (current)" in either order.
        for (mark, flag) in [(" (current)", 0), (" (default)", 1)] where label.hasSuffix(mark) {
            label = String(label.dropLast(mark.count))
            if flag == 0 { isCurrent = true } else { isDefault = true }
        }
        guard !label.isEmpty else { return nil }
        return (number, label, detail, hasCursor, isCurrent, isDefault)
    }
}
