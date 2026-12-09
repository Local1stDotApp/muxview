import Foundation

/// Claude Code's own screens for changing a running session, read off its
/// terminal: the permission mode in its footer, the `/model` picker, the
/// `/effort` slider, and the question it may ask before a switch.
///
/// XFiles changes a running session the way a person does at the desk, with
/// Claude Code's own keys: Shift+Tab steps through the permission modes, and
/// the pickers' `s` key applies a model or an effort to this session only.
/// Neither writes a settings file. Enter would save the pick as the default
/// for new sessions, and a digit picks a row the same way; neither is sent.
///
/// Checked against Claude Code 2.1.325 (2026-11-14).
public enum ClaudeScreens {
    // MARK: - Permission mode

    /// The modes Shift+Tab steps through, in its order. Bypass is in the
    /// cycle only when Claude Code started with `--dangerously-skip-permissions`
    /// or `--allow-dangerously-skip-permissions`.
    public static let modeCycle = ["auto", "default", "acceptEdits", "plan", "bypassPermissions"]

    /// The footer's words for each mode. Manual is `default` in settings and
    /// on the command line.
    private static let footerModes: [(words: String, mode: String)] = [
        ("bypass permissions on", "bypassPermissions"),
        ("accept edits on", "acceptEdits"),
        ("plan mode on", "plan"),
        ("auto mode on", "auto"),
        ("manual mode on", "default"),
        ("default mode on", "default"),
        ("don't ask mode on", "dontAsk"),
        ("don’t ask mode on", "dontAsk"),
    ]

    /// The mode the footer names, under the input box. Nil when the screen
    /// has no box (a menu or a dialog is up), or a footer that names none,
    /// which is how versions before 2.1.3xx show Manual.
    public static func permissionMode(screen: String) -> String? {
        let lines = plainLines(screen)
        guard let bottomRule = lines.lastIndex(where: isRule) else { return nil }
        for line in lines[(bottomRule + 1)...] {
            let lowered = line.lowercased()
            if let found = footerModes.first(where: { lowered.contains($0.words) }) { return found.mode }
        }
        return nil
    }

    /// The effort Claude Code shows over its input box (`◉ xhigh · /effort`);
    /// nil when it shows none (automatic effort, or a model without one).
    public static func effortIndicator(screen: String) -> String? {
        let lines = plainLines(screen)
        guard let bottomRule = lines.lastIndex(where: isRule),
              let topRule = lines[..<bottomRule].lastIndex(where: isRule)
        else { return nil }
        // On the line over the box, or the box's own top edge.
        for line in lines[max(0, topRule - 2)...topRule].reversed() {
            guard let marker = line.range(of: " · /effort") else { continue }
            let word = line[..<marker.lowerBound].split(separator: " ").last.map(String.init) ?? ""
            if AgentStartOptions.efforts.contains(word) { return word }
        }
        return nil
    }

    // MARK: - Background work

    /// What Claude Code runs in the background, as its footer and the list
    /// under it show: `· 2 shells ·`, then `⏺ main` and a row per agent
    /// (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`).
    public struct Background: Equatable, Sendable {
        public struct Agent: Equatable, Sendable {
            /// The agent's type, as Claude Code names it (`general-purpose`).
            public let name: String
            /// What it is doing, in its own words; may be empty.
            public let activity: String
            /// How long it has run (`6s`, `33m 25s`).
            public let elapsed: String?
        }

        public let shells: Int
        public let agents: [Agent]

        public var count: Int { shells + agents.count }
        public static let none = Background(shells: 0, agents: [])
    }

    /// Nil when the screen has no input box (a menu or a dialog is up).
    public static func background(screen: String) -> Background? {
        let lines = plainLines(screen)
        guard let bottomRule = lines.lastIndex(where: isRule),
              lines[..<bottomRule].lastIndex(where: isRule) != nil
        else { return nil }
        var shells = 0
        var agents: [Background.Agent] = []
        for line in lines[(bottomRule + 1)...] {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if let count = shellCount(in: trimmed) { shells = count; continue }
            guard let first = trimmed.first, agentMarks.contains(first) else { continue }
            let columns = trimmed.dropFirst().trimmingCharacters(in: .whitespaces)
                .components(separatedBy: "  ").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard let name = columns.first, name != "main" else { continue }
            let stats = columns.count > 2 ? columns.last : (columns.count == 2 && isStats(columns[1]) ? columns[1] : nil)
            let activity = columns.count > 2 ? columns[1] : (stats == nil && columns.count == 2 ? columns[1] : "")
            let elapsed = stats.flatMap { $0.components(separatedBy: " · ").first }.map { $0.trimmingCharacters(in: .whitespaces) }
            agents.append(Background.Agent(name: name, activity: activity, elapsed: elapsed))
        }
        return Background(shells: shells, agents: agents)
    }

    private static let agentMarks: Set<Character> = ["◯", "○", "◉", "●", "◐", "◑", "◒", "◓", "⏺", "✓", "✗"]

    // MARK: - Working line

