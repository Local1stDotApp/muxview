import Foundation

/// Grok Build's own screens (1.0.92), as `herdr agent read --source visible`
/// prints them.
///
/// The input box is a rounded frame over a line of key hints, with the model
/// and the permission mode set into its bottom edge:
///
///     ╭──────────────────────────────╮
///     │ ❯ what was typed             │
///     ╰──── Grok 4.7 (high) · always-approve ─╯
///     Shift+Tab:mode  │  Ctrl+x:shortcuts
///
/// While Grok works, a line over the box shows what it does, with a braille
/// spinner and a `[stop]` chip at its end. A permission request or a
/// question replaces the box with a list of choices in a `┃` gutter, each
/// with the key that picks it (`2 (●) Yes, proceed`). The first run in a
/// folder asks whether to trust it (`Yes, proceed  y`), which Herdr reads as
/// idle: a message typed then would answer it, and one starting with `n`
/// would quit Grok.
public enum GrokScreens {
    /// The box, from a screen read with `--format ansi`; nil when it is not
    /// on screen (a dialog replaced it).
    public static func inputBox(ansiScreen: String) -> ClaudeInputBox? {
        let rows = ansiScreen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { StyledLine(String($0)) }
        let lines = rows.map { String($0.plain) }
        guard dialog(lines: lines) == nil, let (top, bottom) = box(lines) else { return nil }
        let inside = rows[(top + 1)..<bottom]
        guard let first = inside.first, let mark = first.plain.firstIndex(of: "❯") else { return nil }
        var start = mark + 1
        if start < first.plain.count, first.plain[start] == " " { start += 1 }
        var texts: [String] = []
        for row in inside {
            var characters = row.plain
            guard let open = characters.firstIndex(of: "│") else { return nil }
            if let close = characters.lastIndex(of: "│"), close > open { characters = Array(characters[..<close]) }
            let from = max(open + 1, start)
            let text = from < characters.count ? String(characters[from...]) : ""
            texts.append(trimmingTrailing(text))
        }
        while let last = texts.last, last.trimmingCharacters(in: .whitespaces).isEmpty { texts.removeLast() }
        if texts.isEmpty || (texts.count == 1 && first.isFaintOnly(from: start)) {
            return ClaudeInputBox(text: "", lines: 1)
        }
        return ClaudeInputBox(text: texts.joined(separator: "\n"), lines: texts.count)
    }

