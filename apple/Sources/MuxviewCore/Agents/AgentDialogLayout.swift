import Foundation

/// A Claude Code dialog sorted into what a native card draws: a title, the
/// code or diff it asks about, its question, its choices and its key hints.
/// It is read from the same screen as the terminal card, and every line of
/// the dialog lands in one part, so the card shows all the terminal does.
/// A dialog that doesn't sort cleanly (no numbered choices, say) has no
/// layout and keeps the terminal card.
public struct AgentDialogLayout: Equatable, Sendable {
    public struct Choice: Equatable, Sendable {
        /// The digit that picks it; nil for an entry without one (a
        /// multi-select question's "Next"), which the arrows reach.
        public var key: String?
        public var label: String
        /// What follows " · " in its line ("auto mode handles these prompts for you").
        public var note: String?
        /// The key its line names last: "shift+tab" for "(shift+tab)".
        public var hint: String?
        /// The lines under it: an option's description.
        public var detail: String?
        /// The terminal's marker (❯) is on it: Enter picks it.
        public var marked: Bool
        /// A multi-select box: false for `[ ]`, true for `[✔]`; nil without one.
        public var checked: Bool?
        /// A rule sets it apart from the choices above ("Chat about this").
        public var setApart: Bool
        /// Its place in the list, entries without a digit included.
        public var position: Int

        public init(key: String?, label: String, note: String? = nil, hint: String? = nil, detail: String? = nil,
                    marked: Bool = false, checked: Bool? = nil, setApart: Bool = false, position: Int) {
            self.key = key
            self.label = label
            self.note = note
            self.hint = hint
            self.detail = detail
            self.marked = marked
            self.checked = checked
            self.setApart = setApart
            self.position = position
        }
    }

    public enum CodeLine: Equatable, Sendable {
        case plain(String)
        case added(String)
        case removed(String)

        public var text: String {
            switch self {
            case .plain(let text), .added(let text), .removed(let text): return text
            }
        }
    }

    public enum Part: Equatable, Sendable {
        /// AskUserQuestion's tabs: "☐ Cache size", "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →".
        case tabs(String)
        /// "Edit file"; the note is what the line puts at its far end.
        case title(String, note: String?)
        /// Words, wrapped lines joined again.
        case text(String)
        /// Lines as the terminal shows them: a diff, a command.
        case code([CodeLine])
        /// What the choices answer, right above them.
        case question(String)
    }

    public var parts: [Part]
    public var choices: [Choice]
    public var footer: String?

    public init(parts: [Part], choices: [Choice], footer: String?) {
        self.parts = parts
        self.choices = choices
        self.footer = footer
    }

    /// The keys a choice's button sends: its digit, or the arrows from the
    /// marked choice to it and Enter, as at the desk.
    public func keys(for choice: Choice) -> [String] {
        if let key = choice.key { return [key] }
        guard let marked = choices.first(where: \.marked) else { return [] }
        let steps = choice.position - marked.position
        return Array(repeating: steps > 0 ? "down" : "up", count: abs(steps)) + ["enter"]
    }

    // MARK: - Reading Claude Code's screen

    /// The layout of the dialog on a blocked Claude Code's screen; nil when
    /// it doesn't sort cleanly.
    public static func claude(screen: String) -> AgentDialogLayout? {
        let region = AgentScreenText.dialogRegion(fromScreen: screen)
        return claude(lines: region.lines, width: AgentScreenText.ruleWidth(ofScreen: screen), topShown: region.afterRule)
    }