    /// The line Claude Code draws over its input box while it works, which
    /// its log never holds: `✽ Processing… (25m 7s · ↓ 105.6k tokens ·
    /// thinking with xhigh effort)`, and the lines under it down to the box
    /// (`⎿ Tip: …`, a notice).
    public struct Activity: Equatable, Sendable {
        /// `✽ Processing…`.
        public let verb: String
        /// The time it shows, in seconds; nil when it shows none.
        public let elapsed: Int?
        /// The rest of the parentheses, in its order (`↓ 105.6k tokens`).
        public let details: [String]
        /// The lines under it, trimmed.
        public let notes: [String]
        /// What the terminal draws under the call in progress, over the
        /// working line: a subagent's latest steps ("+12 more tool uses"), a
        /// command's output as it comes. Read off a screen without colours;
        /// one with them gives `steps` instead.
        public var progress: [String] = []
        /// The steps the terminal draws as under way over the working line,
        /// top first, from a screen read with its colours (`activity(ansiScreen:)`).
        public var steps: [Step] = []
        /// Codex's way: "1m 05s" and " • " in the parentheses
        /// (`• Working (1m 05s • esc to interrupt)`), and words after them.
        public var codex = false
        public var trailing: String?

        /// The line as the terminal shows it, `seconds` later than it was read.
        public func line(after seconds: Int = 0) -> String {
            parenthetical(after: seconds).map { verb + " " + $0 } ?? verb
        }

        /// `(25m 9s · ↓ 105.6k tokens)`, `seconds` later than it was read.
        public func parenthetical(after seconds: Int = 0) -> String? {
            let shown = elapsed.map { $0 + max(0, seconds) }
            var parts = shown.map { [codex ? CodexScreens.elapsed($0) : SessionTranscriptScanner.duration(Double($0 * 1000))] } ?? []
            parts += details
            guard !parts.isEmpty else { return trailing }
            return "(" + parts.joined(separator: codex ? " • " : " · ") + ")" + (trailing.map { " · " + $0 } ?? "")
        }
    }

    private static let spinnerMarks: Set<Character> = ["·", "✢", "✳", "✶", "✻", "✽", "*", "∗"]

    /// Nil when the screen shows no working line (or no input box). A side
    /// question's panel takes the box's place, and the working line stays
    /// over it while the turn goes on.
    public static func activity(screen: String) -> Activity? {
        let lines = plainLines(screen)
        guard let found = workingLine(lines) else { return nil }
        let index = found.index
        let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
        guard let ellipsis = trimmed.range(of: "…") else { return nil }
        let verb = String(trimmed[..<ellipsis.upperBound])
        var elapsed: Int?
        var details: [String] = []
        let after = trimmed[ellipsis.upperBound...].trimmingCharacters(in: .whitespaces)
        if after.hasPrefix("("), let close = after.lastIndex(of: ")") {
            let inside = after[after.index(after: after.startIndex)..<close]
            for part in inside.components(separatedBy: " · ").map({ $0.trimmingCharacters(in: .whitespaces) }) where !part.isEmpty {
                if elapsed == nil, details.isEmpty, let seconds = seconds(part) { elapsed = seconds } else { details.append(part) }
            }
        } else if !after.isEmpty {
            details.append(after)
        }
        let notes = lines[(index + 1)..<found.top]
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
        var activity = Activity(verb: verb, elapsed: elapsed, details: details, notes: notes)
        activity.progress = progress(above: index, in: lines)
        return activity
    }

    /// The working line on a screen read with `--format ansi`, with the
    /// steps under way over it, which only the colours tell from calls that
    /// have ended. A screen without colours (herdr-core keeps none) keeps
    /// what the plain reading finds under the nearest call (`progress`).
    public static func activity(ansiScreen: String) -> Activity? {
        guard var activity = activity(screen: ClaudeInputBox.plainText(screen: ansiScreen)) else { return nil }
        if ansiScreen.contains("\u{1B}[") {
            activity.steps = steps(screen: ansiScreen)
            activity.progress = []
        }
        return activity
    }

    /// Where the working line stands, and the top of the input box (or of a
    /// side question's panel) under it.
    private static func workingLine(_ lines: [String]) -> (index: Int, top: Int)? {
        let top: Int
        if let edge = sidePanelEdge(lines) {
            top = edge
        } else if let bottomRule = lines.lastIndex(where: isRule),
                  let topRule = lines[..<bottomRule].lastIndex(where: isRule) {
            top = topRule
        } else {
            return nil
        }
        // Close over the box; the answer's own lines are further up.
        for index in stride(from: top - 1, through: max(0, top - 8), by: -1) {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            guard let mark = trimmed.first, spinnerMarks.contains(mark),
                  let ellipsis = trimmed.range(of: "…"), trimmed.distance(from: trimmed.startIndex, to: ellipsis.lowerBound) < 60
            else { continue }
            return (index, top)
        }
        return nil
    }

    /// The indented lines under the call nearest over the working line
    /// (`● Agent(Check the docs)` then `⎿  Bash(ls)` …); none when the block
    /// over it is not a call.
    private static func progress(above index: Int, in lines: [String]) -> [String] {
        var found: [String] = []
        var at = index - 1
        while at >= 0, lines[at].trimmingCharacters(in: .whitespaces).isEmpty { at -= 1 }
        while at >= 0, found.count < 40 {
            let line = lines[at]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if let mark = trimmed.first, ["●", "⏺"].contains(mark) {
                // The call itself shows in the conversation; only what is under it is new.
                return trimmed.contains("(") && !found.isEmpty ? found.reversed() : []
            }
            guard line.hasPrefix(" "), !trimmed.isEmpty else { return [] }
            found.append(trimmed)
            at -= 1
        }
        return []
    }

    // MARK: - Steps under way