    /// The line over the box while Grok works, without its spinner and its
    /// chips: "Waiting for response… 2.5s", then the turn's time and tokens
    /// ("2.5s ⇣1.33k"). A question or a permission request shows `◆` in the
    /// spinner's place. Nil when none shows.
    public static func activity(screen: String) -> ClaudeScreens.Activity? {
        let lines = plainLines(screen)
        // Over the box, or over the choices that replaced it.
        let end = box(lines)?.top ?? lines.firstIndex(where: isGutter) ?? lines.count
        for line in lines[max(0, end - 12)..<end].reversed() {
            var trimmed = line.trimmingCharacters(in: .whitespaces)
            guard let mark = trimmed.unicodeScalars.first, isSpinner(mark) || mark == "◆",
                  trimmed.hasSuffix("[stop]")
            else { continue }
            trimmed = String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces)
            // The chips at the end: `[↓]`, `[stop]`.
            while trimmed.hasSuffix("]"), let open = trimmed.lastIndex(of: "[") {
                trimmed = String(trimmed[..<open]).trimmingCharacters(in: .whitespaces)
            }
            let parts = trimmed.components(separatedBy: "   ").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard let verb = parts.first else { continue }
            var activity = ClaudeScreens.Activity(verb: verb, elapsed: nil, details: [], notes: [])
            let rest = parts.dropFirst().joined(separator: " ")
            activity.trailing = rest.isEmpty ? nil : rest
            return activity
        }
        return nil
    }

    /// What Grok shows with its box besides what was typed: the model and
    /// the mode on the box's edge, and the key hints under it. Nil when the
    /// box is not on screen.
    public static func statusLines(screen: String) -> [String]? {
        let lines = plainLines(screen)
        guard dialog(lines: lines) == nil, let (_, bottom) = box(lines) else { return nil }
        var shown: [String] = []
        let edge = lines[bottom].trimmingCharacters(in: CharacterSet(charactersIn: " ╰╯─"))
        if !edge.isEmpty { shown.append(edge) }
        shown += lines[(bottom + 1)...].map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return shown
    }

    /// What the box's bottom edge says the session runs: "Grok 4.7 (high) ·
    /// always-approve". `mode` by `--permission-mode`'s names: Grok's
    /// Normal (no mode on the edge) is `default`, Auto-review `auto`,
    /// Always-Approve `bypassPermissions`.
    public struct Look: Equatable, Sendable {
        public let model: String
        public let effort: String?
        public let mode: String
    }

    /// The edge's model, effort and mode; nil when the box is not on screen.
    public static func look(screen: String) -> Look? {
        let lines = plainLines(screen)
        guard dialog(lines: lines) == nil, let (_, bottom) = box(lines) else { return nil }
        let edge = lines[bottom].trimmingCharacters(in: CharacterSet(charactersIn: " ╰╯─"))
        let parts = edge.components(separatedBy: " · ")
        guard let first = parts.first, !first.isEmpty else { return nil }
        var model = first
        var effort: String?
        if first.hasSuffix(")"), let open = first.lastIndex(of: "(") {
            model = String(first[..<open]).trimmingCharacters(in: .whitespaces)
            effort = String(first[first.index(after: open)..<first.index(before: first.endIndex)]).lowercased()
        }
        let shown = parts.dropFirst().joined(separator: " · ").lowercased()
        return Look(model: model, effort: effort, mode: mode(shown))
    }

    /// A mode as the edge names it, by `--permission-mode`'s names.
    static func mode(_ shown: String) -> String {
        switch shown {
        case "": return "default"
        case "always-approve": return AgentStartOptions.bypassMode
        case "auto-review": return "auto"
        case "accept-edits": return "acceptEdits"
        default: return shown
        }
    }

    /// One of Grok's lists over its box, what `/model` and `/effort` open:
    /// its rows between two rules (the first ends in their count), the one
    /// under `❯` the cursor, the current one marked "(current)" or
    /// "(active)". `command` is what the box holds meanwhile ("/model
    /// <model> [window] [effort]", then "/model Grok 4.6" once a model is
    /// picked).
    public struct Picker: Equatable, Sendable {
        public struct Row: Equatable, Sendable {
            public let label: String
            /// The agent's word for the current row: "(current)", "(active)".
            public let mark: String?
            public var isCurrent: Bool { mark != nil }

            public init(label: String, mark: String? = nil) {
                self.label = label
                self.mark = mark
            }
        }
        public let command: String
        public let rows: [Row]
        public let cursor: Int?

        /// What the rows are: context windows ("256k", "500k"), efforts, or
        /// models.
        public var choice: AgentLiveChoice {
            if command.hasPrefix("/effort") { return .effort }
            let parts = command.split(separator: " ")
            guard parts.first == "/model", parts.count > 1, !command.contains("<") else { return .model }
            let windows = rows.allSatisfy { row in
                guard let first = row.label.split(separator: " ").first, first.count > 1 else { return false }
                return "kKmM".contains(first.last!) && first.dropLast().allSatisfy { $0.isNumber || $0 == "." }
            }
            return windows ? .window : .effort
        }
    }

    public static func picker(screen: String) -> Picker? {
        let lines = plainLines(screen)
        guard let (top, _) = box(lines), top >= 2 else { return nil }
        let inside = lines[top + 1].trimmingCharacters(in: .whitespaces)
        guard inside.hasPrefix("│") else { return nil }
        var command = String(inside.dropFirst()).trimmingCharacters(in: .whitespaces)
        if command.hasSuffix("│") { command = String(command.dropLast()).trimmingCharacters(in: .whitespaces) }
        if command.hasPrefix("❯") { command = String(command.dropFirst()).trimmingCharacters(in: .whitespaces) }
        guard command.hasPrefix("/") else { return nil }
        // The closing rule right over the box, the opening one (ending in the count) above the rows.
        guard isRule(lines[top - 1]) else { return nil }
        var start = top - 2
        while start >= 0, !isRule(lines[start]) { start -= 1 }
        guard start >= 0, start < top - 2 else { return nil }
        let rows = Array(lines[(start + 1)..<(top - 1)])
        guard let cursorLine = rows.firstIndex(where: { $0.trimmingCharacters(in: .whitespaces).hasPrefix("❯") }),
              let mark = Array(rows[cursorLine]).firstIndex(of: "❯")
        else { return nil }
        let texts = rows.map { line -> String in
            let characters = Array(line)
            return mark + 2 < characters.count ? trimmingTrailing(String(characters[(mark + 2)...])) : ""
        }
        // The labels are padded to one width, so a row's description starts
        // where the others' do, even after a mark that leaves one space.
        let column = descriptionColumn(texts)
        let parsed = texts.map { text -> Picker.Row in
            var label = text
            if let column, text.count > column, Array(text)[column - 1] == " " {
                label = String(text.prefix(column))
            }
            label = label.trimmingCharacters(in: .whitespaces)
            var found: String?
            for mark in ["(current)", "(active)"] where label.hasSuffix(mark) {
                found = mark
                label = String(label.dropLast(mark.count)).trimmingCharacters(in: .whitespaces)
            }
            return Picker.Row(label: label, mark: found)
        }
        guard !parsed.isEmpty, parsed.allSatisfy({ !$0.label.isEmpty }) else { return nil }
        return Picker(command: command, rows: parsed, cursor: cursorLine)
    }

    /// Where the rows' descriptions start: the first word after a gap of
    /// two spaces or more, the same in every row that has one.
    static func descriptionColumn(_ texts: [String]) -> Int? {
        var columns: [Int: Int] = [:]
        for text in texts {
            let characters = Array(text)
            guard characters.count > 2 else { continue }
            for index in 2..<characters.count where characters[index] != " " && characters[index - 1] == " " && characters[index - 2] == " " {
                columns[index, default: 0] += 1
                break
            }
        }
        return columns.max { $0.value < $1.value || ($0.value == $1.value && $0.key > $1.key) }?.key
    }

    static func isRule(_ line: String) -> Bool {
        let marks = line.filter { $0 != " " }
        guard marks.count >= 20 else { return false }
        // The opening rule ends in the count of rows: "────4─".
        return marks.allSatisfy { $0 == "─" || $0.isNumber } && marks.first == "─"
    }

    /// The question Grok waits at, as its terminal draws it: the trust
    /// question of a first run in a folder, or the choices in their gutter,
    /// with the key hints under them. Nil when none is up.
    public static func dialog(screen: String) -> String? {
        dialog(lines: plainLines(screen))
    }

    static func dialog(lines: [String]) -> String? {
        if let ask = lines.lastIndex(where: { $0.contains(trustQuestion) }) {
            var end = ask
            for index in ask..<lines.count where !lines[index].trimmingCharacters(in: .whitespaces).isEmpty {
                end = index
                if trustKey(lines[index]) == "n" { break }
            }
            // Centred on the screen; the lines keep their own spacing.
            return tidy(lines[ask...end].map { $0.trimmingCharacters(in: .whitespaces) })
        }
        guard let last = lines.lastIndex(where: isGutter) else { return nil }
        var first = last
        while first > 0, isGutter(lines[first - 1]) { first -= 1 }
        var block = lines[first...last].map { line -> String in
            var text = line.trimmingCharacters(in: .whitespaces)
            text.removeFirst()
            return text.hasPrefix("  ") ? String(text.dropFirst(2)) : text.trimmingCharacters(in: .whitespaces)
        }
        guard block.contains(where: { choiceKey($0) != nil }) else { return nil }
        // The key hints under the choices ("2/4:select  │  Tab:next option").
        if let hints = lines[(last + 1)...].first(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }),
           hints.contains(":select") || hints.contains(":dismiss") || hints.contains(":cancel") {
            block.append("")
            block.append(hints.trimmingCharacters(in: .whitespaces))
        }
        return tidy(block)
    }

    /// The keys that pick a dialog's choices, in its order: the digit or
    /// letter before a choice (`2 (●) Yes, proceed`), or the letter after one
    /// in the trust question (`Yes, proceed  y`).
    public static func choiceKeys(in dialog: String) -> [String] {
        var keys: [String] = []
        let trust = dialog.contains(trustQuestion)
        for line in dialog.split(whereSeparator: \.isNewline).map(String.init) {
            guard let key = trust ? trustKey(line) : choiceKey(line), !keys.contains(key) else { continue }
            keys.append(key)
        }
        return keys
    }

    static let trustQuestion = "Do you trust the contents of this directory?"

    /// `y` in "Yes, proceed                 y".
    static func trustKey(_ line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard let key = trimmed.last, key.isLetter, key.isLowercase,
              trimmed.dropLast().hasSuffix("  ")
        else { return nil }
        return String(key)
    }

    /// `2` in "2 (●) Yes, proceed"; nil for a choice without a key.
    static func choiceKey(_ line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        let words = trimmed.split(separator: " ", maxSplits: 2)
        guard words.count >= 2, words[0].count == 1, let key = words[0].first, key.isNumber || key.isLowercase,
              words[1] == "(●)" || words[1] == "(○)"
        else { return nil }
        return String(key)
    }

    private static func isGutter(_ line: String) -> Bool {
        line.trimmingCharacters(in: .whitespaces).hasPrefix("┃")
    }

    /// The box's top and bottom edges, the last ones on the screen.
    static func box(_ lines: [String]) -> (top: Int, bottom: Int)? {
        guard let bottom = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces).hasPrefix("╰─") }),
              let top = lines[..<bottom].lastIndex(where: { $0.trimmingCharacters(in: .whitespaces).hasPrefix("╭─") }),
              bottom - top > 1,
              lines[(top + 1)..<bottom].allSatisfy({ $0.trimmingCharacters(in: .whitespaces).hasPrefix("│") })
        else { return nil }
        return (top, bottom)
    }

    static func isSpinner(_ scalar: Unicode.Scalar) -> Bool {
        (0x2801...0x28FF).contains(scalar.value)
    }

    private static func tidy(_ lines: [String]) -> String {
        var kept: [String] = []
        for line in lines.map(trimmingTrailing) where !(line.isEmpty && (kept.last?.isEmpty ?? true)) {
            kept.append(line)
        }
        while kept.last?.isEmpty == true { kept.removeLast() }
        return kept.joined(separator: "\n")
    }

    static func plainLines(_ screen: String) -> [String] {
        screen.split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { String(StyledLine(String($0)).plain).replacingOccurrences(of: "\u{00A0}", with: " ") }
    }

    static func trimmingTrailing(_ text: String) -> String {
        var kept = text
        while let last = kept.last, last == " " { kept.removeLast() }
        return kept
    }
}