    /// `topShown`: the dialog starts under its rule, so its title is on the
    /// screen; without it, the top scrolled off.
    static func claude(lines raw: [String], width: Int?, topShown: Bool) -> AgentDialogLayout? {
        // A rule inside the list ("Chat about this" sits under one) sets a
        // choice apart, as a blank line does.
        let lines = raw.map { AgentScreenText.isRuleLine($0) ? "" : $0 }
        let starts = lines.indices.compactMap { index in choiceStart(lines[index]).map { (index, $0) } }
        guard let first = starts.first, first.1.number == 1 else { return nil }
        for (offset, start) in starts.enumerated() where start.1.number != offset + 1 { return nil }
        guard starts.filter({ $0.1.marked }).count <= 1 else { return nil }

        // The choices, each with the lines under it.
        var choices: [Choice] = []
        var current: (start: ChoiceStart, lines: [String], fullLabel: Bool)?
        var apart = false
        var end = lines.count
        func close() {
            guard let open = current else { return }
            choices.append(makeChoice(open.start, continuation: open.lines, width: width,
                                      setApart: open.start.apart, position: choices.count))
            current = nil
        }
        var index = first.0
        scan: while index < lines.count {
            let line = lines[index]
            if var start = choiceStart(line) {
                close()
                start.apart = apart
                apart = false
                current = (start, [], false)
            } else if line.trimmingCharacters(in: .whitespaces).isEmpty || AgentScreenText.isSeparatorLine(line) {
                // A gap: the list goes on only if a choice comes next.
                let next = lines[(index + 1)...].firstIndex { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
                guard let next, choiceStart(lines[next]) != nil else { end = index; break scan }
                apart = true
            } else if let open = current {
                let indent = indentation(line)
                if indent >= open.start.labelColumn {
                    current?.lines.append(line)
                } else if open.start.checked != nil, indent > open.start.indent {
                    // A multi-select list's "Next": under the boxes, not under a label.
                    close()
                    var label = line.trimmingCharacters(in: .whitespaces)
                    let marked = label.hasPrefix("❯")
                    if marked { label = label.dropFirst().trimmingCharacters(in: .whitespaces) }
                    current = (ChoiceStart(number: nil, marked: marked, indent: indent,
                                           labelColumn: indent + 1, label: label, checked: nil, apart: apart),
                               [], false)
                    apart = false
                } else {
                    end = index
                    break scan
                }
            }
            index += 1
        }
        close()
        guard !choices.isEmpty else { return nil }

        let footerLines = lines[end...].map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !AgentScreenText.isSeparatorLine($0) }
        let footer = footerLines.isEmpty ? nil : join(footerLines, width: width, prose: false)

        let parts = headParts(Array(lines[..<first.0]), width: width, topShown: topShown)
        return AgentDialogLayout(parts: parts, choices: choices, footer: footer)
    }

    // MARK: - The head: title, code, question

    private static func headParts(_ head: [String], width: Int?, topShown: Bool) -> [Part] {
        var lines = head
        while let last = lines.last, last.trimmingCharacters(in: .whitespaces).isEmpty { lines.removeLast() }
        while let firstLine = lines.first, firstLine.trimmingCharacters(in: .whitespaces).isEmpty { lines.removeFirst() }
        var parts: [Part] = []
        if let firstLine = lines.first, isTabs(firstLine) {
            parts.append(.tabs(firstLine.trimmingCharacters(in: .whitespaces)))
            lines.removeFirst()
        }
        let dashed = lines.indices.filter { isDashed(lines[$0]) }
        var before: [String] = []
        var code: [String] = []
        var after: [String]
        if let open = dashed.first, let shut = dashed.last, open != shut {
            // Claude Code puts what it asks about between two dashed lines.
            before = Array(lines[..<open])
            code = lines[(open + 1)..<shut].map { isDashed($0) ? "" : $0 }
            after = Array(lines[(shut + 1)...])
        } else {
            // Older versions draw one dashed line under it, or none; their
            // code is the run of numbered (diff) or gutter (│) lines. With
            // one dashed line whose top scrolled off, all above it is code.
            let upper = dashed.first.map { Array(lines[..<$0]) } ?? lines
            let lower = dashed.first.map { Array(lines[($0 + 1)...]) } ?? []
            // With the top scrolled off, only a gutter tells code from the
            // words under it: a command's line may well start with a digit.
            let topKnown = topShown || dashed.isEmpty
            let first: Int?
            let last: Int?
            if topKnown {
                first = upper.firstIndex { isCodeLine($0) }
                last = upper.lastIndex { isCodeLine($0) }
            } else {
                first = upper.firstIndex { !isBlank($0) }
                last = upper.lastIndex { isGutterLine($0) }
            }
            if let first, let last, first <= last, !(dashed.isEmpty && upper[(last + 1)...].allSatisfy(isBlank)) {
                before = Array(upper[..<first])
                code = Array(upper[first...last])
                // The dashed line ends a block, as a blank line does.
                after = Array(upper[(last + 1)...]) + (dashed.isEmpty ? [] : [""]) + lower
            } else if !dashed.isEmpty {
                code = upper
                after = lower
            } else {
                // A gutter right above the choices marks the question, not code.
                after = lines
            }
        }

        // Above the code: the title, then lines that say what it is.
        let titleBlock = blocks(before).map(ungutter)
        for (number, block) in titleBlock.enumerated() {
            if number == 0, let titleLine = block.first {
                parts.append(title(titleLine))
                if block.count > 1 { parts.append(.text(join(Array(block.dropFirst()), width: width, prose: true))) }
            } else {
                parts.append(.text(join(block, width: width, prose: true)))
            }
        }
        let trimmedCode = ungutter(trimBlank(code))
        if !trimmedCode.isEmpty { parts.append(.code(codeLines(trimmedCode))) }

        // Below it: words, and the question right above the choices.
        var rest = blocks(after).map(ungutter)
        let question = rest.popLast()
        if dashed.isEmpty, before.isEmpty, rest.count >= 1, let lone = rest.first,
           lone.count == 1, isHeading(lone[0]) {
            // "Review your answers", "Accessing workspace:": a heading over the rest.
            parts.append(title(lone[0]))
            rest.removeFirst()
        }
        for block in rest { parts.append(.text(join(block, width: width, prose: true))) }
        if let question {
            if question.contains(where: isListLine) {
                // A list ("● Which platforms…? → Android") keeps its lines.
                parts.append(.text(question.map { $0.trimmingCharacters(in: .whitespaces) }.joined(separator: "\n")))
            } else {
                parts.append(.question(join(question, width: width, prose: true)))
            }
        }
        return parts
    }

