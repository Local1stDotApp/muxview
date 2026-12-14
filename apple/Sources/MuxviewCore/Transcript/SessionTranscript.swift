import Foundation

/// A coding agent's session log (Claude Code, Codex, Grok Build, the
/// Antigravity CLI) read as a conversation.
/// These are JSON Lines files, often tens of megabytes, where most bytes are
/// bookkeeping; only the turns are kept, with tool output cut short.
public struct SessionTranscript: Equatable, Sendable {
    public enum Agent: Equatable, Sendable {
        case claudeCode
        case codex
        case grok
        case antigravity

        /// Its screen heads each tool call on a line of its own (Codex's
        /// "• Ran git status", Grok Build's "◈ Ran …", the Antigravity CLI's
        /// "● Ran (ls -la)"), where Claude Code folds a run into one line.
        public var headsEachStep: Bool { self != .claudeCode }

        /// The app's kind of agent that writes such logs.
        public var kind: AgentKind {
            switch self {
            case .claudeCode: return .claude
            case .codex: return .codex
            case .grok: return .grok
            case .antigravity: return .agy
            }
        }

        public init(_ kind: AgentKind) {
            switch kind {
            case .claude: self = .claudeCode
            case .codex: self = .codex
            case .grok: self = .grok
            case .agy: self = .antigravity
            }
        }
    }

    public struct Entry: Equatable, Sendable {
        public enum Kind: Equatable, Sendable {
            case user
            case assistant
            /// What the agent thought on the way, as its log keeps it: Claude
            /// Code's thinking, Codex's reasoning summary. The desktop shows
            /// it, so the session screen does too.
            case thinking
            /// A tool call; the text is the argument worth showing (a command, a path).
            case tool(name: String)
            case toolResult(failed: Bool)
            /// What a command typed in the session printed ("Fast mode OFF").
            case note
            /// The conversation above was compacted; the text is the summary
            /// that replaced it, and `automatic` says no one asked for it.
            case compacted(automatic: Bool)
            /// The line Claude Code prints as a turn ends, "✻ Cogitated for
            /// 1m 2s · done 6:05 PM": the text is its words before the dot,
            /// `at` when the turn ended (the screen writes the clock time).
            case turn(at: Date?)
        }

        public let kind: Kind
        public let text: String
        /// When an answer was given and by which model, as Claude Code's
        /// detailed view (ctrl+o) heads each one ("06:00 PM claude-opus-5-5").
        /// Not part of what the entry is: equality ignores it.
        public var reply: Reply?
        /// The mark the terminal puts before a note, where it sets it in
        /// the conversation: "⎿" under the line before, "●", "◯", "›", "※",
        /// Codex's "■", "•", "⚠". Equality ignores it too.
        public var mark: String?
        /// The id the log gives a call (a tool entry), which its result
        /// names: what tells a call still under way from one that has come
        /// back (`SessionTranscript.openCalls`). Equality ignores it too.
        public var call: String?

        public struct Reply: Equatable, Sendable {
            public let at: Date?
            public let model: String?

            public init(at: Date?, model: String?) {
                self.at = at
                self.model = model
            }
        }

        public init(kind: Kind, text: String, reply: Reply? = nil, mark: String? = nil, call: String? = nil) {
            self.kind = kind
            self.text = text
            self.reply = reply
            self.mark = mark
            self.call = call
        }

        public static func == (lhs: Entry, rhs: Entry) -> Bool {
            lhs.kind == rhs.kind && lhs.text == rhs.text
        }
    }

    /// What the log says about the run itself, as of its last line.
    public struct Run: Equatable, Sendable {
        /// The model of the latest answer, as the API names it (`claude-opus-5-5`).
        public var model: String?
        /// The effort the latest answer ran at (`low` … `max`).
        public var effort: String?
        /// Claude Code's permission mode (`default`, `bypassPermissions`…).
        public var permissionMode: String?
        /// When the latest message was typed: the start of the turn in progress.
        public var promptAt: Date?

        public init(model: String? = nil, effort: String? = nil, permissionMode: String? = nil, promptAt: Date? = nil) {
            self.model = model
            self.effort = effort
            self.permissionMode = permissionMode
            self.promptAt = promptAt
        }
    }

    /// Work Claude Code started in the background (a shell command, an
    /// agent) that has not reported back yet.
    public struct BackgroundTask: Equatable, Sendable {
        public enum Kind: Equatable, Sendable {
            case shell
            case agent
        }

        public let id: String
        public let kind: Kind
        /// The call's own description ("Run the full test suite"); may be empty.
        public let title: String

        public init(id: String, kind: Kind, title: String) {
            self.id = id
            self.kind = kind
            self.title = title
        }
    }

    public let agent: Agent
    public let title: String?
    public let entries: [Entry]
    public let run: Run
    /// Messages sent while the agent was busy that it holds for later, oldest
    /// first. Claude Code logs them as they arrive and writes them into the
    /// conversation once it reads them.
    public let queued: [String]
    /// The person's messages Claude Code took back so far (stopped before
    /// an answer, or rewound), which are no longer in `entries`. A message
    /// that replaces one sits where the taken-back one was.
    public let takenBackMessages: Int
    /// Background work started and not yet reported back, oldest first. The
    /// log cannot tell a task that died with an earlier process from one
    /// that runs; Claude Code's screen can (`ClaudeScreens.background`).
    public let background: [BackgroundTask]
    /// The calls the log holds without their result, by id: under way, or
    /// cut off with the process that made them. Claude Code writes most
    /// calls when they end, with their result (2.1.333), and some as they
    /// start (2.1.334); what its screen draws as under way is told from a
    /// call that has come back by this (`ClaudeScreens.unlogged`).
    public let openCalls: Set<String>

    public init(
        agent: Agent, title: String?, entries: [Entry], run: Run = Run(), queued: [String] = [],
        takenBackMessages: Int = 0, background: [BackgroundTask] = [], openCalls: Set<String> = []
    ) {
        self.agent = agent
        self.title = title
        self.entries = entries
        self.run = run
        self.queued = queued
        self.takenBackMessages = takenBackMessages
        self.background = background
        self.openCalls = openCalls
    }

    public static let extensions: Set<String> = ["jsonl", "ndjson"]

    public static func mayContain(name: String) -> Bool {
        extensions.contains((name as NSString).pathExtension.lowercased())
    }

    public static func parse(_ text: String) -> SessionTranscript? {
        var scanner = SessionTranscriptScanner()
        scanner.feed(Data(text.utf8))
        return scanner.finish()
    }

    /// What reading a session file from a stream gives back.
    public struct Scan: Sendable {
        public let transcript: SessionTranscript?
        /// The file's text: all of it, or its first `textLimit` bytes cut at
        /// a line end when `truncated` is set.
        public let head: Data
        public let truncated: Bool
    }

    /// Reads the stream to its end, or stops once the file is past
    /// `textLimit` and nothing in its first `giveUpAfter` bytes is a
    /// conversation, so a large data file is not read through. Size is never
    /// an error: a file with no conversation still gives its head.
    public static func scan(
        _ stream: InputStream,
        textLimit: Int,
        giveUpAfter: Int = 4 * 1024 * 1024,
        progress: (@Sendable (Int) -> Void)? = nil
    ) throws -> Scan {
        if stream.streamStatus == .notOpen { stream.open() }
        defer { stream.close() }
        var scanner = SessionTranscriptScanner()
        var head = Data()
        var seen = 0
        var buffer = [UInt8](repeating: 0, count: 256 * 1024)
        while true {
            try Task.checkCancellation()
            let n = stream.read(&buffer, maxLength: buffer.count)
            if n < 0 { throw AgentError(stream.streamError?.localizedDescription ?? "read failed") }
            if n == 0 { break }
            seen += n
            let chunk = Data(buffer[0..<n])
            scanner.feed(chunk)
            if head.count < textLimit {
                head.append(chunk.prefix(textLimit - head.count))
            }
            progress?(seen)
            if seen > textLimit, seen > giveUpAfter, !scanner.hasConversation { break }
        }
        if let err = stream.streamError { throw AgentError(err.localizedDescription) }
        let truncated = seen > textLimit
        return Scan(
            transcript: scanner.finish(),
            head: truncated ? TextHead.cutAtBoundary(head) : head,
            truncated: truncated
        )
    }
}

extension SessionTranscript {
    /// A folded run of tool calls in one line, in the words of the agent's
    /// own screen. Claude Code's main view folds a run as "Read 3 files, ran
    /// 2 shell commands" (2.1.327), and words it as under way while
    /// `running` ("Running 1 shell command…"). The other agents' screens
    /// fold nothing: they head each call on a line of its own
    /// (`stepHeadings`), so their runs are summed up in their own tool
    /// names, "Ran  git status" for one call and "Ran ×2 · read_file" for
    /// more, whether running or not. Claude Code's words would count those
    /// names only as "called 3 tools". Mirrors `TranscriptFold.summary` on
    /// Android and in the Rust core; spec/fold/cases.json holds samples all
    /// three run.
    public static func toolsSummary(_ run: [Entry], agent: Agent, running: Bool) -> String {
        switch agent {
        case .claudeCode: return claudeCodeSummary(run, running: running)
        case .codex, .grok, .antigravity: return tally(run)
        }
    }

    /// Where the run of tool calls under way starts in `entries`: the run
    /// the conversation ends in, while the agent is `working` and a call of
    /// that run has no result yet. Claude Code writes most calls with their
    /// result, as they end (2.1.333), and some as they start (2.1.334); a
    /// call without its result is one whose id the transcript's `openCalls`
    /// still holds. Calls made together end in any order, so any of them
    /// counts. A call the log gave no id is under way while it ends the run.
    public static func toolsUnderWay(_ entries: [Entry], openCalls: Set<String>, working: Bool) -> Int? {
        guard working, let last = entries.last, isTool(last) else { return nil }
        let start = (entries.lastIndex { !isTool($0) } ?? -1) + 1
        let out = (start..<entries.count).contains { index in
            guard case .tool = entries[index].kind else { return false }
            if let id = entries[index].call { return openCalls.contains(id) }
            return index == entries.count - 1
        }
        return out ? start : nil
    }

    private static func isTool(_ entry: Entry) -> Bool {
        switch entry.kind {
        case .tool, .toolResult: return true
        case .user, .assistant, .thinking, .note, .compacted, .turn: return false
        }
    }

    /// A Claude Code run as its main view folds it (2.1.327): what the calls
    /// did, in Claude Code's order, the first part capitalised and the rest
    /// joined by commas ("Edited 2 files +5 -1, read 1 file, ran 2 shell
    /// commands"). Edits count the files changed and the lines added and
    /// removed, a tool server goes by its name ("called tracker 2 times"),
    /// a lone agent by its description. While `running` the verbs are the
    /// ones for work under way and the line ends in "…". Its detailed view
    /// (ctrl+o) shows the calls themselves.
    private static func claudeCodeSummary(_ run: [Entry], running: Bool) -> String {
        func verb(_ done: String, _ doing: String) -> String { running ? doing : done }
        func count(_ n: Int, _ noun: String, _ nouns: String) -> String { "\(n) \(n == 1 ? noun : nouns)" }
        let calls: [(name: String, input: String)] = run.compactMap { entry in
            guard case .tool(let name) = entry.kind else { return nil }
            return (name, entry.text)
        }
        if calls.isEmpty { return "…" }
        func of(_ names: [String]) -> Int { calls.filter { names.contains($0.name) }.count }
        var parts: [String] = []

        // Edits: the files changed, and the lines added and removed.
        let edited = Set(calls.filter { editTools.contains($0.name) }.map { firstLine($0.input) })
        if !edited.isEmpty {
            let (added, removed) = changedLines(run)
            var part = "\(verb("edited", "editing")) \(count(edited.count, "file", "files"))"
            if added > 0 { part += " +\(added)" }
            if removed > 0 { part += " -\(removed)" }
            parts.append(part)
        }
        let searches = of(searchTools)
        if searches > 0 { parts.append("\(verb("searched for", "searching for")) \(count(searches, "pattern", "patterns"))") }
        let reads = of(["Read"])
        if reads > 0 { parts.append("\(verb("read", "reading")) \(count(reads, "file", "files"))") }
        let lists = of(["LS"])
        if lists > 0 { parts.append("\(verb("listed", "listing")) \(count(lists, "directory", "directories"))") }
        // Tool servers, by name: "called tracker 2 times".
        let servers: [String] = calls.compactMap { call in
            guard call.name.hasPrefix("mcp__") else { return nil }
            let rest = call.name.dropFirst("mcp__".count)
            return String(rest.range(of: "__").map { rest[..<$0.lowerBound] } ?? rest)
        }
        if !servers.isEmpty {
            var named: [String] = []
            for server in servers where !named.contains(server) { named.append(server) }
            var part = "\(verb("called", "calling")) \(named.joined(separator: ", "))"
            if servers.count > 1 { part += " \(count(servers.count, "time", "times"))" }
            parts.append(part)
        }
        let agents = calls.filter { agentTools.contains($0.name) }.map { firstLine($0.input) }
        if agents.count == 1, !agents[0].isEmpty {
            parts.append("\(verb("ran", "running")) agent · \(agents[0])")
        } else if !agents.isEmpty {
            parts.append("\(verb("ran", "running")) \(count(agents.count, "agent", "agents"))")
        }
        let other = calls.filter { !namedTools.contains($0.name) && !$0.name.hasPrefix("mcp__") }.count
        if other > 0 { parts.append("\(verb("called", "calling")) \(count(other, "tool", "tools"))") }
        let shell = of(["Bash"])
        if shell > 0 { parts.append("\(verb("ran", "running")) \(count(shell, "shell command", "shell commands"))") }
        let joined = parts.joined(separator: ", ")
        let summary = joined.prefix(1).uppercased() + joined.dropFirst()
        return running ? summary + "…" : summary
    }

    /// Edits, counted by the files they changed.
    private static let editTools = ["Edit", "MultiEdit", "Write", "NotebookEdit"]
    /// Searches, counted as patterns.
    private static let searchTools = ["Grep", "Glob"]
    /// Agents, named by their description when there is one.
    private static let agentTools = ["Task", "Agent"]
    /// The tools Claude Code's line names by what they did; a call to any
    /// other, but for a tool server's, counts as one of "called N tools".
    private static let namedTools: Set<String> = [
        "Edit", "MultiEdit", "Write", "NotebookEdit", "Grep", "Glob", "Read", "LS", "Task", "Agent", "Bash",
    ]

    /// The lines a run's edits added and removed, from what their results
    /// say first ("Added 2 lines, removed 1 line", "Wrote 3 lines to …").
    /// Only a count of lines counts: a shell command's output ("added 3
    /// packages, removed 1 package") says nothing of the edits.
    private static func changedLines(_ run: [Entry]) -> (added: Int, removed: Int) {
        var added = 0
        var removed = 0
        for entry in run where entry.kind == .toolResult(failed: false) {
            let parts = firstLine(entry.text).components(separatedBy: ", ")
            func count(_ word: String) -> Int {
                guard let part = parts.first(where: { $0.hasPrefix(word) }) else { return 0 }
                return lineCount(String(part.dropFirst(word.count)))
            }
            added += count("Added ") + count("Wrote ")
            removed += count("removed ") + count("Removed ")
        }
        return (added, removed)
    }

