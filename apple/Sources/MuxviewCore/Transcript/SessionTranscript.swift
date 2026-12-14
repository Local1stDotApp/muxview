import Foundation
import MuxviewFFI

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
        transcriptMayContain(name: name)
    }

    public static func parse(_ text: String) -> SessionTranscript? {
        transcriptParse(text: text).map { SessionTranscript($0) }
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
    /// `running` ("Running 1 shell command…"); the other agents' screens
    /// head each call on a line of its own, so their runs are summed up in
    /// their own tool names. The folding is Muxview's Rust core
    /// (`TranscriptFold`); spec/fold/cases.json holds its samples.
    public static func toolsSummary(_ run: [Entry], agent: Agent, running: Bool) -> String {
        foldSummary(run: run.ffi, agent: agent.ffi, running: running)
    }

    /// Where the run of tool calls under way starts in `entries`: the run
    /// the conversation ends in, while the agent is `working` and a call of
    /// that run has no result yet (`openCalls` holds the calls without one).
    public static func toolsUnderWay(_ entries: [Entry], openCalls: Set<String>, working: Bool) -> Int? {
        // Nothing is under way while the agent waits: no need to send the entries.
        guard working, !entries.isEmpty else { return nil }
        return foldRunUnderWay(entries: entries.ffi, openCalls: Array(openCalls), working: working).map(Int.init)
    }

    /// Each call in a run on a line of its own, as Codex heads its steps
    /// ("Ran  git status", "Explored  Read README.md"), cut to one line.
    public static func stepHeadings(_ run: [Entry]) -> [String] {
        transcriptStepHeadings(run: run.ffi)
    }

    /// How much of a tool call's input a folded row shows: one line, its
    /// lines joined by ⏎.
    public static let oneLineLimit = 800

    /// A tool call's input on one line, as its folded row shows it.
    public static func oneLine(_ text: String) -> String {
        transcriptOneLine(text: text)
    }

    /// Results in the run that failed; a failure shows while the run is folded.
    public static func failedCount(_ run: [Entry]) -> Int {
        Int(foldFailedCount(run: run.ffi))
    }
}

/// Feeds on file chunks and keeps the conversation found in them. A chunk
/// may end anywhere, inside a line or inside a UTF-8 character. The reading
/// is Muxview's Rust core; this keeps its Swift face, a value: a copy reads
/// on by itself.
public struct SessionTranscriptScanner {
    private var native = FfiTranscriptScanner()

    public init() {}

    /// The conversation's entries so far.
    public var entries: [SessionTranscript.Entry] { native.entries().map(SessionTranscript.Entry.init) }
    public var title: String? { native.title() }
    public var agent: SessionTranscript.Agent? { native.agent().map(SessionTranscript.Agent.init) }
    public var run: SessionTranscript.Run { SessionTranscript.Run(native.run()) }

    public var hasConversation: Bool { native.hasConversation() }

    public mutating func feed(_ chunk: Data) {
        owned().feed(chunk: chunk)
    }

    /// The conversation once the log has been read to its end; nil when it
    /// holds none. `turnEnds`: how Grok Build's turns ended. `fromInside`:
    /// the log was read from inside (a stretch of it), so what is there
    /// shows even without a message.
    public mutating func finish(turnEnds: GrokTurnEnds? = nil, fromInside: Bool = false) -> SessionTranscript? {
        owned().finish(turnEnds: turnEnds?.ffi, fromInside: fromInside).map { SessionTranscript($0) }
    }

    /// The core's scanner, this value's own: a copy shares it until one of
    /// them reads on.
    private mutating func owned() -> FfiTranscriptScanner {
        if !isKnownUniquelyReferenced(&native) { native = native.duplicate() }
        return native
    }

    private static let constants = transcriptConstants()

    /// What the scanner keeps of a message, in UTF-16 units.
    static var messageLimit: Int { Int(constants.messageLimit) }
    /// What it keeps of a tool call's input.
    static var toolInputLimit: Int { Int(constants.toolInputLimit) }
    /// What it keeps of a tool's result.
    static var toolResultLimit: Int { Int(constants.toolResultLimit) }
    /// A line longer than this is read only for what the conversation needs.
    static var unfilteredLineLimit: Int { Int(constants.unfilteredLineLimit) }
    /// The attachments Claude Code shows in the conversation.
    static var shownAttachmentTypes: [String] { constants.shownAttachmentTypes }
    /// The agent and the tool name of a web fetch Claude Code makes for itself.
    static var webFetchAgent: String { constants.webFetchAgent }
    static var webFetchName: String { constants.webFetchName }

    /// A turn's length as Claude Code writes it ("1m 2s").
    static func duration(_ ms: Double) -> String {
        transcriptDuration(ms: ms)
    }

    /// What a command typed in the session printed, as the note shows it.
    static func noteText(_ raw: String) -> String {
        transcriptNoteText(raw: raw)
    }

    /// A tool call's input (a JSON value) as the line that heads it.
    static func inputSummary(_ input: Any?) -> String {
        transcriptInputSummary(inputJson: json(input))
    }

    /// A tool result's content (a JSON value) as text.
    static func resultText(_ content: Any?) -> String {
        transcriptResultText(contentJson: json(content))
    }

    /// `text` cut to `limit` UTF-16 units, as the scanner cuts what it keeps.
    static func clipped(_ text: String, to limit: Int) -> String {
        transcriptClipped(text: text, limit: Int32(clamping: limit))
    }

    /// `text` with every `<tag>…</tag>` around it unwrapped.
    static func unwrapping(_ tag: String, in text: String) -> String {
        transcriptUnwrapping(tag: tag, text: text)
    }

    /// The text of the first `<tag>…</tag>` in `text`.
    static func element(_ tag: String, in text: String) -> String? {
        transcriptElement(tag: tag, text: text)
    }

    /// The commands a Codex script runs, one per line.
    static func codexScriptCommands(_ code: String) -> String? {
        transcriptCodexScriptCommands(code: code)
    }

    private static func json(_ value: Any?) -> String? {
        guard let value, let data = try? JSONSerialization.data(withJSONObject: value, options: [.fragmentsAllowed]) else {
            return nil
        }
        return String(decoding: data, as: UTF8.self)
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