    // MARK: - Choices

    private struct ChoiceStart {
        var number: Int?
        var marked: Bool
        /// Where the line's marker or digit stands.
        var indent: Int
        /// Where its label starts: lines indented this far belong to it.
        var labelColumn: Int
        var label: String
        var checked: Bool?
        var apart: Bool
    }

    /// `❯ 1. Yes`, `  2. [✔] Android`.
    private static func choiceStart(_ line: String) -> ChoiceStart? {
        let characters = Array(line)
        var index = 0
        while index < characters.count, characters[index] == " " { index += 1 }
        let indent = index
        var marked = false
        if index < characters.count, characters[index] == "❯" {
            marked = true
            index += 1
            while index < characters.count, characters[index] == " " { index += 1 }
        }
        let digitsStart = index
        while index < characters.count, characters[index].isASCII, characters[index].isNumber { index += 1 }
        guard index > digitsStart, index - digitsStart <= 2,
              index + 1 < characters.count, characters[index] == ".", characters[index + 1] == " ",
              let number = Int(String(characters[digitsStart..<index]))
        else { return nil }
        index += 2
        var label = String(characters[index...])
        var checked: Bool?
        for (box, value) in [("[ ] ", false), ("[✔] ", true), ("[✓] ", true), ("[x] ", true), ("[X] ", true)]
        where label.hasPrefix(box) {
            checked = value
            label.removeFirst(box.count)
            index += box.count
            break
        }
        return ChoiceStart(number: number, marked: marked, indent: indent, labelColumn: index,
                           label: label, checked: checked, apart: false)
    }

    private static func makeChoice(_ start: ChoiceStart, continuation: [String], width: Int?,
                                   setApart: Bool, position: Int) -> Choice {
        // A label the terminal wrapped goes on under itself; anything after
        // that is the option's description.
        var labelLines = [start.label]
        var lastFull = isFull(String(repeating: " ", count: start.labelColumn) + start.label,
                              next: continuation.first, width: width)
        var detailLines: [String] = []
        for (offset, line) in continuation.enumerated() {
            if detailLines.isEmpty, lastFull {
                labelLines.append(line.trimmingCharacters(in: .whitespaces))
                let next = offset + 1 < continuation.count ? continuation[offset + 1] : nil
                lastFull = isFull(line, next: next, width: width)
            } else {
                detailLines.append(line)
            }
        }
        var label = labelLines.joined(separator: " ")
        var hint: String?
        if let match = label.range(of: #" \(((?:shift|ctrl|alt|option|cmd|meta)\+[a-z0-9]+|esc|tab|enter|space)\)$"#,
                                   options: .regularExpression) {
            hint = String(label[match].dropFirst(2).dropLast())
            label.removeSubrange(match)
        }
        var note: String?
        if let dot = label.range(of: " · ") {
            note = String(label[dot.upperBound...])
            label = String(label[..<dot.lowerBound])
        }
        let detail = detailLines.isEmpty ? nil : join(detailLines, width: width, prose: true)
        return Choice(key: start.number.map(String.init), label: label, note: note, hint: hint, detail: detail,
                      marked: start.marked, checked: start.checked, setApart: setApart, position: position)
    }

    // MARK: - Lines

    private static func title(_ line: String) -> Part {
        // Claude Code puts a hint at the far end of some titles
        // ("Fetch · from the web-fetch agent      ctrl+x r to report unwanted prompt").
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if let gap = trimmed.range(of: #" {3,}"#, options: .regularExpression) {
            return .title(String(trimmed[..<gap.lowerBound]), note: String(trimmed[gap.upperBound...]))
        }
        return .title(trimmed, note: nil)
    }

