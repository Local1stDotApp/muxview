#if canImport(UIKit)
import Foundation
import MuxviewCore

/// Fills in the titles of session rows as they come into view, a batch at a
/// time. A list holds hundreds of sessions, and reading every log at once
/// would keep the server busy for seconds; the first read covers only the
/// newest ones (`AgentSessionScan.detailCandidates`).
@MainActor
final class AgentSessionDetailLoader {
    private let context: AgentContext
    private var waiting: [String: AgentSession] = [:]
    /// Asked about, by path and version, so a row that scrolls past twice is
    /// read once. A failed read clears its entries; the next scroll asks again.
    private var asked: Set<String> = []
    private var running = false
    /// Called with the sessions that gained their details.
    var onLoaded: (([AgentSession]) -> Void)?

    static let batchSize = 40

    init(context: AgentContext) {
        self.context = context
    }

    func want(_ session: AgentSession) {
        let key = Self.key(session)
        guard session.needsDetails, !asked.contains(key) else { return }
        waiting[key] = session
        startIfIdle()
    }

    private static func key(_ session: AgentSession) -> String {
        "\(session.path)|\(session.mtime.timeIntervalSince1970)|\(session.size)"
    }

    private func startIfIdle() {
        guard !running, !waiting.isEmpty, let remote = context.remote else { return }
        running = true
        Task { [weak self] in
            // A fling settles into one batch instead of a read per row.
            try? await Task.sleep(nanoseconds: 150_000_000)
            guard let self else { return }
            let batch = Array(self.waiting.values.sorted { ($0.mtime, $0.id) > ($1.mtime, $1.id) }.prefix(Self.batchSize))
            for session in batch {
                let key = Self.key(session)
                self.waiting[key] = nil
                self.asked.insert(key)
            }
            let loaded = try? await BlockingWork.run(priority: .utility) { try remote.withDetails(batch, for: batch) }
            self.running = false
            if let loaded {
                let done = loaded.filter(\.detailsLoaded)
                // Ones the server did not get to may be asked about again.
                for session in loaded where !session.detailsLoaded { self.asked.remove(Self.key(session)) }
                self.context.remember(done)
                if !done.isEmpty { self.onLoaded?(done) }
            } else {
                for session in batch { self.asked.remove(Self.key(session)) }
            }
            self.startIfIdle()
        }
    }

    /// `sessions` with the loaded ones put in, where the log is still the one
    /// that was read.
    static func merge(_ loaded: [AgentSession], into sessions: [AgentSession]) -> [AgentSession] {
        let byPath = Dictionary(loaded.map { ($0.path, $0) }, uniquingKeysWith: { first, _ in first })
        return sessions.map { session in
            guard let fresh = byPath[session.path], fresh.mtime == session.mtime, fresh.size == session.size else {
                return session
            }
            return fresh
        }
    }
}
#endif
