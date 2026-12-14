import Foundation
import MuxviewFFI

// The transcript family's records as they cross to the Rust core and back.
// The core counts time in milliseconds since 1970; Swift keeps Dates.

func coreMillis(_ date: Date?) -> Int64? {
    date.map { Int64(($0.timeIntervalSince1970 * 1000).rounded()) }
}

func coreDate(_ millis: Int64?) -> Date? {
    millis.map { Date(timeIntervalSince1970: Double($0) / 1000) }
}

extension SessionTranscript.Agent {
    init(_ agent: FfiTranscriptAgent) {
        switch agent {
        case .claudeCode: self = .claudeCode
        case .codex: self = .codex
        case .grok: self = .grok
        case .antigravity: self = .antigravity
        }
    }

    var ffi: FfiTranscriptAgent {
        switch self {
        case .claudeCode: .claudeCode
        case .codex: .codex
        case .grok: .grok
        case .antigravity: .antigravity
        }
    }
}

extension SessionTranscript.Run {
    init(_ run: FfiTranscriptRun) {
        self.init(model: run.model, effort: run.effort, permissionMode: run.permissionMode, promptAt: coreDate(run.promptAtMillis))
    }
}

extension SessionTranscript.Entry {
    init(_ entry: FfiEntry) {
        let kind: Kind = switch entry.kind {
        case .user: .user
        case .assistant: .assistant
        case .thinking: .thinking
        case .tool(let name): .tool(name: name)
        case .toolResult(let failed): .toolResult(failed: failed)
        case .note: .note
        case .compacted(let automatic): .compacted(automatic: automatic)
        case .turn(let atMillis): .turn(at: coreDate(atMillis))
        }
        self.init(
            kind: kind,
            text: entry.text,
            reply: entry.reply.map { Reply(at: coreDate($0.atMillis), model: $0.model) },
            mark: entry.mark,
            call: entry.call
        )
    }

    var ffi: FfiEntry {
        let kind: FfiEntryKind = switch self.kind {
        case .user: .user
        case .assistant: .assistant
        case .thinking: .thinking
        case .tool(let name): .tool(name: name)
        case .toolResult(let failed): .toolResult(failed: failed)
        case .note: .note
        case .compacted(let automatic): .compacted(automatic: automatic)
        case .turn(let at): .turn(atMillis: coreMillis(at))
        }
        return FfiEntry(
            kind: kind,
            text: text,
            reply: reply.map { FfiEntryReply(atMillis: coreMillis($0.at), model: $0.model) },
            mark: mark,
            call: call
        )
    }
}

extension Array where Element == SessionTranscript.Entry {
    var ffi: [FfiEntry] { map(\.ffi) }
}

extension SessionTranscript {
    /// The conversation, its entries being `entries` (those the app holds,
    /// and what came after them).
    init(_ transcript: FfiTranscript, entries: [Entry]? = nil) {
        self.init(
            agent: Agent(transcript.agent),
            title: transcript.title,
            entries: entries ?? transcript.entries.map(Entry.init),
            run: Run(transcript.run),
            queued: transcript.queued,
            takenBackMessages: Int(transcript.takenBackMessages),
            background: transcript.background.map { task in
                BackgroundTask(id: task.id, kind: task.kind == .shell ? .shell : .agent, title: task.title)
            },
            openCalls: Set(transcript.openCalls)
        )
    }
}

extension GrokTurnEnds {
    var ffi: [FfiGrokPromptEnds] {
        byPrompt.keys.sorted().map { prompt in
            FfiGrokPromptEnds(
                prompt: Int32(prompt),
                ends: (byPrompt[prompt] ?? []).map { FfiGrokTurnEnd(text: $0.text, atMillis: coreMillis($0.at), failed: $0.failed) }
            )
        }
    }
}

/// The core's failure as the error Swift code catches.
func coreError(_ error: FfiError) -> Error {
    switch error {
    case .Herdr(let code, let reason): HerdrError(code: code, message: reason)
    case .Io(let reason), .Other(let reason): AgentError(reason)
    case .BadReply: AgentLogReader.ReadError.badReply
    }
}

/// What a host the app implements threw while the core ran it: the core
/// sees it as one of its own failures, and when that failure comes back out
/// the original is thrown again, unchanged.
final class HostFailure: @unchecked Sendable {
    /// The host's own failure while the core runs a call, per thread: the
    /// core calls the host back on the thread that called it, and a bridge
    /// that lives on (a conversation's) serves calls from several threads.
    private let key = "MuxviewHostFailure.\(UUID().uuidString)"

    private var parked: Error? {
        get { Thread.current.threadDictionary[key] as? Error }
        set { Thread.current.threadDictionary[key] = newValue }
    }

    /// Runs `body` for the core; a throw becomes the core's failure.
    func hosting<T>(_ body: () throws -> T) throws -> T {
        do {
            return try body()
        } catch {
            parked = error
            if let herdr = error as? HerdrError { throw FfiError.Herdr(code: herdr.code, reason: herdr.message) }
            throw FfiError.Io(reason: Self.reason(error))
        }
    }

    /// Calls the core; its failure is the host's own when that is what it was.
    func calling<T>(_ body: () throws -> T) throws -> T {
        parked = nil
        defer { parked = nil }
        do {
            return try body()
        } catch let error as FfiError {
            let reason: String? = switch error {
            case .Herdr(_, let reason), .Io(let reason), .Other(let reason): reason
            case .BadReply: nil
            }
            if let parked, reason == Self.reason(parked) { throw parked }
            throw coreError(error)
        }
    }

    private static func reason(_ error: Error) -> String {
        (error as? LocalizedError)?.errorDescription ?? String(describing: error)
    }
}