    private static func codeLines(_ lines: [String]) -> [CodeLine] {
        let indent = lines.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.map(indentation).min() ?? 0
        return lines.map { line in
            let text = line.count >= indent ? String(line.dropFirst(indent)) : line.trimmingCharacters(in: .whitespaces)
            // A diff line: its number, then - or +.
            if line.range(of: #"^\s*\d+ -"#, options: .regularExpression) != nil { return .removed(text) }
            if line.range(of: #"^\s*\d+ \+"#, options: .regularExpression) != nil { return .added(text) }
            return .plain(text)
        }
    }

    /// Lines joined again where the terminal wrapped them. Prose joins every
    /// line of a block except one that starts a list item; a key hint line
    /// joins only lines the terminal filled.
    private static func join(_ lines: [String], width: Int?, prose: Bool) -> String {
        var out = ""
        for (index, raw) in lines.enumerated() {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard index > 0 else { out = line; continue }
            let wrapped = prose ? !isListLine(raw) : isFull(lines[index - 1], next: raw, width: width)
            out += (wrapped ? " " : "\n") + line
        }
        return out
    }

    /// Whether the terminal moved to a new line because this one was full:
    /// the next line's first word would not have fitted.
    private static func isFull(_ line: String, next: String?, width: Int?) -> Bool {
        guard let width, let next else { return false }
        let word = next.trimmingCharacters(in: .whitespaces).prefix { !$0.isWhitespace }
        guard !word.isEmpty else { return false }
        return line.count + 1 + word.count > width
    }

    private static func blocks(_ lines: [String]) -> [[String]] {
        var out: [[String]] = []
        var block: [String] = []
        for line in lines {
            if line.trimmingCharacters(in: .whitespaces).isEmpty {
                if !block.isEmpty { out.append(block) }
                block = []
            } else {
                block.append(line)
            }
        }
        if !block.isEmpty { out.append(block) }
        return out
    }

    private static func trimBlank(_ lines: [String]) -> [String] {
        var out = lines
        while let last = out.last, last.trimmingCharacters(in: .whitespaces).isEmpty { out.removeLast() }
        while let first = out.first, first.trimmingCharacters(in: .whitespaces).isEmpty { out.removeFirst() }
        return out
    }

    private static func indentation(_ line: String) -> Int { line.prefix { $0 == " " }.count }

    private static func isBlank(_ line: String) -> Bool { line.trimmingCharacters(in: .whitespaces).isEmpty }

    /// A line of what a dialog asks about, as older versions draw it: a
    /// diff's numbered line (`  12 -  let …`, `  1 hi`) or a gutter line (`│ …`).
    private static func isCodeLine(_ line: String) -> Bool {
        line.range(of: #"^\s*(\d+( |$)|│)"#, options: .regularExpression) != nil
    }

    private static func isGutterLine(_ line: String) -> Bool {
        line.trimmingCharacters(in: .whitespaces).hasPrefix("│")
    }

    /// The lines without the gutter (`│ `) the terminal draws down their
    /// left side, when every line has it; the native card draws a block instead.
    private static func ungutter(_ lines: [String]) -> [String] {
        let filled = lines.filter { !isBlank($0) }
        guard !filled.isEmpty, filled.allSatisfy({ $0.trimmingCharacters(in: .whitespaces).hasPrefix("│") }) else { return lines }
        return lines.map { line in
            guard let bar = line.firstIndex(of: "│") else { return line }
            var rest = line[line.index(after: bar)...]
            if rest.first == " " { rest = rest.dropFirst() }
            return String(line[..<bar]) + rest
        }
    }

    private static func isDashed(_ line: String) -> Bool {
        AgentScreenText.isSeparatorLine(line) && !AgentScreenText.isRuleLine(line)
    }

    private static func isTabs(_ line: String) -> Bool {
        line.contains("☐") || line.contains("☒") || line.contains("✔ Submit")
    }

    private static func isListLine(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        return ["●", "•", "→", "⚠", "- ", "* ", "↳"].contains { trimmed.hasPrefix($0) }
    }

    /// A short line that heads what follows: "Review your answers".
    private static func isHeading(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        let words = trimmed.split(separator: " ")
        guard !words.isEmpty, words.count <= 6, let last = trimmed.last else { return false }
        return !".?!".contains(last)
    }
}

/// A blocked agent's dialog: its text as the terminal card shows it, and
/// its native layout when it has one.
public struct AgentDialogRead: Sendable {
    public let text: String
    public let layout: AgentDialogLayout?

    public init(text: String, layout: AgentDialogLayout?) {
        self.text = text
        self.layout = layout
    }
}