    /// The text before its first line feed, without a carriage return
    /// before that. By scalars: "\r\n" is one Character.
    private static func firstLine(_ text: String) -> String {
        let scalars = text.unicodeScalars
        guard let end = scalars.firstIndex(of: "\n") else { return text }
        var line = scalars[..<end]
        if line.last == "\r" { line = line.dropLast() }
        return String(line)
    }

    /// The number of lines in what follows "Added " ("2 lines"), or 0 when
    /// what follows is not a count of lines.
    private static func lineCount(_ rest: String) -> Int {
        let words = rest.components(separatedBy: " ")
        guard words.count >= 2, words[1] == "line" || words[1] == "lines" else { return 0 }
        let number = words[0]
        guard (1...9).contains(number.utf8.count), number.utf8.allSatisfy({ (48...57).contains($0) }) else { return 0 }
        return Int(number) ?? 0
    }

    /// A run in the agent's own tool names, for the agents whose screens
    /// head each step: "Ran  git status" for one call; "Ran ×2 · read_file"
    /// for more, in the order they first ran.
    private static func tally(_ run: [Entry]) -> String {
        var order: [String] = []
        var counts: [String: Int] = [:]
        var only = ""
        for entry in run {
            guard case .tool(let name) = entry.kind else { continue }
            if counts[name] == nil { order.append(name) }
            counts[name, default: 0] += 1
            only = entry.text
        }
        if order.count == 1, counts[order[0]] == 1 {
            return only.isEmpty ? order[0] : order[0] + "  " + oneLine(only)
        }
        if order.isEmpty { return "…" }
        return order.map { name in
            let count = counts[name] ?? 1
            return count > 1 ? "\(name) ×\(count)" : name
        }.joined(separator: " · ")
    }

    /// Each call in a run on a line of its own, as Codex heads its steps
    /// ("Ran  git status", "Explored  Read README.md"), cut to one line.
    public static func stepHeadings(_ run: [Entry]) -> [String] {
        run.compactMap { entry in
            guard case .tool(let name) = entry.kind else { return nil }
            let line = entry.text.isEmpty ? name : name + "  " + oneLine(entry.text)
            return line.count > 90 ? String(line.prefix(89)) + "…" : line
        }
    }

    /// How much of a tool call's input a folded row shows: one line, its
    /// lines joined by ⏎.
    public static let oneLineLimit = 800

    /// A tool call's input on one line, as its folded row shows it.
    public static func oneLine(_ text: String) -> String {
        // Cut first so a long script is not walked end to end.
        SessionTranscriptScanner.clipped(text, to: oneLineLimit)
            .split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
            .joined(separator: " ⏎ ")
    }

    /// Results in the run that failed; a failure shows while the run is folded.
    public static func failedCount(_ run: [Entry]) -> Int {
        run.filter { if case .toolResult(true) = $0.kind { return true } else { return false } }.count
    }
}

/// Feeds on file chunks and keeps the conversation found in them.
public struct SessionTranscriptScanner {
    /// A message, and a compaction's summary, show whole; sessions hold
    /// pasted files and long reports (one seen was 110 KB). This
    /// only bounds an odd log.
    static let messageLimit = 1024 * 1024
    /// A tool call's input is kept whole, in its own lines, for its row to
    /// open in full; folded, the row shows it on one line.
    static let toolInputLimit = 1024 * 1024
    /// A background command's name in the list of what is running.
    static let titleLimit = 400
    /// A tool's output is kept whole, for its row to open in full; Claude
    /// Code cuts what it logs to tens of KB. This only bounds an odd log.
    static let toolResultLimit = 2 * 1024 * 1024
    /// A command's output between the turns is kept whole too.
    static let noteLimit = 1024 * 1024
    /// A longer line is parsed only when it carries a turn marker.
    static let unfilteredLineLimit = 256 * 1024
    /// A line past this is dropped unread (an embedded image, a request dump).
    static let lineLimit = 16 * 1024 * 1024

    public private(set) var entries: [SessionTranscript.Entry] = []
    /// Subagent turns. In a main session they are noise between the turns;
    /// a subagent's own log holds nothing else, so there they are the
    /// conversation.
    private var sideEntries: [SessionTranscript.Entry] = []
    private var sawSideMessage = false
    private var sawSide = false
    private var onSidechain = false
    public private(set) var title: String?
    public private(set) var agent: SessionTranscript.Agent?
    public private(set) var run = SessionTranscript.Run()
    /// Claude Code's queue of messages sent while it works.
    public private(set) var queued: [String] = []
    /// The time on the line being read.
    private var lineAt: Date?
    private var pending = Data()
    private var droppingLine = false
    /// A compaction waiting for its summary, and for the command that asked
    /// for it, which Claude Code writes after the break.
    private var compaction: (automatic: Bool, summary: String)?
    /// The Codex turn under way began with the person's message: a
    /// compaction inside it is Codex's own, not a `/compact`.
    private var codexTurnPrompted = false
    /// Where each typed Claude Code message began in `entries`, by the line
    /// it follows (`parentUuid`, "" for none). Claude Code takes a message
    /// back when it is stopped before it answers (into its input box), and
    /// on a rewind; the next message then follows the same line, and what
    /// the taken-back message started is no longer the conversation.
    private var promptStarts: [String: (uuid: String, index: Int)] = [:]
    /// The person's messages dropped that way so far.
    private var takenBackMessages = 0
    /// Background work not reported back yet.
    public private(set) var background: [SessionTranscript.BackgroundTask] = []
    /// Where each of the person's prompts to Grok Build began in `entries`,
    /// by its `prompt_index`, for the ends of the turns (`GrokTurnEnds`),
    /// which its updates file keeps by the same number.
    private var grokPrompts: [(index: Int, entry: Int)] = []
    /// What each background call said it does, by call id, until it starts.
    private var backgroundTitles: [String: String] = [:]
    /// Calls whose result Claude Code shows from what they were given (an
    /// edit's diff, a written file), by call id, until the result comes.
    private var shownCalls: [String: ShownCall] = [:]
    /// Calls to Claude Code's web-fetch agent, by call id, until the result
    /// comes: it shows as a fetch ("Received 5.5KB").
    private var webFetches: Set<String> = []
    /// Calls of the main conversation whose result has not come yet, by id.
    private var openCalls: Set<String> = []
    /// The Codex `exec` script under way: where its row is, and whether
    /// Codex has reported what it did (`item_completed`), which then shows
    /// in its place as Codex's screen shows it ("Ran …", "Edited …").
    private var codexScript: (callId: String, row: Int, keepsRow: Bool, reported: Bool)?
    /// The heading of the answer being read (its time and model), for the
    /// first of its lines that shows, and the id of the last one headed.
    private var pendingReply: SessionTranscript.Entry.Reply?
    private var repliedMessage: String?
    /// The command each Codex terminal runs, by its process id, for the
    /// later writes to it ("Interacted with background terminal · …").
    private var codexTerminals: [String: String] = [:]
    /// How far Codex's usage limits had gone when it last warned, as its
    /// screen tracks it (`RATE_LIMIT_WARNING_THRESHOLDS`).
    private var codexLimitWarned = (primary: 0, secondary: 0)

    struct ShownCall {
        let name: String
        let input: [String: String]
    }

    public init() {}

    /// True once a user or assistant message has been seen: what makes a
    /// whole file a conversation (tool traffic alone may be any program's).
    public var hasConversation: Bool { sawMessage || sawSideMessage }
    private var sawMessage = false
    /// The main conversation has begun: an entry of it, of any kind. The
    /// subagents' turns read before it are dropped then.
    private var sawMain = false

    public mutating func feed(_ chunk: Data) {
        var start = chunk.startIndex
        while start < chunk.endIndex, let newline = chunk[start...].firstIndex(of: 0x0A) {
            if droppingLine {
                droppingLine = false
            } else if pending.isEmpty {
                consume(chunk[start..<newline])
            } else {
                pending.append(chunk[start..<newline])
                consume(pending)
            }
            pending.removeAll(keepingCapacity: false)
            start = chunk.index(after: newline)
        }
        guard start < chunk.endIndex, !droppingLine else { return }
        pending.append(chunk[start...])
        if pending.count > Self.lineLimit {
            pending.removeAll(keepingCapacity: false)
            droppingLine = true
        }
    }

    /// `turnEnds`: how Grok Build's turns ended, read from its updates
    /// file, each set under its turn as its screen sets it.
    /// `fromInside`: the lines are a stretch of a log known to be a
    /// session's, read from inside it (the session screen reads a log from
    /// its end). Whatever of the conversation they hold shows then, a run of
    /// tool calls with nothing said too: a long one fills a log's end (a
    /// research run writes megabytes of results between two messages), and
    /// the terminal shows it all the same.
    public mutating func finish(turnEnds: GrokTurnEnds? = nil, fromInside: Bool = false) -> SessionTranscript? {
        if !pending.isEmpty, !droppingLine { consume(pending) }
        pending.removeAll(keepingCapacity: false)
        addCompaction()
        guard let agent, hasConversation || (fromInside && (sawMain || sawSide)) else { return nil }
        var shown = sawMain ? entries : sideEntries
        if agent == .grok, sawMain, let turnEnds {
            shown = Self.placing(turnEnds, into: shown, prompts: grokPrompts)
        }
        return SessionTranscript(
            agent: agent, title: title, entries: shown, run: run, queued: queued,
            takenBackMessages: takenBackMessages, background: background, openCalls: openCalls
        )
    }

    /// The ends of Grok's turns, each in front of the next prompt (one sent
    /// in two lines counts once) or after the last; for a read part that
    /// starts inside a turn, that turn's end in front of the first prompt.
    /// A turn still running has no end yet. A failure carries Grok's bar.
    static func placing(
        _ ends: GrokTurnEnds, into entries: [SessionTranscript.Entry], prompts: [(index: Int, entry: Int)]
    ) -> [SessionTranscript.Entry] {
        guard !prompts.isEmpty, !ends.byPrompt.isEmpty else { return entries }
        func lines(_ prompt: Int) -> [SessionTranscript.Entry] {
            (ends.byPrompt[prompt] ?? []).map { end in
                end.failed
                    ? SessionTranscript.Entry(kind: .note, text: end.text, mark: "┃")
                    : SessionTranscript.Entry(kind: .turn(at: end.at), text: end.text)
            }
        }
        var before: [Int: [SessionTranscript.Entry]] = [:]
        if let first = prompts.first, first.entry > 0 { before[first.entry, default: []] += lines(first.index - 1) }
        for (i, prompt) in prompts.enumerated() {
            let next = prompts.indices.contains(i + 1) ? prompts[i + 1] : nil
            if let next, next.index == prompt.index { continue }
            before[next?.entry ?? entries.count, default: []] += lines(prompt.index)
        }
        var out: [SessionTranscript.Entry] = []
        out.reserveCapacity(entries.count + before.values.reduce(0) { $0 + $1.count })
        for (i, entry) in entries.enumerated() {
            out += before[i] ?? []
            out.append(entry)
        }
        out += before[entries.count] ?? []
        return out
    }

    // MARK: - Lines

    private static let markers: [Data] = [
        "\"type\":\"user\"", "\"type\":\"assistant\"", "\"type\":\"response_item\"", "\"type\":\"message\"",
        "\"type\":\"queued_command\"", "\"type\":\"queue-operation\"", "\"type\":\"compacted\"",
        // Grok and the Antigravity CLI put a space after each colon.
        "\"type\": \"user\"", "\"type\": \"assistant\"", "\"type\": \"tool_result\"",
        "\"type\": \"USER_INPUT\"", "\"type\": \"PLANNER_RESPONSE\"", "\"type\": \"GENERIC\"", "\"type\": \"CHECKPOINT\"",
    ].map { Data($0.utf8) }

    private mutating func consume(_ line: Data) {
        guard line.count > 1 else { return }
        if line.count > Self.unfilteredLineLimit,
           !Self.markers.contains(where: { line.range(of: $0) != nil }) {
            return
        }
        guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any],
              let type = object["type"] as? String
        else { return }
        lineAt = (object["timestamp"] as? String ?? object["created_at"] as? String).flatMap(Self.date)