    /// A step Claude Code draws as under way over its working line: what a
    /// call is doing, and the call under it.
    ///
    ///     ● Downloading four screenshots · 6s
    ///       ⎿  $ curl -sO https://example.com/a.png (7s)
    ///          (ctrl+b to run in background)
    ///
    ///     ✽ Processing… (2m 5s · ↓ 9.2k tokens)
    ///
    /// The screen is the only place sure to have it while the call runs:
    /// Claude Code 2.1.333 writes a call to its log when the call ends, with
    /// its result, 2.1.334 writes some calls as they start and others later,
    /// and 2.1.335 wrote a web-fetch agent and a shell command made together
    /// a second or two after both had started. The step stays drawn after
    /// its call has ended, its dot still grey, until words or another step
    /// follow it. As the Feishu bridge reads it (`claude_screens::Step`).
    public struct Step: Equatable, Sendable {
        /// The step's own line, as the terminal words it, its line breaks
        /// undone: "Downloading four screenshots · 6s".
        public let title: String
        /// The lines under it, each as the terminal words it, from its `⎿` on.
        public let under: [String]

        public init(title: String, under: [String]) {
            self.title = title
            self.under = under
        }
    }

    /// The steps under way on a screen read with `--format ansi`, top first:
    /// calls made together run side by side, and Claude Code draws each one
    /// it doesn't fold on a line of its own (a fetch beside a shell command),
    /// each block over the working line behind a dot of its own. Their
    /// colours tell them from the rest. Claude Code draws the dot before a
    /// step under way grey, and blinks it (a grey dot, then grey spaces in
    /// its place); a finished call's dot is green or red, the model's words
    /// have a dot in the text's colour, and a folded run of finished calls
    /// starts with spaces of no colour. Empty when the last thing over the
    /// working line is none of that, or the screen shows no working line.
    /// Every step and every line under one shows, as many as the screen has
    /// room for (the bridge caps them for its card's sake).
    public static func steps(screen: String) -> [Step] {
        let raw = screenLines(screen)
        let lines = plainLines(ClaudeInputBox.plainText(screen: screen))
        guard lines.count == raw.count, let found = workingLine(lines) else { return [] }
        let columns = displayWidth(withoutTrailingSpaces(lines[found.top]))
        var steps: [Step] = []
        var below = found.index
        while let last = lines[..<below].lastIndex(where: { !isBlank($0) }) {
            let end = last + 1
            let start = lines[..<end].lastIndex(where: isBlank).map { $0 + 1 } ?? 0
            below = start
            // A message typed while the turn runs waits between the steps and
            // the working line ("❯ …", "⎿ Queued · ctrl+enter to send now").
            let queued = lines[start].hasPrefix("❯")
                && lines[start..<end].contains { $0.trimmingCharacters(in: .whitespaces).hasPrefix("⎿") && $0.contains("Queued") }
            if queued, steps.isEmpty { continue }
            guard startsUnderWay(raw[start]), let step = blockStep(Array(lines[start..<end]), columns: columns) else { break }
            steps.append(step)
        }
        return steps.reversed()
    }

    /// A step under way, from the block of lines the screen draws it in.
    private static func blockStep(_ block: [String], columns: Int) -> Step? {
        let firstUnder = block.firstIndex { $0.trimmingCharacters(in: .whitespaces).hasPrefix("⎿") } ?? block.count
        let title = rejoined(
            block[..<firstUnder].enumerated().map { pair -> (String, Int) in
                let (n, line) = pair
                // The dot and its space, or the two columns a later line is in.
                let cut = n == 0 ? min(2, line.count) : min(2, line.prefix { $0 == " " }.count)
                return (String(line.dropFirst(cut)), cut)
            },
            columns: columns
        ).joined(separator: " ").trimmingCharacters(in: .whitespaces)
        guard !title.isEmpty else { return nil }
        let under = rejoined(
            block[firstUnder...].map { line -> (String, Int) in
                let indent = line.prefix { $0 == " " }.count
                return (String(line.dropFirst(indent)), indent)
            },
            columns: columns
        )
        .map { line -> String in
            guard line.hasPrefix("⎿") else { return line }
            return "⎿ " + line.dropFirst().trimmingCharacters(in: .whitespaces)
        }
        return Step(title: title, under: under)
    }

    /// A word this long that fills its line to the edge was cut by the
    /// terminal (a path, a URL), not moved to the next line.
    private static let cutWord = 20

    /// Lines the terminal broke put back together: a line runs on into the
    /// next when the next one's first word would not have fit after it. They
    /// join with a space, but for a long word cut at the screen's edge, which
    /// goes on with none. A line that starts a new `⎿` is its own. Each line
    /// comes with the columns left of it.
    private static func rejoined(_ lines: [(String, Int)], columns: Int) -> [String] {
        var out: [String] = []
        var previousWidth = 0
        for (text, indent) in lines {
            let line = withoutTrailingSpaces(text)
            let width = indent + displayWidth(line)
            let wordWidth = line.split(separator: " ", omittingEmptySubsequences: false).first.map { displayWidth($0) } ?? 0
            let ranOn = !out.isEmpty && !line.hasPrefix("⎿") && previousWidth + 1 + wordWidth >= columns
            if ranOn, let last = out.last {
                let cut = previousWidth >= columns
                    && (last.split(separator: " ", omittingEmptySubsequences: false).last.map { displayWidth($0) } ?? 0) >= cutWord
                out[out.count - 1] = last + (cut ? "" : " ") + line
            } else {
                out.append(line)
            }
            previousWidth = width
        }
        return out
    }

