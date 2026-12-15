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
    /// start (2.1.334). They tell a run of steps still going from one that
    /// is done (`toolsUnderWay`).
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
    /// holds none.
    public mutating func finish() -> SessionTranscript? {
        owned().finish(turnEnds: nil, fromInside: false).map { SessionTranscript($0) }
    }

    /// The core's scanner, this value's own: a copy shares it until one of
    /// them reads on.
    private mutating func owned() -> FfiTranscriptScanner {
        if !isKnownUniquelyReferenced(&native) { native = native.duplicate() }
        return native
    }
}