        if Self.agyStepTypes.contains(type), object["step_index"] != nil {
            agyStep(object, type: type)
            return
        }
        switch type {
        case "user", "assistant":
            guard let message = object["message"] as? [String: Any] else {
                // Grok writes the message itself as the line.
                if object["content"] != nil { grokLine(object, type: type) }
                return
            }
            claudeMessage(object, message: message, role: type)
        case "system":
            // Grok's log opens with its system prompt, as a line of its own.
            if object["subtype"] == nil, object["content"] is String {
                agent = agent ?? .grok
                return
            }
            claudeSystem(object)
        case "tool_result", "backend_tool_call":
            grokLine(object, type: type)
        case "attachment":
            guard let attachment = object["attachment"] as? [String: Any] else { return }
            if attachment["type"] as? String == "queued_command" {
                // A message sent while Claude Code worked, read in the middle of its turn.
                claudeQueuedCommand(object, attachment: attachment)
            } else if object["isSidechain"] as? Bool != true, let note = Self.attachmentNote(attachment) {
                // What Claude Code prints for the files, skills and hooks it read in.
                agent = agent ?? .claudeCode
                add(.note, Self.clipped(note, to: Self.noteLimit), mark: Self.attachmentMark(attachment))
            }
        case "queue-operation":
            claudeQueue(object)
        case "ai-title":
            if let text = object["aiTitle"] as? String, !text.isEmpty { title = text }
        case "summary":
            if title == nil, let text = object["summary"] as? String, !text.isEmpty { title = text }
        case "permission-mode":
            if let mode = object["permissionMode"] as? String, !mode.isEmpty { run.permissionMode = mode }
        case "turn_context":
            // Codex writes the model and effort of each turn ahead of it.
            guard let payload = object["payload"] as? [String: Any] else { return }
            if let model = payload["model"] as? String, !model.isEmpty { run.model = model }
            if let effort = payload["effort"] as? String, !effort.isEmpty { run.effort = effort }
            // And the permissions it ran under, as one of `/permissions`' presets.
            let sandbox = (payload["sandbox_policy"] as? [String: Any])?["type"] as? String
            if let preset = AgentStartOptions.codexPreset(
                approval: payload["approval_policy"] as? String,
                reviewer: payload["approvals_reviewer"] as? String,
                sandbox: sandbox
            ) {
                run.permissionMode = preset
            }
        case "response_item":
            if let payload = object["payload"] as? [String: Any] { codexItem(payload) }
        case "event_msg":
            guard let payload = object["payload"] as? [String: Any] else { return }
            switch payload["type"] as? String {
            case "task_started":
                codexTurnPrompted = false
            case "turn_aborted":
                // A turn stopped from the keyboard; Codex's own screen says so.
                guard payload["reason"] as? String == "interrupted" else { return }
                agent = agent ?? .codex
                add(.note, "Conversation interrupted - use /feedback if something went wrong", mark: "■")
            case "task_complete":
                agent = agent ?? .codex
                if let error = (payload["error"] as? [String: Any])?["message"] as? String ?? payload["error"] as? String,
                   !error.isEmpty {
                    // "■ You've hit your usage limit…", in red on Codex's screen.
                    add(.note, Self.clipped(error, to: Self.noteLimit), mark: "■")
                }
                // "Worked for 1m 50s • 2:39 PM" under the turn's answer.
                if let ms = (payload["duration_ms"] as? NSNumber)?.doubleValue {
                    let at = (payload["completed_at"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) } ?? lineAt
                    add(.turn(at: at), "Worked for " + Self.codexElapsed(Int(ms / 1000)))
                }
            case "item_completed":
                if let item = payload["item"] as? [String: Any] { codexReported(item) }
            case "token_count":
                // "Heads up, you have less than 25% of your weekly limit left…",
                // as Codex's screen warns while it runs.
                if let limits = payload["rate_limits"] as? [String: Any] {
                    for warning in codexLimitWarnings(limits) { add(.note, warning, mark: "⚠") }
                }
            default:
                return
            }
        case "compacted":
            // Codex replaced the history above with a summary for the model
            // ("Context compacted" on its screen). Codex 0.16x keeps that
            // summary encrypted (`message` is empty); older ones wrote it out.
            agent = agent ?? .codex
            addCompaction()
            let summary = ((object["payload"] as? [String: Any])?["message"] as? String ?? "")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            compaction = (automatic: codexTurnPrompted, summary: Self.clipped(summary, to: Self.messageLimit))
        case "reasoning" where agent == .grok:
            grokLine(object, type: type)
        case "message", "function_call", "function_call_output", "local_shell_call",
             "custom_tool_call", "custom_tool_call_output", "reasoning":
            // Older Codex logs write the item itself as the line.
            codexItem(object)
        default:
            return
        }
    }

    private mutating func add(
        _ kind: SessionTranscript.Entry.Kind, _ text: String, mark: String? = nil, call: String? = nil,
        keepingCompaction: Bool = false
    ) {
        if !keepingCompaction { addCompaction() }
        let isMessage = kind == .user || kind == .assistant
        if onSidechain {
            // Once the main conversation has begun these are never shown.
            guard !sawMain else { return }
            sideEntries.append(SessionTranscript.Entry(kind: kind, text: text, mark: mark, call: call))
            sawSide = true
            if isMessage { sawSideMessage = true }
        } else {
            var entry = SessionTranscript.Entry(kind: kind, text: text, mark: mark, call: call)
            if kind == .assistant, let reply = pendingReply {
                entry.reply = reply
                pendingReply = nil
            }
            entries.append(entry)
            if isMessage { sawMessage = true }
            if !sawMain {
                sawMain = true
                sideEntries.removeAll(keepingCapacity: false)
            }
        }
    }

    /// The break a compaction left, once what follows it is known.
    private mutating func addCompaction() {
        guard let compaction else { return }
        self.compaction = nil
        let side = onSidechain
        onSidechain = false
        defer { onSidechain = side }
        add(.compacted(automatic: compaction.automatic), compaction.summary, keepingCompaction: true)
    }

    // MARK: - Claude Code

    /// Lines Claude Code writes about the session itself: a compaction, the
    /// commands typed into it, its notices (the API retrying), the recap it
    /// writes while the person is away, how long each turn took and stop
    /// hooks that had something to say.
    private mutating func claudeSystem(_ line: [String: Any]) {
        guard line["isSidechain"] as? Bool != true else { return }
        switch line["subtype"] as? String {
        case "turn_duration":
            // "✻ Cogitated for 1m 2s · done 6:05 PM", its verb picked by the line's id.
            guard let ms = (line["durationMs"] as? NSNumber)?.doubleValue else { return }
            agent = agent ?? .claudeCode
            add(.turn(at: lineAt), Self.turnVerb(line["uuid"] as? String ?? "") + " for " + Self.duration(ms))
        case "stop_hook_summary":
            guard let note = Self.stopHookNote(line) else { return }
            agent = agent ?? .claudeCode
            add(.note, Self.clipped(note, to: Self.noteLimit), mark: "●")
        case "compact_boundary":
            // A log's end may begin here: the break shows, with what follows.
            agent = agent ?? .claudeCode
            addCompaction()
            let trigger = (line["compactMetadata"] as? [String: Any])?["trigger"] as? String
            compaction = (automatic: trigger == "auto", summary: "")
        case "local_command":
            // A command handled by Claude Code itself (/fast, /restart) or what it printed.
            guard let text = line["content"] as? String else { return }
            agent = agent ?? .claudeCode
            addMessage(.user, text)
        case "informational", "away_summary":
            // "● Goal still active · the API was unavailable…", "※ recap: …".
            guard let text = line["content"] as? String else { return }
            agent = agent ?? .claudeCode
            let note = Self.noteText(text)
            guard !note.isEmpty else { return }
            if line["subtype"] as? String == "away_summary" {
                add(.note, "recap: " + note, mark: "※")
            } else {
                add(.note, note, mark: "●")
            }
        default:
            return
        }
    }

    private mutating func claudeMessage(_ line: [String: Any], message: [String: Any], role: String) {
        // Notes the client wrote for the model are not the conversation. A
        // message from another session is marked so too, yet the screen shows it.
        if line["isMeta"] as? Bool == true, Self.origin(of: line) != "peer" { return }
        if line["isCompactSummary"] as? Bool == true {
            // The summary that replaced a compacted history: kept with the break.
            let summary = Self.compactSummary(message["content"])
            if compaction == nil { compaction = (automatic: false, summary: "") }
            compaction?.summary = summary
            return
        }
        agent = agent ?? .claudeCode
        onSidechain = line["isSidechain"] as? Bool == true
        defer { onSidechain = false }
        let kind: SessionTranscript.Entry.Kind = role == "user" ? .user : .assistant
        if !onSidechain, kind == .user {
            noteBackgroundStart(line, message: message)
            if let text = message["content"] as? String, let notice = Self.taskNotification(text) {
                // Background work reporting back starts a turn of its own;
                // Claude Code shows it as a line of its own, not as the person's.
                run.promptAt = lineAt ?? run.promptAt
                finishBackground(notice)
                return
            }
        }
        let origin = Self.origin(of: line)
        let sender = Self.sender(of: line)
        if !onSidechain {
            if kind == .assistant {
                // "<synthetic>" marks a message Claude Code wrote itself.
                if let model = message["model"] as? String, !model.isEmpty, !model.hasPrefix("<") { run.model = model }
                if let effort = line["effort"] as? String, !effort.isEmpty { run.effort = effort }
                // One heading per answer, over the first of its lines that shows.
                let id = message["id"] as? String
                if id == nil || id != repliedMessage {
                    repliedMessage = id
                    pendingReply = .init(at: lineAt, model: message["model"] as? String)
                }
            } else if Self.isTyped(message["content"]) {
                run.promptAt = lineAt ?? run.promptAt
                takeBack(before: line)
            }
        }

        if let text = message["content"] as? String {
            addMessage(kind, text, origin: origin, sender: sender)
            return
        }
        guard let blocks = message["content"] as? [[String: Any]] else { return }
        defer {
            // A pasted image: "⎿ [Image #1]" under the message, one per image.
            if kind == .user, origin == nil || ClaudeTranscriptRules.personOrigins.contains(origin ?? "") {
                let images = blocks.filter { $0["type"] as? String == "image" }.count
                for number in stride(from: 1, through: images, by: 1) { add(.note, "[Image #\(number)]", mark: "⎿") }
            }
        }
        for block in blocks {
            switch block["type"] as? String {
            case "text":
                if let text = block["text"] as? String { addMessage(kind, text, origin: origin, sender: sender) }
            case "thinking":
                // Most are empty: only a signature, nothing to read.
                let text = (block["thinking"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if !text.isEmpty { add(.thinking, Self.clipped(text, to: Self.messageLimit)) }
            case "server_tool_use":
                // A tool the API runs (the advisor); its result comes back encrypted.
                add(.tool(name: block["name"] as? String ?? "tool"), Self.inputSummary(block["input"]))
            case "advisor_tool_result":
                // Encrypted; Claude Code says only how the call went.
                if let said = Self.advisorResult(block["content"]) { add(.toolResult(failed: said.failed), said.text) }
            case "tool_use":
                let name = block["name"] as? String ?? "tool"
                let input = block["input"] as? [String: Any]
                let webFetch = Self.isWebFetch(name: name, input: block["input"])
                if let id = block["id"] as? String {
                    if !onSidechain, let input, input["run_in_background"] as? Bool == true {
                        let said = (input["description"] as? String) ?? (input["command"] as? String) ?? ""
                        backgroundTitles[id] = Self.clipped(said, to: Self.titleLimit)
                    }
                    if Self.shownResultTools.contains(name) {
                        shownCalls[id] = ShownCall(name: name, input: (input ?? [:]).compactMapValues { $0 as? String })
                    }
                    if webFetch { webFetches.insert(id) }
                    if !onSidechain { openCalls.insert(id) }
                }
                add(
                    .tool(name: webFetch ? Self.webFetchName : name), Self.toolInput(name: name, input: block["input"]),
                    call: block["id"] as? String
                )
            case "tool_result":
                let failed = block["is_error"] as? Bool == true
                var text = Self.resultText(block["content"])
                let id = block["tool_use_id"] as? String
                if let id { openCalls.remove(id) }
                let call = id.flatMap { shownCalls.removeValue(forKey: $0) }
                let webFetch = id.map { webFetches.remove($0) != nil } ?? false
                if !failed, let shown = Self.shownResult(call: call, result: line["toolUseResult"], text: text) {
                    // What Claude Code shows under the call: an edit's diff, the
                    // lines written, the size of an image read.
                    text = Self.clipped(shown, to: Self.toolResultLimit)
                }
                if webFetch, !failed, let fetched = Self.webFetchResult(line["toolUseResult"]) {
                    // A fetch's line ("Received 5.5KB"), then what an agent's
                    // detailed view shows.
                    text = text.isEmpty ? fetched : Self.clipped(fetched + "\n\n" + text, to: Self.toolResultLimit)
                }
                if !text.isEmpty || failed { add(.toolResult(failed: failed), text) }
            default:
                // A kind of block this reader does not know yet: its text
                // still shows (an image, an encrypted result has none).
                if let text = block["text"] as? String { addMessage(kind, text, origin: origin, sender: sender) }
            }
        }
    }

    /// Claude Code reads a message sent while it works at its next step, and
    /// logs it as an attachment to that step rather than as a user line.
    /// Task notifications and messages from other sessions arrive the same
    /// way, and read as they do on a line of their own.
    private mutating func claudeQueuedCommand(_ line: [String: Any], attachment: [String: Any]) {
        if line["isSidechain"] as? Bool != true, let prompt = attachment["prompt"] as? String,
           let notice = Self.taskNotification(prompt) {
            // Background work reporting back in the middle of a turn.
            agent = agent ?? .claudeCode
            finishBackground(notice)
            return
        }
        let origin = Self.origin(of: attachment)
        let sender = Self.sender(of: attachment)
        if origin == nil, let mode = attachment["commandMode"] as? String, mode != "prompt" {
            return
        }
        let text: String
        if let prompt = attachment["prompt"] as? String {
            text = prompt
        } else if let blocks = attachment["prompt"] as? [[String: Any]] {
            text = blocks.compactMap { $0["type"] as? String == "text" ? $0["text"] as? String : nil }.joined(separator: "\n")
        } else {
            return
        }
        agent = agent ?? .claudeCode
        onSidechain = line["isSidechain"] as? Bool == true
        defer { onSidechain = false }
        addMessage(.user, text, origin: origin, sender: sender)
        let images = (attachment["imagePasteIds"] as? [Any])?.count ?? 0
        for number in stride(from: 1, through: images, by: 1) { add(.note, "[Image #\(number)]", mark: "⎿") }
    }

    /// Who Claude Code says wrote a line or attachment (`origin.kind`,
    /// 2.1.296 on); nil in older logs and on lines it leaves unmarked.
    private static func origin(of object: [String: Any]) -> String? {
        if let origin = object["origin"] as? [String: Any] { return origin["kind"] as? String }
        return object["origin"] as? String
    }

    /// The other session a message came from, as Claude Code names it
    /// ("Message from @…"): its name, or its socket's.
    private static func sender(of object: [String: Any]) -> String? {
        guard let origin = object["origin"] as? [String: Any], origin["kind"] as? String == "peer" else { return nil }
        if let name = origin["name"] as? String, !name.isEmpty { return name }
        guard let from = origin["from"] as? String, !from.isEmpty else { return nil }
        var last = from.split(separator: "/").last.map(String.init) ?? from
        if last.hasSuffix(".sock") { last.removeLast(5) }
        return last
    }

    /// The queue as Claude Code logs it: a message joins it as it arrives and
    /// leaves it when read (`dequeue` for the next turn, `remove` mid-turn) or
    /// when the person takes the queue back to edit (`popAll`).
    private mutating func claudeQueue(_ line: [String: Any]) {
        agent = agent ?? .claudeCode
        switch line["operation"] as? String {
        case "enqueue":
            queued.append(line["content"] as? String ?? "")
        case "dequeue":
            if !queued.isEmpty { queued.removeFirst() }
        case "remove":
            if let content = line["content"] as? String, let index = queued.firstIndex(of: content) {
                queued.remove(at: index)
            } else if !queued.isEmpty {
                queued.removeFirst()
            }
        case "popAll":
            queued.removeAll()
        default:
            return
        }
    }

    /// A call that went to the background: a shell command
    /// (`backgroundTaskId`) or an agent (`async_launched`).
    private mutating func noteBackgroundStart(_ line: [String: Any], message: [String: Any]) {
        guard let result = line["toolUseResult"] as? [String: Any] else { return }
        let task: SessionTranscript.BackgroundTask
        if let id = result["backgroundTaskId"] as? String, !id.isEmpty {
            let call = (message["content"] as? [[String: Any]])?
                .first { $0["type"] as? String == "tool_result" }?["tool_use_id"] as? String
            task = .init(id: id, kind: .shell, title: call.flatMap { backgroundTitles.removeValue(forKey: $0) } ?? "")
        } else if result["status"] as? String == "async_launched", let id = result["agentId"] as? String, !id.isEmpty {
            task = .init(id: id, kind: .agent, title: result["description"] as? String ?? "")
        } else {
            return
        }
        background.removeAll { $0.id == task.id }
        background.append(task)
    }

    /// Claude Code's word that background work ended, shown as its summary
    /// ("Background command "Run tests" completed (exit code 0)").
    private mutating func finishBackground(_ notice: (id: String?, summary: String)) {
        if let id = notice.id { background.removeAll { $0.id == id } }
        if !notice.summary.isEmpty { add(.note, Self.clipped(notice.summary, to: Self.messageLimit), mark: "●") }
    }

    /// `<task-notification><task-id>…</task-id>…<summary>…</summary>…`.
    static func taskNotification(_ text: String) -> (id: String?, summary: String)? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("<task-notification>") else { return nil }
        // Without a summary there is nothing to show; a bare status ("failed") says nothing on its own.
        let summary = span(of: "summary", in: trimmed) ?? ""
        return (span(of: "task-id", in: trimmed), summary.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// Drops what a message Claude Code took back left, once a typed
    /// message follows the same line as it. Logs without `parentUuid`
    /// (older ones, hand-made ones) are read as they are.
    private mutating func takeBack(before line: [String: Any]) {
        guard let uuid = line["uuid"] as? String, let parent = line["parentUuid"] else { return }
        let key = parent as? String ?? ""
        if let earlier = promptStarts[key], earlier.uuid != uuid, earlier.index <= entries.count {
            // A compaction break written in front of the message stays.
            let breaks = entries[earlier.index...].filter {
                if case .compacted = $0.kind { return true } else { return false }
            }
            takenBackMessages += entries[earlier.index...].filter { $0.kind == .user }.count
            entries.removeSubrange(earlier.index...)
            entries.append(contentsOf: breaks)
            promptStarts = promptStarts.filter { $0.value.index < earlier.index }
        }
        promptStarts[key] = (uuid, entries.count)
    }

    /// Adds a message's text. A user line is the person's only when Claude
    /// Code marks it so (`origin`), or, unmarked, when it is none of the
    /// shapes the CLI writes; the lists are spec/transcripts/rules.json.
    private mutating func addMessage(
        _ kind: SessionTranscript.Entry.Kind, _ raw: String, origin: String? = nil, sender: String? = nil
    ) {
        typealias Rules = ClaudeTranscriptRules
        var text = raw
        if kind == .user {
            if let origin, !Rules.personOrigins.contains(origin) {
                // Written into the conversation for the model: a background
                // task that ended, a message from another session. The
                // screen shows those two; other kinds it keeps to itself.
                if let tag = Rules.noteOrigins[origin], let inner = Self.element(tag, in: text) {
                    let note = Self.noteText(inner)
                    if !note.isEmpty {
                        add(.note, sender.map { "Message from @\($0): " + note } ?? note, mark: origin == "peer" ? "›" : "●")
                    }
                }
                return
            }
            for tag in Rules.removedTags {
                text = Self.removingSpans(of: tag, in: text)
            }
            if let command = Self.span(of: "command-name", in: text) {
                // A slash command arrives wrapped in tags; show what was typed.
                let arguments = Self.span(of: "command-args", in: text) ?? ""
                text = arguments.isEmpty ? command : command + " " + arguments
                if command == "/compact", compaction != nil {
                    // Written after the break it caused; it goes above it.
                    add(.user, Self.clipped(text, to: Self.messageLimit), keepingCompaction: true)
                    return
                }
            } else if Self.isOutput(text) {
                // What a command printed, as the terminal greys it under the command.
                let output = Rules.outputTags.compactMap { Self.span(of: $0, in: text) }.joined(separator: "\n")
                if compaction != nil {
                    // "Compacted (ctrl+o to see full summary)": the break says it.
                    addCompaction()
                    return
                }
                let note = Self.noteText(output)
                if !note.isEmpty { add(.note, note, mark: "⎿") }
                return
            } else if let input = Rules.inputTags.lazy.compactMap({ tag, prefix in
                Self.span(of: tag, in: text).map { prefix + $0 }
            }).first {
                // A shell command run from the prompt ("! git status").
                text = input
            } else if origin == nil {
                // Older logs don't say who wrote a line; the shapes the CLI writes tell.
                let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
                if let inner = Rules.noteTagsWithoutOrigin.first(where: { trimmed.hasPrefix("<\($0.0)>") })?.1 {
                    let note = Self.span(of: inner, in: trimmed).map(Self.noteText) ?? ""
                    if !note.isEmpty { add(.note, note, mark: "●") }
                    return
                }
                if Rules.noteTextsWithoutOrigin.contains(trimmed) {
                    // "[Request interrupted by user]", as Claude Code words it under the message.
                    add(.note, "Interrupted · What should Claude do instead?", mark: "⎿")
                    return
                }
                if Rules.hiddenPrefixesWithoutOrigin.contains(where: { trimmed.hasPrefix($0) }) { return }
            }
            for tag in Rules.unwrappedTags {
                text = Self.unwrapping(tag, in: text)
            }
        }
        text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        add(kind, Self.clipped(text, to: Self.messageLimit))
    }

    // MARK: - Codex

    private mutating func codexItem(_ item: [String: Any]) {
        switch item["type"] as? String {
        case "message":
            guard let role = item["role"] as? String, role == "user" || role == "assistant",
                  let blocks = item["content"] as? [[String: Any]]
            else { return }
            agent = agent ?? .codex
            let texts = blocks.compactMap { $0["text"] as? String }
            if role == "user" {
                // Codex and its apps also send setup in the user's name.
                guard let typed = CodexUserText.typed(blocks: texts) else { return }
                if !onSidechain { run.promptAt = lineAt ?? run.promptAt }
                codexTurnPrompted = true
                add(.user, Self.clipped(typed, to: Self.messageLimit))
            } else {
                // A plan from Plan mode comes in tags; Codex's screen shows it as "Proposed Plan".
                // Memory citations are for the app; Codex's screen leaves them out.
                let text = Self.removingSpans(of: "oai-mem-citation", in: Self.unwrapping("proposed_plan", in: texts.joined(separator: "\n")))
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                if !text.isEmpty { add(.assistant, Self.clipped(text, to: Self.messageLimit)) }
            }
        case "function_call":
            agent = agent ?? .codex
            var input: Any? = item["arguments"]
            if let json = input as? String, let parsed = try? JSONSerialization.jsonObject(with: Data(json.utf8)) {
                input = parsed
            }
            let name = item["name"] as? String ?? "tool"
            // A question Codex asks shows as its titles and choices, not as JSON.
            let questions = name.hasPrefix("request_user_input") ? Self.codexQuestions(input) : nil
            add(.tool(name: name), questions ?? Self.inputSummary(input))
        case "reasoning":
            // The summary Codex shows of its reasoning ("**Reading the log**");
            // the reasoning itself is encrypted.
            let parts = ((item["summary"] as? [[String: Any]]) ?? []) + ((item["content"] as? [[String: Any]]) ?? [])
            let text = parts.compactMap { $0["text"] as? String }
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
                .joined(separator: "\n\n")
            guard !text.isEmpty else { return }
            agent = agent ?? .codex
            add(.thinking, Self.clipped(text, to: Self.messageLimit))
        case "local_shell_call":
            agent = agent ?? .codex
            add(.tool(name: "shell"), Self.inputSummary(item["action"]))
        case "custom_tool_call":
            agent = agent ?? .codex
            let name = item["name"] as? String ?? "tool"
            // Codex 0.16x runs commands as a few lines of script for its `exec`
            // tool (`tools.exec_command({cmd:"…"})`); the command is what it ran.
            if name == "exec", let code = item["input"] as? String {
                // Steps Codex logs no report for, drawn as its screen draws
                // them: a plan update, a write to a running terminal.
                let own = codexOwnSteps(code)
                let commands = Self.codexScriptCommands(code)
                // The script's row shows while its steps run, and gives way to
                // Codex's report of them, unless the script also called a tool
                // that neither reports nor is drawn here. A script of drawn
                // steps alone needs no row.
                let keeps = Self.codexScriptHasUnreportedCalls(code)
                let showsRow = keeps || own.isEmpty || commands != nil
                for entry in own { add(entry.kind, entry.text) }
                let row = entries.count
                if showsRow {
                    add(.tool(name: name), commands.map { Self.clipped($0, to: Self.toolInputLimit) } ?? Self.inputSummary(code))
                }
                if let id = item["call_id"] as? String {
                    codexScript = (id, showsRow ? row : -1, keeps, !showsRow)
                }
            } else {
                add(.tool(name: name), Self.inputSummary(item["input"]))
            }
        case "function_call_output", "custom_tool_call_output":
            agent = agent ?? .codex
            if let script = codexScript, script.callId == item["call_id"] as? String {
                codexScript = nil
                // What the script told the model; Codex's screen showed each step instead.
                if script.reported, !script.keepsRow { return }
            }
            var output: Any? = item["output"]
            var failed = false
            // The output is often a JSON string holding the text and an exit code.
            if let json = output as? String,
               let parsed = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any],
               let inner = parsed["output"] {
                output = inner
                if let code = (parsed["metadata"] as? [String: Any])?["exit_code"] as? Int { failed = code != 0 }
            }
            let text = Self.resultText(output)
            if !text.isEmpty || failed { add(.toolResult(failed: failed), text) }
        default:
            return
        }
    }

    // MARK: - Grok Build

    /// A line of Grok's `chat_history.jsonl`: the messages it sends the
    /// model, as the model takes them. The person's words come wrapped in
    /// `<user_query>`, among `user` lines of context Grok writes itself.
    private mutating func grokLine(_ line: [String: Any], type: String) {
        agent = agent ?? .grok
        switch type {
        case "user":
            let blocks = line["content"] as? [[String: Any]] ?? []
            var text = blocks.compactMap { $0["text"] as? String }.joined(separator: "\n")
            if blocks.isEmpty, let plain = line["content"] as? String { text = plain }
            let reason = line["synthetic_reason"] as? String
            if let prompt = (line["prompt_index"] as? NSNumber)?.intValue, !onSidechain {
                grokPrompts.append((prompt, entries.count))
            }
            if reason == "compaction_meta", !text.hasPrefix("<") {
                // What replaced the conversation above when it was compacted.
                addCompaction()
                compaction = (automatic: true, summary: Self.clipped(text.trimmingCharacters(in: .whitespacesAndNewlines), to: Self.messageLimit))
            } else if let typed = GrokUserText.typed(text, reason: reason, prompted: line["prompt_index"] != nil) {
                if !onSidechain { run.promptAt = lineAt ?? run.promptAt }
                add(.user, Self.clipped(typed, to: Self.messageLimit))
            } else if let note = GrokUserText.note(text, reason: reason) {
                add(.note, Self.clipped(note, to: Self.noteLimit), mark: "•")
            }
        case "assistant":
            let model = line["model_id"] as? String
            if let model, !model.isEmpty { run.model = model }
            if let effort = line["reasoning_effort"] as? String, !effort.isEmpty { run.effort = effort }
            let text = ((line["content"] as? String) ?? Self.resultText(line["content"]))
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if !text.isEmpty {
                pendingReply = SessionTranscript.Entry.Reply(at: lineAt, model: model)
                add(.assistant, Self.clipped(text, to: Self.messageLimit))
            }
            for call in line["tool_calls"] as? [[String: Any]] ?? [] {
                var input: Any? = call["arguments"]
                if let json = input as? String, let parsed = try? JSONSerialization.jsonObject(with: Data(json.utf8)) {
                    input = parsed
                }
                let name = call["name"] as? String ?? "tool"
                add(.tool(name: Self.grokToolName(name)), Self.grokToolInput(name: name, input: input))
            }
        case "reasoning":
            // Grok keeps its reasoning encrypted; the summary is what it shows.
            let parts = (line["summary"] as? [[String: Any]]) ?? []
            let text = parts.compactMap { $0["text"] as? String }
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
                .joined(separator: "\n\n")
            if !text.isEmpty { add(.thinking, Self.clipped(text, to: Self.messageLimit)) }
        case "tool_result":
            var text = Self.resultText(line["content"])
            var failed = false
            // A command's result starts with its exit code: `exit: 0`.
            if text.hasPrefix("exit: ") {
                let first = text.prefix { !$0.isNewline }
                if let code = Int(first.dropFirst("exit: ".count).trimmingCharacters(in: .whitespaces)) {
                    failed = code != 0
                    text = String(text.dropFirst(first.count)).trimmingCharacters(in: .newlines)
                }
            }
            if !text.isEmpty || failed { add(.toolResult(failed: failed), text) }
        case "backend_tool_call":
            // A search the model ran on xAI's side.
            let kind = line["kind"] as? [String: Any] ?? [:]
            let action = kind["action"] as? [String: Any] ?? [:]
            let query = action["query"] as? String ?? ""
            add(.tool(name: (kind["tool_type"] as? String) ?? "web_search"), query)
        default:
            return
        }
    }

    /// The word a Grok row starts with: "Ran" for a command, as its screen
    /// says; other tools by their own names.
    static func grokToolName(_ name: String) -> String {
        name == "run_terminal_command" ? "Ran" : name
    }

    static func grokToolInput(name: String, input: Any?) -> String {
        guard let fields = input as? [String: Any] else { return inputSummary(input) }
        func text(_ key: String) -> String? {
            guard let value = fields[key] as? String, !value.isEmpty else { return nil }
            return whole(value)
        }
        switch name {
        case "read_file":
            guard var shown = text("target_file") else { break }
            let offset = (fields["offset"] as? NSNumber)?.intValue
            let limit = (fields["limit"] as? NSNumber)?.intValue
            if offset != nil || limit != nil {
                let first = offset ?? 1
                shown += " · " + (limit.map { "lines \(first)-\(first + $0 - 1)" } ?? "from line \(first)")
            }
            return shown
        case "grep":
            guard let pattern = text("pattern") else { break }
            let place = [text("path"), text("glob")].compactMap { $0 }.joined(separator: " ")
            return place.isEmpty ? pattern : pattern + " · " + place
        case "list_dir":
            if let folder = text("target_directory") { return folder }
        case "spawn_subagent":
            if let description = text("description") {
                return text("prompt").map { description + "\n\nPrompt:\n" + $0 } ?? description
            }
        case "get_command_or_subagent_output":
            if let ids = fields["task_ids"] as? [String], !ids.isEmpty { return ids.joined(separator: ", ") }
        case "use_tool":
            if let tool = text("tool_name") { return tool }
        case "kill_command_or_subagent":
            if let id = text("task_id") { return id }
        default:
            break
        }
        return inputSummary(fields)
    }

    // MARK: - Antigravity CLI

    static let agyStepTypes: Set<String> = [
        "USER_INPUT", "PLANNER_RESPONSE", "GENERIC", "SYSTEM_MESSAGE", "ERROR_MESSAGE", "CHECKPOINT",
    ]

    /// A step of an Antigravity CLI conversation, as its
    /// `transcript_full.jsonl` keeps it: what was asked, what the model said
    /// and called, what each call gave back.
    private mutating func agyStep(_ step: [String: Any], type: String) {
        agent = agent ?? .antigravity
        switch type {
        case "USER_INPUT":
            guard let typed = AgyUserText.typed(step["content"] as? String ?? "") else { return }
            if !onSidechain { run.promptAt = lineAt ?? run.promptAt }
            add(.user, Self.clipped(typed, to: Self.messageLimit))
        case "PLANNER_RESPONSE":
            let model = step["model"] as? String
            if let model, !model.isEmpty { run.model = model }
            if let thinking = (step["thinking"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !thinking.isEmpty {
                add(.thinking, Self.clipped(thinking, to: Self.messageLimit))
            }
            if let text = (step["content"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty {
                pendingReply = SessionTranscript.Entry.Reply(at: lineAt, model: model)
                add(.assistant, Self.clipped(text, to: Self.messageLimit))
            }
            for call in step["tool_calls"] as? [[String: Any]] ?? [] {
                let name = call["name"] as? String ?? "tool"
                add(.tool(name: Self.agyToolName(name)), Self.agyToolInput(name: name, input: call["args"]))
            }
        case "GENERIC":
            // A call's result; the CLI heads a command's with its times.
            var failed = (step["status"] as? String) == "ERROR"
            var text = Self.resultText(step["content"]).split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
                .filter { !$0.hasPrefix("Created At: ") && !$0.hasPrefix("Completed At: ") }
                .joined(separator: "\n")
                .replacingOccurrences(of: "\r", with: "")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if let code = Self.agyExitCode(text) { failed = failed || code != 0 }
            if let error = (step["error"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !error.isEmpty {
                failed = true
                text = text.isEmpty ? error : text + "\n" + error
            }
            if !text.isEmpty || failed { add(.toolResult(failed: failed), Self.clipped(text, to: Self.toolResultLimit)) }
        case "ERROR_MESSAGE":
            // An API error the CLI shows and retries ("No capacity available…").
            guard let error = (step["error"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !error.isEmpty else { return }
            add(.note, Self.clipped(error, to: Self.noteLimit), mark: "⚠")
        case "CHECKPOINT":
            // The summary a compaction left in place of the conversation above.
            let summary = (step["content"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            addCompaction()
            compaction = (automatic: true, summary: Self.clipped(summary, to: Self.messageLimit))
        default:
            // SYSTEM_MESSAGE: notes the CLI writes for the model alone.
            return
        }
    }

    /// "Ran" for a command, as the CLI's screen says (`● Ran (ls -la)`);
    /// other tools by their own names.
    static func agyToolName(_ name: String) -> String {
        name == "run_command" ? "Ran" : name
    }

    static func agyToolInput(name: String, input: Any?) -> String {
        guard let fields = input as? [String: Any] else { return inputSummary(input) }
        func text(_ key: String) -> String? {
            guard let value = fields[key] as? String, !value.isEmpty else { return nil }
            return whole(value)
        }
        switch name {
        case "run_command":
            if let command = text("CommandLine") { return command }
        case "view_file", "read_file":
            guard var shown = text("AbsolutePath") ?? text("Path") else { break }
            if let first = (fields["StartLine"] as? NSNumber)?.intValue, let last = (fields["EndLine"] as? NSNumber)?.intValue {
                shown += " · lines \(first)-\(last)"
            }
            return shown
        case "replace_file_content", "write_to_file", "write_file":
            if let file = text("TargetFile") ?? text("Path") { return file }
        case "grep_search":
            if let query = text("Query") { return text("SearchPath").map { query + " · " + $0 } ?? query }
        case "find_by_name":
            if let pattern = text("Pattern") { return text("SearchDirectory").map { pattern + " · " + $0 } ?? pattern }
        case "list_dir":
            if let folder = text("DirectoryPath") { return folder }
        case "search_web":
            if let query = text("query") { return query }
        default:
            break
        }
        // What the model said the call is for, when nothing else says it.
        var rest = fields
        for key in ["toolAction", "WaitMsBeforeAsync"] { rest[key] = nil }
        if let summary = text("toolSummary"), rest.count <= 2 { return summary }
        rest["toolSummary"] = nil
        return inputSummary(rest)
    }

    /// The code in "Command exited with code 2."
    static func agyExitCode(_ text: String) -> Int? {
        guard let range = text.range(of: "Command exited with code ") else { return nil }
        let digits = text[range.upperBound...].prefix { $0.isNumber || $0 == "-" }
        return Int(digits)
    }

    // MARK: - What Codex prints

    /// A step of a Codex turn as Codex reports it (`item_completed`, 0.14x
    /// on), drawn as its screen draws it: "Ran", "Explored", "Edited",
    /// "Viewed Image", "Searched", "Called", a sub-agent's progress.
    private mutating func codexReported(_ item: [String: Any]) {
        let shown: [SessionTranscript.Entry]
        switch item["type"] as? String {
        case "CommandExecution":
            if let process = item["process_id"] as? String, let command = item["command"] as? [String] {
                codexTerminals[process] = command.count == 3 && command[1].hasPrefix("-") ? command[2] : command.joined(separator: " ")
            }
            shown = Self.codexCommand(item)
        case "FileChange": shown = Self.codexFileChange(item)
        case "ImageView":
            shown = [.init(kind: .tool(name: "Viewed Image"), text: Self.localPath(item["path"] as? String ?? ""))]
        case "WebSearch": shown = Self.codexSearch(item)
        case "Extension" where item["kind"] as? String == "web.search": shown = Self.codexSearch(item)
        case "McpToolCall": shown = Self.codexToolCall(item)
        case "SubAgentActivity":
            guard let path = item["agent_path"] as? String else { return }
            let said = ["started": "Started", "interacted": "Interacted with", "completed": "Completed", "interrupted": "Interrupted"]
            shown = [.init(kind: .note, text: "\(said[item["kind"] as? String ?? ""] ?? "Updated") `\(path)`", mark: "•")]
        case "CollabAgentToolCall" where item["tool"] as? String == "wait":
            let states = (item["agents_states"] as? [String: Any] ?? [:]).sorted { $0.key < $1.key }.map { key, value in
                let state = (value as? [String: Any])?["status"] as? String ?? (value as? String) ?? ""
                return "\(key): \(state)"
            }
            shown = [.init(kind: .note, text: (["Finished waiting"] + states).joined(separator: "\n"), mark: "•")]
        default:
            return
        }
        guard !shown.isEmpty else { return }
        agent = agent ?? .codex
        if var script = codexScript, !script.reported {
            script.reported = true
            codexScript = script
            if !script.keepsRow, script.row >= 0, script.row < entries.count, case .tool("exec") = entries[script.row].kind {
                entries.remove(at: script.row)
            }
        }
        for entry in shown { add(entry.kind, entry.text, mark: entry.mark) }
    }

    /// Tools whose steps Codex reports, or that are drawn here from the
    /// script; a script calling any other keeps its row as well.
    private static let reportedScriptTools = [
        "exec_command", "apply_patch", "view_image", "web__run", "clock__sleep", "update_plan", "write_stdin",
    ]

    /// A plan update ("Updated Plan", its note and steps ✔/□) and writes to
    /// a running terminal ("↳ Interacted with background terminal · cmd",
    /// "Waited for background terminal" when nothing was sent), from the script.
    private func codexOwnSteps(_ code: String) -> [SessionTranscript.Entry] {
        var out: [SessionTranscript.Entry] = []
        let string = #""[^"\\]*+(?:\\.[^"\\]*+)*+""#
        func literal(_ text: Substring) -> String {
            (try? JSONSerialization.jsonObject(with: Data(text.utf8), options: .fragmentsAllowed)) as? String ?? ""
        }
        if code.contains("update_plan"),
           let step = try? NSRegularExpression(pattern: #""?step"?\s*:\s*("# + string + #")\s*,\s*"?status"?\s*:\s*"(\w+)""#) {
            let range = NSRange(code.startIndex..., in: code)
            let steps = step.matches(in: code, range: range).compactMap { match -> String? in
                guard let text = Range(match.range(at: 1), in: code), let status = Range(match.range(at: 2), in: code) else { return nil }
                return (code[status] == "completed" ? "✔ " : "□ ") + literal(code[text])
            }
            var lines: [String] = []
            if let note = try? NSRegularExpression(pattern: #""?explanation"?\s*:\s*("# + string + #")"#),
               let match = note.firstMatch(in: code, range: range), let text = Range(match.range(at: 1), in: code) {
                let said = literal(code[text])
                if !said.isEmpty { lines.append(said) }
            }
            lines += steps.isEmpty ? ["(no steps provided)"] : steps
            out.append(.init(kind: .tool(name: "Updated Plan"), text: lines.joined(separator: "\n")))
        }
        if code.contains("write_stdin"),
           let call = try? NSRegularExpression(pattern: #"write_stdin\(\s*\{([^{}]*)\}"#) {
            for match in call.matches(in: code, range: NSRange(code.startIndex..., in: code)) {
                guard let body = Range(match.range(at: 1), in: code) else { continue }
                let fields = String(code[body])
                func field(_ key: String) -> String? {
                    guard let regex = try? NSRegularExpression(pattern: #""?"# + key + #""?\s*:\s*("# + string + #"|\d+)"#),
                          let found = regex.firstMatch(in: fields, range: NSRange(fields.startIndex..., in: fields)),
                          let value = Range(found.range(at: 1), in: fields)
                    else { return nil }
                    let raw = fields[value]
                    return raw.hasPrefix("\"") ? literal(raw) : String(raw)
                }
                let chars = field("chars") ?? ""
                let command = field("session_id").flatMap { codexTerminals[$0] }
                let name = chars.isEmpty ? "Waited for background terminal" : "Interacted with background terminal"
                out.append(.init(kind: .tool(name: name), text: [command, chars.isEmpty ? nil : chars].compactMap { $0 }.joined(separator: "\n")))
            }
        }
        return out
    }

    static func codexScriptHasUnreportedCalls(_ code: String) -> Bool {
        guard let regex = try? NSRegularExpression(pattern: #"tools\.(\w+)\s*\("#) else { return false }
        let names = regex.matches(in: code, range: NSRange(code.startIndex..., in: code)).compactMap {
            Range($0.range(at: 1), in: code).map { String(code[$0]) }
        }
        return names.contains { !reportedScriptTools.contains($0) && !$0.hasPrefix("mcp__") }
    }

    /// Codex's usage warnings for one reading of its limits: past 75% used
    /// (50% on a Plus or Team plan's 5h window), then 90% and 95%, once each;
    /// none once a limit is reached, or when credits pay for more.
    private mutating func codexLimitWarnings(_ limits: [String: Any]) -> [String] {
        guard (limits["limit_id"] as? String ?? "codex") == "codex",
              (limits["credits"] as? [String: Any])?["has_credits"] as? Bool != true
        else { return [] }
        let plan = limits["plan_type"] as? String
        let thresholds = [50.0, 75.0, 90.0, 95.0]
        func window(_ key: String) -> (used: Double, minutes: Int?)? {
            guard let window = limits[key] as? [String: Any], let used = (window["used_percent"] as? NSNumber)?.doubleValue else { return nil }
            return (used, (window["window_minutes"] as? NSNumber)?.intValue)
        }
        let primary = window("primary"), secondary = window("secondary")
        if primary?.used == 100 || secondary?.used == 100 { return [] }
        func near(_ minutes: Int, _ expected: Int) -> Bool {
            Double(minutes) >= Double(expected) * 0.95 && Double(minutes) <= Double(expected) * 1.05
        }
        func label(_ minutes: Int?, secondary: Bool) -> String {
            guard let minutes else { return secondary ? "secondary usage" : "usage" }
            for (expected, name) in [(300, "5h"), (1440, "daily"), (10080, "weekly"), (43200, "monthly"), (525_600, "annual")]
            where near(minutes, expected) { return name }
            return secondary ? "secondary usage" : "usage"
        }
        func warn(_ window: (used: Double, minutes: Int?)?, _ index: inout Int, secondary: Bool) -> String? {
            guard let window else { return nil }
            let floor = ["plus", "team"].contains(plan ?? "") && window.minutes.map { near($0, 300) } == true ? 50.0 : 75.0
            var highest: Double?
            while index < thresholds.count, window.used >= thresholds[index] {
                if thresholds[index] >= floor { highest = thresholds[index] }
                index += 1
            }
            return highest.map {
                "Heads up, you have less than \(Int(100 - $0))% of your \(label(window.minutes, secondary: secondary)) limit left. Run /status for a breakdown."
            }
        }
        var out: [String] = []
        if let warning = warn(secondary, &codexLimitWarned.secondary, secondary: true) { out.append(warning) }
        if let warning = warn(primary, &codexLimitWarned.primary, secondary: false) { out.append(warning) }
        return out
    }

    /// `file:///a/b` → `/a/b`.
    private static func localPath(_ text: String) -> String {
        text.hasPrefix("file://") ? (URL(string: text)?.path ?? String(text.dropFirst(7))) : text
    }

    /// "1m 50s", "41s", "<1s", as Codex writes how long a turn took.
    static func codexElapsed(_ seconds: Int) -> String {
        let hours = seconds / 3600, minutes = (seconds % 3600) / 60, rest = seconds % 60
        if hours > 0 { return "\(hours)h \(minutes)m \(rest)s" }
        if minutes > 0 { return "\(minutes)m \(rest)s" }
        return rest == 0 ? "<1s" : "\(rest)s"
    }

    /// "0ms", "2.47s", "1m 05s", as Codex writes how long a command ran.
    static func codexDuration(_ ms: Int) -> String {
        if ms < 1000 { return "\(ms)ms" }
        if ms < 60_000 { return String(format: "%.2fs", Double(ms) / 1000) }
        return "\(ms / 60_000)m " + String(format: "%02ds", (ms % 60_000) / 1000)
    }

    private static func milliseconds(_ duration: Any?) -> Int? {
        if let number = duration as? NSNumber { return number.intValue }
        guard let parts = duration as? [String: Any] else { return nil }
        let secs = (parts["secs"] as? NSNumber)?.intValue ?? 0
        let nanos = (parts["nanos"] as? NSNumber)?.intValue ?? 0
        return secs * 1000 + nanos / 1_000_000
    }

    /// A command: "Ran" and what ran, or "Explored" and what it read, then
    /// its output and "✓ • 2.47s" / "✗ (1) • 0ms", as Codex's transcript ends it.
    static func codexCommand(_ item: [String: Any]) -> [SessionTranscript.Entry] {
        let command = item["command"] as? [String] ?? []
        let script = command.count == 3 && command[1].hasPrefix("-") ? command[2] : command.joined(separator: " ")
        let parsed = item["parsed_cmd"] as? [[String: Any]] ?? []
        let exploring = !parsed.isEmpty && parsed.allSatisfy { ["read", "search", "list_files"].contains($0["type"] as? String ?? "") }
        let call: SessionTranscript.Entry
        if exploring {
            let steps = parsed.map { step -> String in
                switch step["type"] as? String {
                case "read": return "Read " + (step["name"] as? String ?? step["path"] as? String ?? "")
                case "search":
                    let query = step["query"] as? String ?? ""
                    let path = step["path"] as? String
                    return "Search " + query + (path.map { " in " + $0 } ?? "")
                default: return "List " + (step["path"] as? String ?? ".")
                }
            }
            call = .init(kind: .tool(name: "Explored"), text: steps.joined(separator: "\n"))
        } else {
            call = .init(kind: .tool(name: "Ran"), text: whole(script))
        }
        let code = (item["exit_code"] as? NSNumber)?.intValue
        let failed = (code ?? 0) != 0 || item["status"] as? String == "failed"
        var result = ((item["aggregated_output"] as? String) ?? (item["formatted_output"] as? String) ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let duration = milliseconds(item["duration"])
        if duration != nil || failed {
            let mark = failed ? "✗ (\(code ?? 1))" : "✓"
            result += (result.isEmpty ? "" : "\n") + mark + (duration.map { " • " + codexDuration($0) } ?? "")
        }
        return [call, .init(kind: .toolResult(failed: failed), text: clipped(result, to: toolResultLimit))]
    }

    /// A patch: "Edited 2 files (+5 -1)" or "Added a.txt (+3 -0)", and each
    /// file's diff, numbered.
    static func codexFileChange(_ item: [String: Any]) -> [SessionTranscript.Entry] {
        let changes = (item["changes"] as? [String: Any] ?? [:]).sorted { $0.key < $1.key }
        guard !changes.isEmpty else { return [] }
        var added = 0, removed = 0
        var bodies: [String] = []
        var kinds: Set<String> = []
        for (path, raw) in changes {
            guard let change = raw as? [String: Any] else { continue }
            let kind = change["type"] as? String ?? "update"
            kinds.insert(kind)
            var hunks: [[String: Any]]
            switch kind {
            case "add", "delete":
                var lines = (change["content"] as? String ?? "").components(separatedBy: "\n")
                if lines.last == "" { lines.removeLast() }
                let sign = kind == "add" ? "+" : "-"
                hunks = [["oldStart": 1, "newStart": 1, "lines": lines.map { sign + $0 }]]
            default:
                hunks = unifiedHunks(change["unified_diff"] as? String ?? "")
            }
            let lines = hunks.flatMap { $0["lines"] as? [String] ?? [] }
            let plus = lines.filter { $0.hasPrefix("+") }.count, minus = lines.filter { $0.hasPrefix("-") }.count
            added += plus
            removed += minus
            let moved = (change["move_path"] as? String).map { " → " + $0 } ?? ""
            let body = diff(hunks).split(separator: "\n", omittingEmptySubsequences: false).dropFirst().joined(separator: "\n")
            bodies.append("\(path)\(moved) (+\(plus) -\(minus))" + (body.isEmpty ? "" : "\n" + body))
        }
        let verb = kinds == ["add"] ? "Added" : kinds == ["delete"] ? "Deleted" : "Edited"
        let paths = changes.map(\.key).joined(separator: "\n")
        let failed = item["status"] as? String == "failed"
        let summary = changes.count == 1 ? nil : "\(changes.count) files (+\(added) -\(removed))"
        return [
            .init(kind: .tool(name: verb), text: summary.map { $0 + "\n" + paths } ?? paths),
            .init(kind: .toolResult(failed: failed), text: clipped(bodies.joined(separator: "\n\n"), to: toolResultLimit)),
        ]
    }

    /// `@@ -27,2 +27,4 @@` hunks of a unified diff, as structured patch hunks.
    static func unifiedHunks(_ text: String) -> [[String: Any]] {
        var hunks: [[String: Any]] = []
        var lines: [String] = []
        var start: (old: Int, new: Int)?
        func flush() {
            if let start { hunks.append(["oldStart": start.old, "newStart": start.new, "lines": lines]) }
            lines = []
        }
        for line in text.components(separatedBy: "\n") {
            if line.hasPrefix("@@") {
                flush()
                let numbers = line.split(separator: " ").dropFirst().prefix(2).map { part in
                    Int(part.dropFirst().split(separator: ",").first ?? "") ?? 1
                }
                start = (numbers.first ?? 1, numbers.count > 1 ? numbers[1] : 1)
            } else if start != nil, !line.isEmpty {
                lines.append(line)
            }
        }
        flush()
        return hunks
    }

    /// "Searched the web" and the query, "Opened" and the page, as Codex
    /// heads a search.
    static func codexSearch(_ item: [String: Any]) -> [SessionTranscript.Entry] {
        let action = item["action"] as? [String: Any] ?? [:]
        let query = item["query"] as? String ?? ""
        switch action["type"] as? String {
        case "open_page":
            let url = action["url"] as? String ?? query
            return [.init(kind: .tool(name: url.isEmpty ? "Opened page" : "Opened"), text: url)]
        case "find_in_page":
            let pattern = action["pattern"] as? String ?? ""
            return [.init(kind: .tool(name: pattern.isEmpty ? "Searched page" : "Searched for"), text: pattern)]
        default:
            let queries = (action["queries"] as? [String]) ?? []
            let detail = queries.count > 1 ? queries.joined(separator: " · ") : ((action["query"] as? String) ?? query)
            return [.init(kind: .tool(name: "Searched the web"), text: detail)]
        }
    }

    /// "Called server.tool({args})" and what it returned.
    static func codexToolCall(_ item: [String: Any]) -> [SessionTranscript.Entry] {
        let server = item["server"] as? String ?? ""
        let tool = item["tool"] as? String ?? "tool"
        var arguments = ""
        if let args = item["arguments"], !(args is NSNull),
           let data = try? JSONSerialization.data(withJSONObject: args, options: [.sortedKeys, .fragmentsAllowed]),
           let json = String(data: data, encoding: .utf8) {
            arguments = json
        }
        let failed = item["status"] as? String == "failed" || ((item["result"] as? [String: Any])?["isError"] as? Bool == true)
        var result = resultText((item["result"] as? [String: Any])?["content"])
        if let error = item["error"] as? String ?? (item["error"] as? [String: Any])?["message"] as? String, !error.isEmpty {
            result = result.isEmpty ? error : result + "\n" + error
        }
        let name = server.isEmpty ? tool : server + "." + tool
        return [
            .init(kind: .tool(name: "Called"), text: whole(name + "(" + arguments + ")")),
            .init(kind: .toolResult(failed: failed), text: result),
        ].filter { if case .toolResult(false) = $0.kind { return !$0.text.isEmpty } else { return true } }
    }

    /// The questions Codex asks, with their choices, as its screen lists them.
    static func codexQuestions(_ input: Any?) -> String? {
        guard let questions = (input as? [String: Any])?["questions"] as? [[String: Any]], !questions.isEmpty else { return nil }
        return questions.map { question in
            let title = (question["question"] as? String) ?? (question["header"] as? String) ?? ""
            let options = (question["options"] as? [[String: Any]] ?? []).compactMap { option -> String? in
                guard let label = option["label"] as? String else { return nil }
                let description = (option["description"] as? String).flatMap { $0.isEmpty ? nil : " — " + $0 } ?? ""
                return "- " + label + description
            }
            return ([title] + options).joined(separator: "\n")
        }.joined(separator: "\n\n")
    }

    // MARK: - What Claude Code prints

    /// The verb of the line that ends a turn: one of eight, picked by the
    /// line's id the way Claude Code picks it (a Java string hash).
    static func turnVerb(_ uuid: String) -> String {
        let verbs = ["Baked", "Brewed", "Churned", "Cogitated", "Cooked", "Crunched", "Sautéed", "Worked"]
        var hash: Int32 = 0
        for unit in uuid.utf16 { hash = hash &* 31 &+ Int32(unit) }
        return verbs[Int(UInt32(bitPattern: hash) % UInt32(verbs.count))]
    }

    /// A span of time as Claude Code writes it: "5s", "1m 2s", "1h 2m 5s", "2d 3h 4m".
    static func duration(_ ms: Double) -> String {
        if ms < 60_000 {
            if ms <= 0 { return "0s" }
            return "\(Int(ms / 1000))s"
        }
        var days = Int(ms / 86_400_000)
        var hours = Int(ms.truncatingRemainder(dividingBy: 86_400_000) / 3_600_000)
        var minutes = Int(ms.truncatingRemainder(dividingBy: 3_600_000) / 60_000)
        var seconds = Int((ms.truncatingRemainder(dividingBy: 60_000) / 1000).rounded())
        if seconds == 60 { seconds = 0; minutes += 1 }
        if minutes == 60 { minutes = 0; hours += 1 }
        if hours == 24 { hours = 0; days += 1 }
        if days > 0 { return "\(days)d \(hours)h \(minutes)m" }
        if hours > 0 { return "\(hours)h \(minutes)m \(seconds)s" }
        return "\(minutes)m \(seconds)s"
    }

    /// A file size as Claude Code writes it: "70 bytes", "1.2KB", "3MB".
    static func size(_ bytes: Int) -> String {
        func short(_ value: Double) -> String {
            let text = String(format: "%.1f", value)
            return text.hasSuffix(".0") ? String(text.dropLast(2)) : text
        }
        let kb = Double(bytes) / 1024
        if kb < 1 { return "\(bytes) bytes" }
        if kb < 1024 { return short(kb) + "KB" }
        let mb = kb / 1024
        if mb < 1024 { return short(mb) + "MB" }
        return short(mb / 1024) + "GB"
    }

    private static func count(_ n: Int, _ word: String) -> String {
        "\(n) \(word)\(n == 1 ? "" : "s")"
    }

    /// The mark Claude Code sets before an attachment's line: "●" for a
    /// task's status, the goal's own (◯ under way, ✔ achieved, ✘ failed),
    /// "⎿" under the line before for the rest.
    static func attachmentMark(_ attachment: [String: Any]) -> String {
        switch attachment["type"] as? String {
        case "task_status": return "●"
        case "goal_status":
            if attachment["failed"] as? Bool == true { return "✘" }
            return attachment["met"] as? Bool == true ? "✔" : "◯"
        default: return "⎿"
        }
    }

    /// The attachments `attachmentNote` shows.
    static let shownAttachmentTypes = [
        "file", "already_read_file", "directory", "compact_file_reference", "pdf_reference", "nested_memory",
        "invoked_skills", "skill_listing", "agent_listing_delta", "plan_file_reference", "mcp_resource", "task_status",
        "goal_status", "hook_blocking_error", "hook_non_blocking_error", "hook_error_during_execution",
        "hook_stopped_continuation", "hook_cancelled", "hook_system_message", "hook_permission_decision",
    ]

    /// What Claude Code prints for an attachment it shows (2.1.32x), from
    /// its renderer; nil for one it keeps for the model only (reminders,
    /// tool lists, the date), which its screen doesn't show either.
    static func attachmentNote(_ attachment: [String: Any]) -> String? {
        func string(_ key: String) -> String? {
            (attachment[key] as? String).flatMap { $0.isEmpty ? nil : $0 }
        }
        let path = string("displayPath") ?? string("filename") ?? ""
        let hook = string("hookName") ?? string("hookEvent") ?? "Hook"
        let stopEvent = ["Stop", "SubagentStop"].contains(string("hookEvent") ?? "")
        switch attachment["type"] as? String {
        case "file", "already_read_file":
            // A file named with @ in the message.
            let file = (attachment["content"] as? [String: Any])?["file"] as? [String: Any]
            let lines = (file?["numLines"] as? Int).map { " (\(count($0, "line")))" } ?? ""
            return "Read \(path)\(lines)"
        case "directory":
            return "Listed directory \(path)/"
        case "compact_file_reference":
            return "Referenced file \(path)"
        case "pdf_reference":
            let pages = (attachment["pageCount"] as? Int).map { count($0, "page") } ?? "page count unknown"
            return "Referenced PDF \(path) (\(pages))"
        case "nested_memory":
            return "Loaded \(path)"
        case "invoked_skills":
            let names = (attachment["skills"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }
            return names.isEmpty ? nil : "Skills restored (\(names.joined(separator: ", ")))"
        case "skill_listing":
            guard attachment["isInitial"] as? Bool != true, let n = attachment["skillCount"] as? Int else { return nil }
            return "\(count(n, "skill")) available"
        case "agent_listing_delta":
            guard attachment["isInitial"] as? Bool != true else { return nil }
            let builtIn = Set(attachment["builtInPluginTypes"] as? [String] ?? [])
            let added = (attachment["addedTypes"] as? [String] ?? []).filter { !builtIn.contains($0) }
            return added.isEmpty ? nil : "\(added.count) agent \(added.count == 1 ? "type" : "types") available"
        case "plan_file_reference":
            return string("planFilePath").map { "Plan file referenced (\($0))" } ?? "Plan referenced"
        case "mcp_resource":
            return "Read MCP resource \(string("name") ?? "") from \(string("server") ?? "")"
        case "task_status":
            // Background work Claude Code checked on.
            let status = string("status") ?? ""
            let said = switch status {
            case "completed": "completed in background"
            case "killed": "stopped"
            case "running": "still running in background"
            default: status
            }
            return "Task \"\(string("description") ?? string("taskId") ?? "")\" \(said)"
        case "goal_status":
            guard attachment["sentinel"] as? Bool != true else { return nil }
            let failed = attachment["failed"] as? Bool == true
            let met = attachment["met"] as? Bool == true
            var parts: [String] = []
            if met || failed {
                if let ms = (attachment["durationMs"] as? NSNumber)?.doubleValue { parts.append(mostSignificant(ms)) }
                if let turns = attachment["iterations"] as? Int { parts.append(count(turns, "turn")) }
                if let tokens = attachment["tokens"] as? Int { parts.append(compact(tokens) + " tokens") }
            }
            var lines = [(failed ? "Goal couldn't be achieved" : met ? "Goal achieved" : "Goal not yet met… continuing")
                + (parts.isEmpty ? "" : " (\(parts.joined(separator: " · ")))")]
            if let condition = string("condition") { lines.append("Goal: " + condition) }
            if let reason = string("reason") { lines.append("Reason: " + reason) }
            return lines.joined(separator: "\n")
        case "hook_blocking_error":
            guard !stopEvent else { return nil }
            let reason = ((attachment["blockingError"] as? [String: Any])?["blockingError"] as? String ?? "")
            return joinedLines(["\(hook) hook reported a problem", reason])
        case "hook_non_blocking_error":
            guard !stopEvent else { return nil }
            return joinedLines(["\(hook) hook failed", string("stderr"), string("stdout")])
        case "hook_error_during_execution":
            guard !stopEvent else { return nil }
            return joinedLines(["\(hook) hook failed", string("content")])
        case "hook_stopped_continuation":
            guard !stopEvent else { return nil }
            return joinedLines(["\(hook) hook stopped Claude", string("message")])
        case "hook_cancelled":
            guard string("hookEvent") == "UserPromptSubmit", attachment["timedOut"] as? Bool == true else { return nil }
            let command = string("command").map { " [\($0)]" } ?? ""
            let after = (attachment["timeoutMs"] as? NSNumber).map { ms in
                " after " + (ms.doubleValue < 1000 ? "\(ms.intValue)ms" : duration(ms.doubleValue))
            } ?? ""
            return "\(hook) hook\(command) timed out\(after)\nIts output was discarded. Raise the hook's \"timeout\" to allow more time."
        case "hook_system_message":
            return string("content").map { "\(hook) says: \($0)" }
        case "hook_permission_decision":
            let decision = string("decision") == "allow" ? "Allowed" : "Denied"
            return "\(decision) by \(string("hookEvent") ?? "") hook"
        default:
            return nil
        }
    }

    private static func joinedLines(_ parts: [String?]) -> String {
        parts.compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }.joined(separator: "\n")
    }

    /// "2h", "5m": the largest unit only.
    private static func mostSignificant(_ ms: Double) -> String {
        let seconds = Int(ms / 1000)
        if seconds >= 86_400 { return "\(seconds / 86_400)d" }
        if seconds >= 3600 { return "\(seconds / 3600)h" }
        if seconds >= 60 { return "\(seconds / 60)m" }
        return "\(seconds)s"
    }

    /// "5k", "1.2m": a count the way Claude Code shortens it.
    private static func compact(_ n: Int) -> String {
        func short(_ value: Double, _ unit: String) -> String {
            let text = String(format: "%.1f", value)
            return (text.hasSuffix(".0") ? String(text.dropLast(2)) : text) + unit
        }
        if n >= 1_000_000_000 { return short(Double(n) / 1e9, "b") }
        if n >= 1_000_000 { return short(Double(n) / 1e6, "m") }
        if n >= 1000 { return short(Double(n) / 1e3, "k") }
        return "\(n)"
    }

    /// Stop hooks Claude Code reports at the end of a turn: only those that
    /// failed, gave feedback or stopped it; a quiet run shows nothing.
    static func stopHookNote(_ line: [String: Any]) -> String? {
        let errors = (line["hookErrors"] as? [String] ?? []).filter { !$0.isEmpty }
        let feedback = (line["hookAdditionalContext"] as? [String] ?? []).filter { !$0.isEmpty }
        let prevented = line["preventedContinuation"] as? Bool == true
        guard !errors.isEmpty || !feedback.isEmpty || prevented else { return nil }
        let infos = line["hookInfos"] as? [[String: Any]] ?? []
        let n = line["hookCount"] as? Int ?? infos.count
        var out = ["Ran \(n) stop \(n == 1 ? "hook" : "hooks")"]
        out += infos.compactMap { $0["command"] as? String }.filter { !$0.isEmpty }
        if prevented, let reason = line["stopReason"] as? String, !reason.isEmpty { out.append(reason) }
        if !errors.isEmpty { out.append("Stop hook reported a problem") }
        out += errors
        out += feedback.map { "Stop hook feedback: " + $0 }
        return out.joined(separator: "\n")
    }

    /// What an advisor call came to: Claude Code can't read the advice either.
    static func advisorResult(_ content: Any?) -> (text: String, failed: Bool)? {
        guard let content = content as? [String: Any] else { return nil }
        switch content["type"] as? String {
        case "advisor_tool_result_error":
            let code = content["error_code"] as? String
            return ("Advisor unavailable" + (code.map { " (\($0))" } ?? ""), true)
        case "advisor_declined_result":
            return ("Advisor declined to advise on this request", false)
        default:
            return ("Advisor has reviewed the conversation and will apply the feedback", false)
        }
    }

    /// Tools whose result Claude Code draws from the call: the change an
    /// edit made, the lines written.
    static let shownResultTools: Set<String> = ["Edit", "MultiEdit", "Write"]

    /// The name of Claude Code's built-in agent that fetches web pages, which
    /// stands in for `WebFetch` where a session has no such tool of its own.
    static let webFetchAgent = "web-fetch"

    /// What Claude Code calls a call to its web-fetch agent: its main view
    /// draws one as it draws a fetch, "● Fetch(https://…)", on a line of its
    /// own (2.1.335).
    static let webFetchName = "Fetch"

    /// The start of the notes Claude Code adds after an agent's report.
    static let harnessNote = "[Harness note, not part of the agent's report: "

    /// Whether a call is to Claude Code's web-fetch agent.
    static func isWebFetch(name: String, input: Any?) -> Bool {
        (name == "Agent" || name == "Task") && (input as? [String: Any])?["subagent_type"] as? String == webFetchAgent
    }

    /// The first web address in `text`, as Claude Code picks one to name a
    /// fetch by: from "http://" or "https://" up to a space, a quote, an
    /// angle bracket, a backslash, "…" or a control character, less the
    /// punctuation that ends a sentence and a closing bracket opened before
    /// the address.
    static func firstURL(_ text: String) -> String? {
        let scalars = Array(text.unicodeScalars)
        // JavaScript's `\s`, which the CLI's pattern stops at, and the rest.
        func stops(_ c: Unicode.Scalar) -> Bool {
            switch c.value {
            case 0...0x20, 0xA0, 0x1680, 0x2000...0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000, 0xFEFF:
                return true
            default:
                return "\"'<>\\…".unicodeScalars.contains(c)
            }
        }
        func at(_ index: Int, _ word: String) -> Bool {
            let word = Array(word.unicodeScalars)
            return index + word.count <= scalars.count && Array(scalars[index..<index + word.count]) == word
        }
        var start = 0
        while start + 4 <= scalars.count {
            if at(start, "http") {
                let after: Int? = at(start + 4, "s://") ? start + 8 : at(start + 4, "://") ? start + 7 : nil
                if let after {
                    var end = after
                    while end < scalars.count, !stops(scalars[end]) { end += 1 }
                    if end > after {
                        var url = String.UnicodeScalarView()
                        url.append(contentsOf: scalars[start..<end])
                        return urlWithoutTrail(String(url))
                    }
                }
            }
            start += 1
        }
        return nil
    }

    /// An address without the "." or ")" after it that belongs to the words
    /// around it.
    private static func urlWithoutTrail(_ url: String) -> String {
        var url = Array(url.unicodeScalars)
        while let last = url.last {
            if ".,;:!?".unicodeScalars.contains(last) {
                url.removeLast()
                continue
            }
            let open: Unicode.Scalar
            switch last {
            case ")": open = "("
            case "]": open = "["
            case "}": open = "{"
            default: return String(String.UnicodeScalarView(url))
            }
            let opened = url.filter { $0 == open }.count
            let closed = url.filter { $0 == last }.count
            if closed <= opened { break }
            url.removeLast()
        }
        return String(String.UnicodeScalarView(url))
    }

    /// The address Claude Code's main view names a call to its web-fetch
    /// agent by: the first in its prompt, else in its description. Without
    /// one it shows the description, as for any agent.
    private static func webFetchURL(_ fields: [String: Any]) -> String? {
        let given = { (key: String) in (fields[key] as? String).flatMap { $0.isEmpty ? nil : $0 } }
        return given("prompt").flatMap(firstURL) ?? given("description").flatMap(firstURL)
    }

    /// What Claude Code's main view shows under a call to its web-fetch agent
    /// once it has come back: "Received 5.5KB", the size of the agent's report
    /// without the notes Claude Code adds after it, or "Fetching in
    /// background" for one sent there. Nil for one that failed, whose error
    /// shows.
    static func webFetchResult(_ result: Any?) -> String? {
        guard let result = result as? [String: Any] else { return nil }
        switch result["status"] as? String {
        case "async_launched": return "Fetching in background"
        case "completed": break
        default: return nil
        }
        guard let content = result["content"] as? [[String: Any]] else { return nil }
        var parts = content.compactMap { $0["text"] as? String }
        // The note on files saved, and the one on a report cut short before it.
        if let last = parts.last, last.hasPrefix(harnessNote + "WebFetch saved ") {
            parts.removeLast()
            if let last = parts.last, last.hasPrefix(harnessNote) { parts.removeLast() }
        }
        return "Received " + size(parts.reduce(0) { $0 + $1.utf8.count })
    }

    /// A tool call's input as its row keeps it: the argument that says what
    /// it did, with what Claude Code shows beside it in its detailed view
    /// (a Read's lines, a Fetch's prompt). A call to the web-fetch agent puts
    /// the address its line shows first, then what an agent's row keeps.
    static func toolInput(name: String, input: Any?) -> String {
        let agent = agentInput(name: name, input: input)
        guard isWebFetch(name: name, input: input), let fields = input as? [String: Any],
              let url = webFetchURL(fields) else { return agent }
        return agent.isEmpty ? url : url + "\n" + agent
    }

    private static func agentInput(name: String, input: Any?) -> String {
        var text = inputSummary(input)
        guard let fields = input as? [String: Any] else { return text }
        switch name {
        case "Read":
            let offset = (fields["offset"] as? NSNumber)?.intValue
            let limit = (fields["limit"] as? NSNumber)?.intValue
            if let pages = fields["pages"] as? String, !pages.isEmpty {
                text += " · pages " + pages
            } else if offset != nil || limit != nil {
                let first = offset ?? 1
                text += " · " + (limit.map { "lines \(first)-\(first + $0 - 1)" } ?? "from line \(first)")
            }
        case "WebFetch":
            if let prompt = fields["prompt"] as? String, !prompt.isEmpty, !text.isEmpty {
                text += "\n" + whole(prompt)
            }
        case "Agent", "Task":
            // Its ctrl+o view shows the whole prompt under the description.
            if let prompt = fields["prompt"] as? String, !prompt.isEmpty, !text.isEmpty, text != whole(prompt) {
                text += "\n\nPrompt:\n" + whole(prompt)
            }
        default:
            break
        }
        return text
    }

    /// What Claude Code shows under a call in place of what the model was
    /// told: an edit's diff ("Added 1 line, removed 1 line"), the lines a
    /// Write wrote, the size of an image or PDF read. Nil keeps the output.
    static func shownResult(call: ShownCall?, result: Any?, text: String) -> String? {
        let result = result as? [String: Any]
        if text.isEmpty, let result, let file = result["file"] as? [String: Any] {
            switch result["type"] as? String {
            case "image": return "Read image (\(size((file["originalSize"] as? NSNumber)?.intValue ?? 0)))"
            case "pdf": return "Read PDF (\(size((file["originalSize"] as? NSNumber)?.intValue ?? 0)))"
            default: break
            }
        }
        if let result, result["status"] as? String == "completed", let uses = (result["totalToolUseCount"] as? NSNumber)?.intValue {
            // A subagent's end: "Done (5 tool uses · 45.8k tokens · 27s)", then what it said.
            var parts = [count(uses, "tool use")]
            if let tokens = (result["totalTokens"] as? NSNumber)?.intValue { parts.append(compact(tokens) + " tokens") }
            if let ms = (result["totalDurationMs"] as? NSNumber)?.doubleValue { parts.append(duration(ms)) }
            return "Done (" + parts.joined(separator: " · ") + ")" + (text.isEmpty ? "" : "\n\n" + text)
        }
        // Without the call (a line read alone, as search reads it), the
        // result says what it was: a patch, or a file created.
        guard let call = call ?? result.flatMap(Self.callFromResult) else { return nil }
        let hunks = (result?["structuredPatch"] as? [[String: Any]]) ?? []
        switch call.name {
        case "Write" where hunks.isEmpty:
            let content = (result?["content"] as? String) ?? call.input["content"] ?? ""
            let path = call.input["file_path"] ?? (result?["filePath"] as? String) ?? ""
            var lines = content.components(separatedBy: "\n")
            if lines.last == "" { lines.removeLast() }
            let width = String(lines.count).count
            let numbered = lines.enumerated().map { String(repeating: " ", count: width - String($0.offset + 1).count) + "\($0.offset + 1) \($0.element)" }
            return (["Wrote \(count(lines.count, "line")) to \(path)"] + numbered).joined(separator: "\n")
        default:
            if !hunks.isEmpty { return diff(hunks) }
            // Older logs keep no patch: the strings the edit swapped.
            guard let old = call.input["old_string"] ?? call.input["old_str"],
                  let new = call.input["new_string"] ?? call.input["new_str"]
            else { return nil }
            let removed = old.isEmpty ? [] : old.components(separatedBy: "\n")
            let added = new.isEmpty ? [] : new.components(separatedBy: "\n")
            return ([changeSummary(added: added.count, removed: removed.count)]
                + removed.map { "-" + $0 } + added.map { "+" + $0 }).joined(separator: "\n")
        }
    }

    /// The edit or write a `toolUseResult` came from, when it says.
    private static func callFromResult(_ result: [String: Any]) -> ShownCall? {
        let path = result["filePath"] as? String ?? ""
        if result["type"] as? String == "create", let content = result["content"] as? String {
            return ShownCall(name: "Write", input: ["file_path": path, "content": content])
        }
        let patched = !((result["structuredPatch"] as? [Any]) ?? []).isEmpty
        if patched || result["oldString"] is String {
            var input = ["file_path": path]
            input["old_string"] = result["oldString"] as? String
            input["new_string"] = result["newString"] as? String
            return ShownCall(name: "Edit", input: input)
        }
        return nil
    }

    /// "Added 1 line, removed 1 line".
    private static func changeSummary(added: Int, removed: Int) -> String {
        var parts: [String] = []
        if added > 0 { parts.append("Added \(count(added, "line"))") }
        if removed > 0 { parts.append((parts.isEmpty ? "Removed " : "removed ") + count(removed, "line")) }
        return parts.isEmpty ? "No changes" : parts.joined(separator: ", ")
    }

    /// A structured patch as Claude Code draws it: each line numbered,
    /// "-" for a line taken out, "+" for one put in, "…" between hunks.
    static func diff(_ hunks: [[String: Any]]) -> String {
        var rows: [(number: Int, sign: String, text: String)] = []
        var added = 0
        var removed = 0
        var gaps: Set<Int> = []
        for (index, hunk) in hunks.enumerated() {
            if index > 0 { gaps.insert(rows.count) }
            var old = (hunk["oldStart"] as? NSNumber)?.intValue ?? 1
            var new = (hunk["newStart"] as? NSNumber)?.intValue ?? 1
            for line in hunk["lines"] as? [String] ?? [] {
                let sign = line.first.map(String.init) ?? " "
                let text = String(line.dropFirst())
                switch sign {
                case "-":
                    rows.append((old, "-", text)); old += 1; removed += 1
                case "+":
                    rows.append((new, "+", text)); new += 1; added += 1
                case "\\":
                    continue
                default:
                    rows.append((new, " ", text)); old += 1; new += 1
                }
            }
        }
        let width = String(rows.map(\.number).max() ?? 0).count
        var out = [changeSummary(added: added, removed: removed)]
        for (index, row) in rows.enumerated() {
            if gaps.contains(index) { out.append(String(repeating: " ", count: width) + " …") }
            let number = String(row.number)
            out.append(String(repeating: " ", count: width - number.count) + number + " " + row.sign + row.text)
        }
        return out.joined(separator: "\n")
    }

    // MARK: - Text

    /// A user line someone typed, as opposed to a tool's result sent back.
    private static func isTyped(_ content: Any?) -> Bool {
        if let text = content as? String { return !isOutput(text) }
        guard let blocks = content as? [[String: Any]] else { return false }
        return !blocks.contains { $0["type"] as? String == "tool_result" }
            && blocks.contains { $0["type"] as? String == "text" }
    }

    /// The shell commands in a script Codex wrote for its `exec` tool:
    /// each `tools.exec_command({cmd:"…"})`, in order. Nil when there is none.
    static func codexScriptCommands(_ code: String) -> String? {
        // Possessive, as on Android, where the backtracking form overflowed the
        // JVM's stack on commands tens of KB long. ICU here read them either way.
        guard let regex = try? NSRegularExpression(pattern: #"exec_command\(\s*\{\s*cmd\s*:\s*("[^"\\]*+(?:\\.[^"\\]*+)*+")"#) else { return nil }
        let range = NSRange(code.startIndex..., in: code)
        let commands = regex.matches(in: code, range: range).compactMap { match -> String? in
            guard let literal = Range(match.range(at: 1), in: code) else { return nil }
            return (try? JSONSerialization.jsonObject(with: Data(code[literal].utf8), options: .fragmentsAllowed)) as? String
        }
        return commands.isEmpty ? nil : commands.joined(separator: "; ")
    }

    /// What a command printed, which Claude Code logs as a user line.
    private static func isOutput(_ text: String) -> Bool {
        ClaudeTranscriptRules.outputTags.contains { text.contains("<\($0)>") }
    }

    /// A command's output without its terminal colours.
    static func noteText(_ raw: String) -> String {
        var text = ""
        var scalars = raw.unicodeScalars.makeIterator()
        while let scalar = scalars.next() {
            guard scalar == "\u{1B}" else {
                text.unicodeScalars.append(scalar)
                continue
            }
            // ESC [ parameters final-byte: a colour or cursor code.
            guard scalars.next() == "[" else { continue }
            while let next = scalars.next(), !(0x40...0x7E).contains(next.value) {}
        }
        text = removingSpans(of: "system-reminder", in: text).trimmingCharacters(in: .whitespacesAndNewlines)
        return clipped(text, to: noteLimit)
    }

    /// The summary Claude Code wrote for the model, without its notes to
    /// the model before and after it.
    static func compactSummary(_ content: Any?) -> String {
        var text = ""
        if let string = content as? String {
            text = string
        } else if let blocks = content as? [[String: Any]] {
            text = blocks.compactMap { $0["text"] as? String }.joined(separator: "\n")
        }
        text = removingSpans(of: "system-reminder", in: text)
        if text.hasPrefix("This session is being continued from a previous conversation"),
           let end = text.range(of: "\n\n") {
            text.removeSubrange(..<end.upperBound)
        }
        if let tail = text.range(of: "\nIf you need specific details from before compaction") {
            text.removeSubrange(tail.lowerBound...)
        }
        text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.hasPrefix("Summary:") { text = String(text.dropFirst("Summary:".count)) }
        return clipped(text.trimmingCharacters(in: .whitespacesAndNewlines), to: messageLimit)
    }

    /// Log times are ISO 8601 in UTC, with or without fractions of a second.
    static func date(_ text: String) -> Date? {
        let fractional = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
        if let date = try? fractional.parse(text) { return date }
        return try? Date.ISO8601FormatStyle().parse(text)
    }

    private static let summaryKeys = ["command", "file_path", "path", "pattern", "query", "url", "description", "prompt", "skill"]

    /// The one argument that says what a tool call did, whole and in its
    /// own lines (`SessionTranscript.oneLine` folds it).
    static func inputSummary(_ input: Any?) -> String {
        if let text = input as? String { return whole(text) }
        guard let fields = input as? [String: Any] else { return "" }
        for key in summaryKeys {
            if let text = fields[key] as? String, !text.isEmpty {
                return whole(text)
            }
            if let parts = fields[key] as? [String], !parts.isEmpty {
                // ["bash", "-lc", "the command"]: the script is what ran.
                let text = parts.count == 3 && parts[1].hasPrefix("-") ? parts[2] : parts.joined(separator: " ")
                return whole(text)
            }
        }
        guard !fields.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: fields, options: [.sortedKeys]),
              let text = String(data: data, encoding: .utf8)
        else { return "" }
        return clipped(text, to: toolInputLimit)
    }

    static func resultText(_ content: Any?) -> String {
        var text = ""
        if let string = content as? String {
            text = string
        } else if let blocks = content as? [[String: Any]] {
            text = blocks.compactMap { $0["text"] as? String }.joined(separator: "\n")
        }
        text = removingSpans(of: "system-reminder", in: text).trimmingCharacters(in: .whitespacesAndNewlines)
        return clipped(text, to: toolResultLimit)
    }

    /// A tool call's input as it was given, without the blank lines around it.
    private static func whole(_ text: String) -> String {
        // Cut first so a huge argument is not walked end to end.
        clipped(text, to: toolInputLimit).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    static func clipped(_ text: String, to limit: Int) -> String {
        guard let end = text.index(text.startIndex, offsetBy: limit, limitedBy: text.endIndex), end < text.endIndex else {
            return text
        }
        return String(text[..<end]) + "…"
    }

    /// The text inside each `tag` wrapper, without the wrapper. Claude Code
    /// 2.1.3xx sends a paste, and a prompt given at start, as
    /// `<pasted_content id="313e">…</pasted_content id="313e">`; the text
    /// inside is what the person sent. A tag with no matching close is
    /// left as written, so a paste that quotes the tag is not cut.
    static func unwrapping(_ tag: String, in text: String) -> String {
        let openPrefix = "<" + tag
        guard text.contains(openPrefix) else { return text }
        var out = ""
        var rest = text[...]
        while let open = rest.range(of: openPrefix) {
            guard let tagEnd = rest[open.upperBound...].firstIndex(of: ">") else { break }
            let attributes = rest[open.upperBound..<tagEnd]
            let bodyStart = rest.index(after: tagEnd)
            let close = (attributes.first.map(\.isWhitespace) ?? true)
                ? (rest.range(of: "</\(tag)\(attributes)>", range: bodyStart..<rest.endIndex)
                    ?? rest.range(of: "</\(tag)>", range: bodyStart..<rest.endIndex))
                : nil
            guard let close else {
                out += rest[..<bodyStart]
                rest = rest[bodyStart...]
                continue
            }
            var body = rest[bodyStart..<close.lowerBound]
            // The tags sit on their own lines.
            if body.first?.isNewline == true { body = body.dropFirst() }
            if body.last?.isNewline == true { body = body.dropLast() }
            out += rest[..<open.lowerBound]
            out += body
            rest = rest[close.upperBound...]
        }
        out += rest
        return out
    }

    /// The text inside the first `tag` element, which may carry attributes
    /// (`<cross-session-message from="…">`).
    static func element(_ tag: String, in text: String) -> String? {
        guard text.contains("<" + tag) else { return nil }
        var rest = text[...]
        while let open = rest.range(of: "<" + tag) {
            let after = rest[open.upperBound...].first
            guard after == ">" || after == " " || after == "\n",
                  let tagEnd = rest[open.upperBound...].firstIndex(of: ">"),
                  let close = rest.range(of: "</\(tag)>", range: rest.index(after: tagEnd)..<rest.endIndex)
            else {
                rest = rest[open.upperBound...]
                continue
            }
            return rest[rest.index(after: tagEnd)..<close.lowerBound].trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return nil
    }

    private static func span(of tag: String, in text: String) -> String? {
        guard let open = text.range(of: "<\(tag)>"),
              let close = text.range(of: "</\(tag)>", range: open.upperBound..<text.endIndex)
        else { return nil }
        return text[open.upperBound..<close.lowerBound].trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func removingSpans(of tag: String, in text: String) -> String {
        var out = text
        while let open = out.range(of: "<\(tag)>") {
            guard let close = out.range(of: "</\(tag)>", range: open.upperBound..<out.endIndex) else {
                out.removeSubrange(open.lowerBound...)
                break
            }
            out.removeSubrange(open.lowerBound..<close.upperBound)
        }
        return out
    }
}

/// The person's words in a `user` line of Grok's log. Grok wraps them in
/// `<user_query>` and sends its own context the same way: the folder and
/// rules (`<user_info>`), reminders, and reports of work that finished,
/// marked with a `synthetic_reason`.
public enum GrokUserText {
    /// What the person typed; nil for a line Grok wrote. A message typed
    /// while Grok worked, or after a stop, comes inside Grok's own words
    /// ("The user sent a message while you were working:").
    public static func typed(_ text: String, reason: String?, prompted: Bool) -> String? {
        if let query = SessionTranscriptScanner.element("user_query", in: text) {
            let typed = query.trimmingCharacters(in: .whitespacesAndNewlines)
            let images = imageFiles(in: text)
            guard !typed.isEmpty || !images.isEmpty else { return nil }
            return (images.map { "[Image: \($0)]" } + (typed.isEmpty ? [] : [typed])).joined(separator: "\n")
        }
        // A subagent's prompt, and messages from Grok builds that did not
        // wrap them, come plain.
        guard reason == nil, prompted else { return nil }
        let plain = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !plain.isEmpty, !plain.hasPrefix("<") else { return nil }
        return plain
    }

    /// What a report Grok put in the conversation says, without its tags: a
    /// background command or subagent that finished, a monitor's events.
    public static func note(_ text: String, reason: String?) -> String? {
        guard let reason, noteReasons.contains(reason) else { return nil }
        var body = text
        for tag in ["system-reminder", "subagent_meta", "subagent_result", "monitor-event", "monitor"] {
            body = SessionTranscriptScanner.unwrapping(tag, in: body)
        }
        let trimmed = body.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    static let noteReasons: Set<String> = ["task_completed", "subagent_completed", "notification_drain"]

    /// The images Grok saved for a message (`<image_files>`), by path.
    static func imageFiles(in text: String) -> [String] {
        guard let list = SessionTranscriptScanner.element("image_files", in: text) else { return [] }
        return list.split(whereSeparator: \.isNewline).compactMap { line in
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            guard let dot = trimmed.firstIndex(of: "."), trimmed[..<dot].allSatisfy(\.isNumber), !trimmed[..<dot].isEmpty else { return nil }
            let path = trimmed[trimmed.index(after: dot)...].trimmingCharacters(in: .whitespaces)
            return path.hasPrefix("/") ? path : nil
        }
    }
}

/// The person's words in an Antigravity CLI `USER_INPUT` step: the CLI
/// wraps them in `<USER_REQUEST>` and adds notes for the model after them
/// (`<ADDITIONAL_METADATA>`, `<USER_SETTINGS_CHANGE>`).
public enum AgyUserText {
    public static func typed(_ content: String) -> String? {
        let request = SessionTranscriptScanner.element("USER_REQUEST", in: content)
        let trimmed = (request ?? content).trimmingCharacters(in: .whitespacesAndNewlines)
        // Without the wrapper, a tagged block is the CLI's own.
        guard !trimmed.isEmpty, request != nil || !trimmed.hasPrefix("<") else { return nil }
        return trimmed
    }
}

/// What the person typed in a Codex user message.
///
/// Codex and its apps send more than that in the user's name: the
/// environment, AGENTS.md, lists of plugins, the page open beside the chat.
/// Each of those is a tagged block, or AGENTS.md under its own heading, and
/// one message may carry several. And when files or review guidelines come
/// with a message, the app lists them first and puts what was typed under
/// "## My request:" (the IDE extensions: "## My request for Codex:").
public enum CodexUserText {
    /// The message's own blocks as the person wrote them; nil when the
    /// client wrote all of it.
    public static func typed(blocks: [String]) -> String? {
        let kept = blocks.compactMap(typed)
        return kept.isEmpty ? nil : kept.joined(separator: "\n\n")
    }

    /// One block as the person wrote it, with the files that came with it on
    /// their own lines; nil for one the client wrote.
    public static func typed(_ raw: String) -> String? {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !text.hasPrefix("# AGENTS.md instructions for ") else { return nil }
        if let names = elementNames(text) {
            // An answer to a question the agent asked through the app.
            if names == ["send_user_message_question_reply"] { return answers(in: text) }
            return nil
        }
        let request = self.request(in: text)
        guard !request.isEmpty else { return nil }
        let files = attachedFiles(in: text)
        return files.isEmpty ? request : request + "\n\n" + files.map { "📎 " + $0 }.joined(separator: "\n")
    }

    private static let requestHeadings = ["## My request for Codex:", "## My request:"]

    /// What follows the last "## My request…:" heading, or the whole text
    /// without one; image tags give way to their names ("[Image #1]").
    public static func request(in text: String) -> String {
        var body = Substring(text)
        var best: Range<String.Index>?
        for heading in requestHeadings {
            var searchEnd = text.endIndex
            // The last one that starts a line.
            while let found = text.range(of: heading, options: .backwards, range: text.startIndex..<searchEnd) {
                if found.lowerBound == text.startIndex || text[text.index(before: found.lowerBound)].isNewline {
                    if best == nil || found.lowerBound > best!.lowerBound { best = found }
                    break
                }
                searchEnd = found.lowerBound
            }
        }
        if let best { body = text[best.upperBound...] }
        return replacingImageTags(String(body)).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The names under "# Files mentioned by the user:" or "# Files pasted by
    /// the user:", one "## name: path" line each.
    static func attachedFiles(in text: String) -> [String] {
        guard text.hasPrefix("# Files mentioned by the user:") || text.hasPrefix("# Files pasted by the user:") else { return [] }
        var names: [String] = []
        for line in text.split(whereSeparator: \.isNewline).dropFirst() {
            if requestHeadings.contains(where: { line.hasPrefix($0) }) { break }
            guard line.hasPrefix("## ") else { continue }
            var name = line.dropFirst(3)
            if let cut = name.range(of: ": /", options: .backwards) ?? name.range(of: ": ", options: .backwards) {
                name = name[..<cut.lowerBound]
            }
            let trimmed = name.trimmingCharacters(in: .whitespaces)
            if !trimmed.isEmpty { names.append(trimmed) }
        }
        return names
    }

    /// The names of the tagged blocks the whole message is made of; nil when
    /// anything else is in it. Codex's own tags are snake_case (or `skill`),
    /// which keeps a person's pasted `<div>…</div>` a message.
    static func elementNames(_ text: String) -> [String]? {
        var names: [String] = []
        var rest = Substring(text)
        while !rest.isEmpty {
            guard rest.first == "<" else { return nil }
            let name = String(rest.dropFirst().prefix { $0.isASCII && ($0.isLowercase || $0 == "_") })
            guard !name.isEmpty, name.contains("_") || name == "skill" else { return nil }
            let after = rest.dropFirst(1 + name.count).first
            guard after == ">" || after == " " || after == "\n" else { return nil }
            guard let close = rest.range(of: "</\(name)>") else { return nil }
            names.append(name)
            rest = rest[close.upperBound...].drop { $0.isWhitespace || $0.isNewline }
        }
        return names.isEmpty ? nil : names
    }

    /// `[{"question": …, "answer": …}]` between the tags, as the answers.
    private static func answers(in text: String) -> String? {
        guard let open = text.firstIndex(of: "["), let close = text.lastIndex(of: "]"), open < close,
              let items = try? JSONSerialization.jsonObject(with: Data(text[open...close].utf8)) as? [[String: Any]]
        else { return nil }
        let answers = items.compactMap { ($0["answer"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        return answers.isEmpty ? nil : answers.joined(separator: "\n")
    }

    /// `<image name=[Image #1] path="…"></image>` → `[Image #1]`.
    private static func replacingImageTags(_ text: String) -> String {
        guard text.contains("<image") else { return text }
        var out = ""
        var rest = Substring(text)
        while let open = rest.range(of: "<image") {
            let next = rest[open.upperBound...].first
            guard next == " " || next == ">" || next == "/" else {
                out += rest[..<open.upperBound]
                rest = rest[open.upperBound...]
                continue
            }
            out += rest[..<open.lowerBound]
            let tail = rest[open.upperBound...]
            let end = tail.range(of: "</image>")?.upperBound ?? tail.range(of: "/>")?.upperBound ?? tail.range(of: ">")?.upperBound
            guard let end else {
                rest = rest[rest.endIndex...]
                break
            }
            let tag = rest[open.lowerBound..<end]
            if let name = tag.range(of: "name=") {
                let value = tag[name.upperBound...]
                if value.first == "[", let closing = value.firstIndex(of: "]") {
                    out += value[...closing]
                } else if value.first == "\"", let closing = value.dropFirst().firstIndex(of: "\"") {
                    out += value[value.index(after: value.startIndex)..<closing]
                }
            }
            rest = rest[end...]
        }
        out += rest
        return out
    }
}