    /// Whether a raw screen line starts with the mark of a step under way: a
    /// dot (`●`, or `⏺` where Claude Code runs on macOS), or the spaces a
    /// blinking dot leaves, in grey.
    private static func startsUnderWay(_ raw: String) -> Bool {
        var grey = false
        var scalars = raw.unicodeScalars.makeIterator()
        while let c = scalars.next() {
            guard c == "\u{1B}" else { return grey && (c == "●" || c == "⏺" || c == " ") }
            guard scalars.next() == "[" else { return false }
            var parameters = ""
            var final: Unicode.Scalar?
            while let next = scalars.next() {
                if (0x40...0x7E).contains(next.value) {
                    final = next
                    break
                }
                parameters.unicodeScalars.append(next)
            }
            guard final == "m" else { continue }
            let codes = parameters.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
            var index = 0
            while index < codes.count {
                let rest = codes[index...]
                switch codes[index] {
                case 0, 39, 22:
                    grey = false
                // Dim, or bright black.
                case 2, 90:
                    grey = true
                case 38 where rest.count >= 5 && rest.dropFirst().first == 2:
                    let rgb = Array(rest.dropFirst(2).prefix(3))
                    // Neither the text's own white or black.
                    grey = rgb[0] == rgb[1] && rgb[1] == rgb[2] && (40...215).contains(rgb[0])
                    index += 4
                case 38 where rest.count >= 3 && rest.dropFirst().first == 5:
                    let n = rest.dropFirst(2).first ?? 0
                    grey = n == 8 || (236...251).contains(n)
                    index += 2
                case 30...37, 91...97:
                    grey = false
                default:
                    break
                }
                index += 1
            }
        }
        return false
    }

    /// The steps whose call the log does not hold with its result yet. Claude
    /// Code keeps a call that has come back drawn as a step, its dot still
    /// grey, until words or another step follow it, and the clients show it
    /// there as long as the terminal does; this is for a reader that wants only
    /// what still runs. A step the log holds without its result is still under
    /// way and stays, with what the screen draws under it. Unsure, a step
    /// stays: a repeat sooner than a loss. As the Feishu bridge's
    /// `is_last_call` and `is_logged_fetch`.
    public static func unlogged(_ steps: [Step], beside transcript: SessionTranscript?) -> [Step] {
        guard let transcript, !steps.isEmpty else { return steps }
        let lastUser = transcript.entries.lastIndex { $0.kind == .user }
        let turn = Array(transcript.entries[(lastUser.map { $0 + 1 } ?? 0)...])
        return steps.filter { step in
            let calls = loggedCalls(of: step, in: turn)
            return calls.isEmpty || calls.contains { $0.call.map(transcript.openCalls.contains) ?? true }
        }
    }

    /// The calls in the turn's log a step stands for. A fetch is found by
    /// its address ("Fetch(https://…)"). Any other step is the turn's last
    /// call that is no fetch, when the turn ends in a call or its result
    /// (a thought or a note after the call is printed after it on the
    /// screen too, so a step under those is a later one) and the step shows
    /// the start or the end of what that call was given.
    static func loggedCalls(of step: Step, in turn: [SessionTranscript.Entry]) -> [SessionTranscript.Entry] {
        let fetch = SessionTranscriptScanner.webFetchName
        let shown = squeezed(step.title)
        if shown.hasPrefix(fetch + "(") {
            let address = shown.dropFirst(fetch.count + 1)
            return turn.filter { entry in
                guard case .tool(let name) = entry.kind, name == fetch else { return false }
                let url = squeezed(titleInput(name: name, text: entry.text))
                return !url.isEmpty && address.hasPrefix(url + ")")
            }
        }
        let endsInCall: Bool
        switch turn.last?.kind {
        case .tool, .toolResult: endsInCall = true
        default: endsInCall = false
        }
        guard endsInCall,
              let call = turn.last(where: { if case .tool(let name) = $0.kind { return name != fetch } else { return false } }),
              case .tool(let name) = call.kind
        else { return [] }
        let given = Array(squeezed(titleInput(name: name, text: call.text)))
        guard !given.isEmpty else { return [] }
        let seen = Array(squeezed(step.title + " " + step.under.joined(separator: " ")))
        return showsGiven(seen: seen, given: given) ? [call] : []
    }

    /// Whether a step shows the call that was `given` (both squeezed): its
    /// first or last 24 characters are there, and from them the screen goes on
    /// as the call does until the call's input ends, the screen cuts it short
    /// (`…`), the step ends, or the screen closes what it shows of it (`)`,
    /// ` · `). Calls often start alike, as with a `cd` into the same folder,
    /// and Claude Code writes a call to the log only once it has ended: a step
    /// that only starts like the log's last call is a later one still running.
    private static func showsGiven(seen: [Character], given: [Character]) -> Bool {
        let head = Array(given.prefix(24))
        let footStart = given.count - min(given.count, 24)
        let foot = Array(given[footStart...])
        func starts(of needle: [Character]) -> [Int] {
            guard needle.count <= seen.count else { return [] }
            return (0...(seen.count - needle.count)).filter { Array(seen[$0..<($0 + needle.count)]) == needle }
        }
        for start in starts(of: head) {
            var agree = 0
            while start + agree < seen.count, agree < given.count, seen[start + agree] == given[agree] { agree += 1 }
            if agree == given.count || start + agree == seen.count || "…)·".contains(seen[start + agree]) { return true }
        }
        for start in starts(of: foot) {
            var agree = 0
            while agree < start, agree < footStart, seen[start - agree - 1] == given[footStart - agree - 1] { agree += 1 }
            if agree == footStart || agree == start || "…($".contains(seen[start - agree - 1]) { return true }
        }
        return false
    }

    /// What a call's line shows of its input: an agent's or a fetch's first
    /// line (its description, its address), any other call's whole input.
    private static func titleInput(name: String, text: String) -> String {
        ["WebFetch", "Agent", "Task", SessionTranscriptScanner.webFetchName].contains(name)
            ? String(text.prefix { !$0.isNewline })
            : text
    }

    private static func squeezed(_ text: String) -> String {
        text.filter { !$0.isWhitespace }
    }

    private static func withoutTrailingSpaces(_ line: String) -> String {
        var kept = Substring(line)
        while kept.last == " " { kept = kept.dropLast() }
        return String(kept)
    }

    /// The screen's lines as read, styling and all.
    private static func screenLines(_ screen: String) -> [String] {
        screen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map(String.init)
    }

    /// What Claude Code shows around its input box besides the box: the
    /// notices over it on the right ("Update available · …", the effort),
    /// and everything under it (a status line, the footer, the agents in
    /// the background). Nil when the box is not on screen.
    public static func statusLines(screen: String) -> [String]? {
        let lines = plainLines(screen)
        guard let bottomRule = lines.lastIndex(where: isRule),
              let topRule = lines[..<bottomRule].lastIndex(where: isRule)
        else { return nil }
        var over: [String] = []
        var at = topRule - 1
        while at >= 0 {
            let line = lines[at]
            let indent = line.prefix { $0 == " " }.count
            guard indent >= 20, !line.trimmingCharacters(in: .whitespaces).isEmpty else { break }
            over.insert(line.trimmingCharacters(in: .whitespaces), at: 0)
            at -= 1
        }
        let under = lines[(bottomRule + 1)...].map { line -> String in
            var kept = line
            while kept.last == " " { kept.removeLast() }
            return kept
        }.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        return over + under
    }

    /// `25m 7s`, `1h 2m 5s`, `45s` → seconds; nil for anything else.
    static func seconds(_ text: String) -> Int? {
        let units: [Character: Int] = ["d": 86_400, "h": 3600, "m": 60, "s": 1]
        var total = 0
        let words = text.split(separator: " ")
        guard !words.isEmpty else { return nil }
        for word in words {
            guard let unit = word.last, let scale = units[unit], let value = Int(word.dropLast()) else { return nil }
            total += value * scale
        }
        return total
    }

    /// `· 2 shells ·` or `1 active shell` in the footer.
    private static func shellCount(in line: String) -> Int? {
        for part in line.components(separatedBy: "·") {
            let words = part.trimmingCharacters(in: .whitespaces).split(separator: " ")
            guard words.count >= 2, let number = Int(words[0]) else { continue }
            let noun = words.count >= 3 && words[1] == "active" ? words[2] : words[1]
            if noun == "shell" || noun == "shells" { return number }
        }
        return nil
    }

    /// `6s · ↓ 31.2k tokens`: how long, and how much.
    private static func isStats(_ text: String) -> Bool {
        text.contains("tokens") || text.range(of: #"^\d+[hms]"#, options: .regularExpression) != nil
    }

    // MARK: - Model picker

    /// The `/model` picker: "Select model", numbered rows, a `❯` on the row
    /// the cursor is on, a `✔` on the session's model.
    public struct ModelPicker: Equatable, Sendable {
        public struct Row: Equatable, Sendable {
            public let number: Int
            /// The name column ("Opus 5.5", "Default (recommended)").
            public let label: String
            public let isCurrent: Bool
        }

        public let rows: [Row]
        /// Index into `rows`; nil when the cursor is elsewhere ("More models").
        public let cursor: Int?
        /// The footer offers "s to use this session only".
        public let offersSessionOnly: Bool
        /// The effort the row under the cursor would run at
        /// (`◐ Medium effort (default) ←/→ to adjust`); nil for automatic.
        public let effort: String?

        /// The row for a `--model` alias (`opus`, `sonnet`…): the one whose
        /// name starts with the family, not "Default", which names its model
        /// only in the description.
        public func index(ofModel alias: String) -> Int? {
            let family = alias.lowercased()
            return rows.firstIndex { $0.label.lowercased().hasPrefix(family) }
        }
    }

    public static func modelPicker(screen: String) -> ModelPicker? {
        let lines = plainLines(screen)
        guard let title = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "Select model" }) else { return nil }
        var rows: [ModelPicker.Row] = []
        var cursor: Int?
        var sessionOnly = false
        var effort: String?
        for line in lines[(title + 1)...] {
            if line.contains("this session only") { sessionOnly = true }
            if let marker = line.range(of: " effort") , line.contains("←/→") {
                let word = line[..<marker.lowerBound].split(separator: " ").last.map { $0.lowercased() } ?? ""
                if AgentStartOptions.efforts.contains(word) { effort = word }
            }
            guard let choice = numberedChoice(line) else { continue }
            var label = choice.text
            if let gap = label.range(of: "  ") { label = String(label[..<gap.lowerBound]) }
            let isCurrent = label.contains("✔")
            label = label.replacingOccurrences(of: "✔", with: "").trimmingCharacters(in: .whitespaces)
            if choice.hasCursor { cursor = rows.count }
            rows.append(ModelPicker.Row(number: choice.number, label: label, isCurrent: isCurrent))
        }
        guard !rows.isEmpty else { return nil }
        return ModelPicker(rows: rows, cursor: cursor, offersSessionOnly: sessionOnly, effort: effort)
    }

    // MARK: - Effort slider

    /// The `/effort` slider: the levels in a row, with `▲` above the chosen one.
    public struct EffortSlider: Equatable, Sendable {
        public let levels: [String]
        /// Index into `levels`; nil while the effort is automatic (no `▲`).
        public let selected: Int?
        public let offersSessionOnly: Bool
    }

    public static func effortSlider(screen: String) -> EffortSlider? {
        let lines = plainLines(screen)
        guard let labelsIndex = lines.lastIndex(where: isEffortLabels) else { return nil }
        let labels = Array(lines[labelsIndex])
        // Each level and the column it starts at.
        var levels: [(name: String, start: Int)] = []
        var column = 0
        while column < labels.count {
            if labels[column] == " " { column += 1; continue }
            let start = column
            while column < labels.count, labels[column] != " " { column += 1 }
            let word = String(labels[start..<column])
            guard AgentStartOptions.efforts.contains(word) else { break }
            levels.append((word, start))
        }
        var selected: Int?
        if labelsIndex > 0, let mark = Array(lines[labelsIndex - 1]).firstIndex(of: "▲") {
            // The level whose middle is nearest the mark.
            selected = levels.indices.min { a, b in
                abs(Double(levels[a].start) + Double(levels[a].name.count - 1) / 2 - Double(mark))
                    < abs(Double(levels[b].start) + Double(levels[b].name.count - 1) / 2 - Double(mark))
            }
        }
        let sessionOnly = lines[labelsIndex...].contains { $0.contains("this session only") }
        return EffortSlider(levels: levels.map(\.name), selected: selected, offersSessionOnly: sessionOnly)
    }

    /// `low     medium     high     xhigh      max      Tab to toggle`: the
    /// levels first, then the Ultracode hint.
    private static func isEffortLabels(_ line: String) -> Bool {
        let levels = line.split(separator: " ").map(String.init).prefix { AgentStartOptions.efforts.contains($0) }
        return levels.count >= 3 && levels.first == "low" && levels.contains("high")
    }

    // MARK: - Confirmation

    /// A question Claude Code asks before it switches ("Switch model?
    /// … full history gets re-read"), with its numbered answers.
    public struct Question: Equatable, Sendable {
        public struct Choice: Equatable, Sendable {
            /// The digit that picks it.
            public let key: String
            public let label: String
        }

        public let title: String
        public let message: String
        public let choices: [Choice]
    }

    /// The question at the bottom of the screen: a line ending in "?" under
    /// the panel's top edge, what it says, then two or more numbered answers.
    public static func question(screen: String) -> Question? {
        let lines = plainLines(screen)
        // A side question ends in "?" too, and its answer may number things.
        guard sidePanelEdge(lines) == nil else { return nil }
        guard let edge = lines.lastIndex(where: { isRule($0) || isPanelEdge($0) }) else { return nil }
        let body = lines[(edge + 1)...].map { $0.trimmingCharacters(in: .whitespaces) }
        guard let titleIndex = body.firstIndex(where: { !$0.isEmpty }) else { return nil }
        let title = body[titleIndex]
        guard title.hasSuffix("?") else { return nil }
        var message: [String] = []
        var choices: [Question.Choice] = []
        for line in body[(titleIndex + 1)...] {
            if let choice = numberedChoice(line) {
                choices.append(Question.Choice(key: String(choice.number), label: choice.text))
            } else if choices.isEmpty {
                message.append(line)
            }
        }
        guard choices.count >= 2 else { return nil }
        let text = message.joined(separator: "\n")
            .replacingOccurrences(of: #"\n{3,}"#, with: "\n\n", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return Question(title: title, message: text, choices: choices)
    }

    // MARK: - Side question

    /// Claude Code's `/btw` panel. It takes the input box's place until Esc
    /// (or Enter, or Space) closes it: the side questions asked so far, the
    /// answer to the one shown, and a footer of keys. Claude Code asks with
    /// `skipTranscript`, so none of it reaches the log; the screen is the
    /// only place it shows. While it is up, the panel takes every key, and a
    /// message typed then is lost: Esc goes first (`AgentRemote.prompt`).
    ///
    /// ```
    /// ▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
    ///   (+2 earlier /btw)
    ///   /btw which of those is the oldest?
    ///   /btw what does the sleep command do, briefly?
    ///
    ///     sleep pauses for the number of seconds you give it, so …   ↑
    ///
    ///   ↑/↓ to scroll · ⇧←/→ to browse · c to copy · f to fork · Esc to close
    /// ```
    ///
    /// Checked against Claude Code 2.1.329 (2026-11-20).
    public struct SideQuestion: Equatable, Sendable {
        public struct Key: Equatable, Sendable {
            /// What the key reads on the phone (`↑`, `⇧←`, `f`, `esc`).
            public let label: String
            /// What Herdr sends; `copy` is done on the phone (see `answer`).
            public let key: String
            /// The footer's words for it (`fork`, `close`).
            public let action: String
        }

        /// The panel as the card shows it: the questions, the answer with
        /// the terminal's own line breaks undone, and the footer.
        public let text: String
        /// The question shown: the last `/btw` line.
        public let question: String
        /// The answer the panel shows; empty while it is being worked out.
        public let answer: String
        /// The answer runs on past what the panel shows (`↑/↓ to scroll`).
        public let scrolls: Bool
        /// The keys the footer offers, in its order.
        public let keys: [Key]

        /// The phone's copy key: Claude Code's `c` copies to the clipboard
        /// of the computer Herdr runs on.
        public static let copyKey = "copy"
    }

    /// `/btw why?`: a message that opens the panel instead of a turn.
    public static func isSideQuestion(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed == "/btw" || trimmed.hasPrefix("/btw ") || trimmed.hasPrefix("/btw\n")
    }

    public static func sideQuestion(screen: String) -> SideQuestion? {
        let lines = plainLines(screen)
        guard let edge = sidePanelEdge(lines) else { return nil }
        let columns = lines[edge].count
        var body = Array(lines[(edge + 1)...])
        while let last = body.last, isBlank(last) { body.removeLast() }
        while let first = body.first, isBlank(first) { body.removeFirst() }
        guard !body.isEmpty else { return nil }

        var heads: [String] = []
        var index = 0
        while index < body.count {
            let trimmed = body[index].trimmingCharacters(in: .whitespaces)
            guard trimmed.hasPrefix("/btw") || isEarlierCount(trimmed) else { break }
            heads.append(trimmed)
            index += 1
        }
        guard let question = heads.last(where: { $0.hasPrefix("/btw") }) else { return nil }

        var rest = Array(body[index...])
        var footer: String?
        if let last = rest.last, isSideFooter(last) {
            footer = last.trimmingCharacters(in: .whitespaces)
            rest.removeLast()
        }
        var answerLines = rest.map(withoutScrollMark)
        while let first = answerLines.first, isBlank(first) { answerLines.removeFirst() }
        while let last = answerLines.last, isBlank(last) { answerLines.removeLast() }
        let indent = answerLines.filter { !isBlank($0) }.map { $0.prefix { $0 == " " }.count }.min() ?? 0
        let answerText = unwrapped(answerLines, columns: columns, indent: indent)
        let answering = answerLines.count == 1 && isWorking(answerLines[0])

        var hints = footer?.components(separatedBy: " · ").map { $0.trimmingCharacters(in: .whitespaces) } ?? []
        // Claude Code adds "· " and a notice after the hints; only hints name keys.
        hints = hints.filter { $0.contains(" to ") }
        let scrolls = hints.contains { $0.hasSuffix(" to scroll") }
        var keys: [SideQuestion.Key] = []
        for hint in hints {
            guard let range = hint.range(of: " to ") else { continue }
            let chord = String(hint[..<range.lowerBound])
            let action = String(hint[range.upperBound...])
            switch chord.lowercased() {
            case "↑/↓":
                keys.append(.init(label: "↑", key: "up", action: action))
                keys.append(.init(label: "↓", key: "down", action: action))
            case "⇧←/→", "shift+←/→", "shift+left/right":
                keys.append(.init(label: "⇧←", key: "shift+left", action: action))
                keys.append(.init(label: "⇧→", key: "shift+right", action: action))
            case "c":
                // Only an answer read whole is copied from here.
                if !scrolls, !answering { keys.append(.init(label: "c", key: SideQuestion.copyKey, action: action)) }
            case "f", "x":
                keys.append(.init(label: chord.lowercased(), key: chord.lowercased(), action: action))
            case "esc":
                keys.append(.init(label: "esc", key: "esc", action: action))
            default:
                continue
            }
        }
        if !keys.contains(where: { $0.key == "esc" }) {
            // Esc always closes it, whatever the footer shows meanwhile ("Forking…").
            keys.append(.init(label: "esc", key: "esc", action: "close"))
        }

        var shown = heads
        if !answerText.isEmpty { shown += ["", answerText] }
        if let footer { shown += ["", footer] }
        return SideQuestion(
            text: shown.joined(separator: "\n"),
            question: String(question.dropFirst(4)).trimmingCharacters(in: .whitespaces),
            answer: answering ? "" : answerText,
            scrolls: scrolls,
            keys: keys
        )
    }

    /// The panel's top edge: a `▔` line with a `/btw` line (or the count of
    /// earlier ones) as the first thing under it.
    private static func sidePanelEdge(_ lines: [String]) -> Int? {
        guard let edge = lines.lastIndex(where: isPanelEdge),
              let next = lines[(edge + 1)...].first(where: { !isBlank($0) })?.trimmingCharacters(in: .whitespaces),
              next.hasPrefix("/btw ") || next == "/btw" || isEarlierCount(next)
        else { return nil }
        return edge
    }

    /// `(+3 earlier /btw)`.
    private static func isEarlierCount(_ line: String) -> Bool {
        line.hasPrefix("(+") && line.hasSuffix(" earlier /btw)")
    }

    private static func isSideFooter(_ line: String) -> Bool {
        let lowered = line.lowercased()
        return lowered.contains("esc to close") || lowered.contains("forking…")
    }

    /// `✳ Answering…`, a spinner mark and a word.
    private static func isWorking(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard let mark = trimmed.first, spinnerMarks.contains(mark) else { return false }
        return trimmed.contains("…")
    }

    /// The `↑` or `↓` the answer's box draws at its right edge when it scrolls.
    private static func withoutScrollMark(_ line: String) -> String {
        guard let last = line.last, last == "↑" || last == "↓" else { return line }
        let before = line.dropLast()
        guard before.hasSuffix("  ") || before.allSatisfy({ $0 == " " }) else { return line }
        var kept = String(before)
        while kept.last == " " { kept.removeLast() }
        return kept
    }

    /// The answer's lines, `indent` columns in, as one text: a line the
    /// terminal broke because the next word did not fit runs on, so a phone
    /// wraps it to its own width. Lists, tables and code keep their lines.
    static func unwrapped(_ lines: [String], columns: Int, indent: Int) -> String {
        // The box leaves the panel's margins and a column for its scroll marks.
        let width = columns - indent - 1
        var out: [String] = []
        var previousWidth = 0
        for raw in lines {
            let line = String(raw.dropFirst(min(indent, raw.prefix { $0 == " " }.count)))
            var trimmedEnd = line
            while trimmedEnd.last == " " { trimmedEnd.removeLast() }
            if let last = out.last, !isBlank(last), !trimmedEnd.isEmpty, startsOwnLine(trimmedEnd) == false,
               !last.contains("│"), !trimmedEnd.hasPrefix(" "),
               let word = firstUnit(trimmedEnd),
               previousWidth + (displayWidth(word) > 1 && word.count == 1 ? 0 : 1) + displayWidth(word) > width {
                // Wide text breaks between characters, with no space to put back.
                let wide = last.last.map { displayWidth(String($0)) > 1 } == true
                    || trimmedEnd.first.map { displayWidth(String($0)) > 1 } == true
                out[out.count - 1] = last + (wide ? "" : " ") + trimmedEnd
                previousWidth = displayWidth(trimmedEnd)
                continue
            }
            out.append(trimmedEnd)
            previousWidth = displayWidth(trimmedEnd)
        }
        return out.joined(separator: "\n")
    }

    /// What the terminal could not fit on the line before: the first word,
    /// or the first character of wide text, which breaks anywhere.
    private static func firstUnit(_ line: String) -> String? {
        guard let first = line.first else { return nil }
        if displayWidth(String(first)) > 1 { return String(first) }
        return line.split(separator: " ").first.map(String.init)
    }

    /// A list item, a heading, a table row or a fence: a line of its own.
    private static func startsOwnLine(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if ["- ", "* ", "• ", "# ", "> ", "```", "│", "┌", "├", "└", "|"].contains(where: trimmed.hasPrefix) { return true }
        let digits = trimmed.prefix { $0.isASCII && $0.isNumber }
        return !digits.isEmpty && (trimmed.dropFirst(digits.count).hasPrefix(". ") || trimmed.dropFirst(digits.count).hasPrefix(") "))
    }

    /// Terminal columns: East Asian wide characters and emoji take two.
    static func displayWidth<S: StringProtocol>(_ text: S) -> Int {
        text.unicodeScalars.reduce(0) { total, scalar in
            let value = scalar.value
            if scalar.properties.generalCategory == .nonspacingMark || value == 0x200D || (0xFE00...0xFE0F).contains(value) {
                return total
            }
            let wide = (0x1100...0x115F).contains(value) || (0x2E80...0x303E).contains(value)
                || (0x3041...0x33FF).contains(value) || (0x3400...0x4DBF).contains(value)
                || (0x4E00...0x9FFF).contains(value) || (0xA000...0xA4CF).contains(value)
                || (0xAC00...0xD7A3).contains(value) || (0xF900...0xFAFF).contains(value)
                || (0xFE30...0xFE4F).contains(value) || (0xFF00...0xFF60).contains(value)
                || (0xFFE0...0xFFE6).contains(value) || (0x1F300...0x1F64F).contains(value)
                || (0x1F900...0x1F9FF).contains(value) || (0x20000...0x3FFFD).contains(value)
            return total + (wide ? 2 : 1)
        }
    }

    private static func isBlank(_ line: String) -> Bool {
        line.allSatisfy { $0 == " " }
    }

    // MARK: - Keys

    /// Presses that move a cursor from `from` to `to`.
    public static func moves(from: Int, to: Int, back: String, forward: String) -> [String] {
        to >= from ? Array(repeating: forward, count: to - from) : Array(repeating: back, count: from - to)
    }

    // MARK: - Lines

    private static func plainLines(_ screen: String) -> [String] {
        screen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { String($0).replacingOccurrences(of: "\u{00A0}", with: " ") }
    }

    /// `❯ 2.  Opus 5.5 ✔   For complex work` → (2, "Opus 5.5 ✔   For complex work", cursor).
    private static func numberedChoice(_ raw: String) -> (number: Int, text: String, hasCursor: Bool)? {
        var line = raw.trimmingCharacters(in: .whitespaces)
        var hasCursor = false
        if line.hasPrefix("❯") || line.hasPrefix(">") {
            hasCursor = true
            line = line.dropFirst().trimmingCharacters(in: .whitespaces)
        }
        let digits = line.prefix { $0.isASCII && $0.isNumber }
        guard !digits.isEmpty, let number = Int(digits), line.dropFirst(digits.count).hasPrefix(".") else { return nil }
        let text = line.dropFirst(digits.count + 1).trimmingCharacters(in: .whitespaces)
        return (number, text, hasCursor)
    }

    private static func isRule(_ line: String) -> Bool {
        let marks = line.filter { $0 != " " }
        return marks.count >= 20 && marks.allSatisfy { $0 == "─" }
    }

    /// The top edge Claude Code draws over a picker or a question.
    private static func isPanelEdge(_ line: String) -> Bool {
        let marks = line.filter { $0 != " " }
        return marks.count >= 20 && marks.filter { $0 == "▔" }.count >= 20
    }
}
