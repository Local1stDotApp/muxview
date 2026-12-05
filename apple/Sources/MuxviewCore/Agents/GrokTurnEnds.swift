import Foundation

/// How Grok Build's turns ended, as its screen closes each one under the
/// answer: "Worked for 7.3s", "Turn cancelled by user in 3.2s.", "Turn failed
/// in 1m30s: … Try sending again.". Grok writes them to the session's
/// `updates.jsonl`, the stream its screen replays on `--resume`; its
/// `chat_history.jsonl`, the log the app reads, keeps neither the turns' ends
/// nor any time. The words are Grok Build 1.0.92's, read off its screen for
/// every kind of end (2026-12-03).
public struct GrokTurnEnds: Equatable, Sendable {
    public struct End: Equatable, Sendable {
        /// Grok's words for it.
        public let text: String
        /// When it ended.
        public let at: Date?
        /// A failure, which Grok sets off with a bar.
        public let failed: Bool

        public init(text: String, at: Date?, failed: Bool) {
            self.text = text
            self.at = at
            self.failed = failed
        }
    }

    /// By the prompt the turn answered (`prompt_index` in the chat log,
    /// `promptIndex` in the updates), in the order they ended. A prompt may
    /// have more than one: a reply to a finished background task is a turn
    /// of its own.
    public var byPrompt: [Int: [End]]

    public init(byPrompt: [Int: [End]] = [:]) {
        self.byPrompt = byPrompt
    }

    /// A turn that ended before it was done: cancelled, blocked by a hook,
    /// or failed (`End.failed`).
    public static func isStop(_ text: String) -> Bool {
        text.hasPrefix("Turn cancelled") || text.hasPrefix("Turn blocked") || text.hasPrefix("Turn failed")
    }

    /// What has been read of a session's updates file, which only grows.
    public struct Reading: Equatable, Sendable {
        /// How far it has been read: always the end of a line.
        public var offset: Int64 = 0
        /// The prompt the turn under way answers.
        public var prompt: Int?
        public var ends = GrokTurnEnds()

        public init() {}
    }

    /// The updates file next to `logPath`, the session's `chat_history.jsonl`.
    public static func updatesPath(logPath: String) -> String {
        ((logPath as NSString).deletingLastPathComponent as NSString).appendingPathComponent("updates.jsonl")
    }

    /// Prints `xf-ends <from> <size>`; then, of the file's bytes from
    /// `from`, "u <index>" for each of the person's prompts and each turn's
    /// end as Grok wrote it, and nothing else of a file that holds every
    /// streamed piece of the conversation; then `xf-upto <bytes>`, how many
    /// of those bytes were whole lines. A last line Grok is still writing
    /// waits for the next reading: its start is looked for in the file's
    /// last 4 MB, and if it is not there nothing is read this time. A file
    /// shorter than `from` (written anew) is read from its start;
    /// `xf-no-ends` where there is none. The first unescaped
    /// `"promptIndex":` of a line is its key: in a message's text a quote is
    /// escaped.
    ///
    /// grep picks the lines: the file runs to tens of megabytes (63 MB for
    /// one session seen, read in 0.6 s on macOS, where awk alone
    /// took 6 s). macOS's `tail -c +N` copies a byte at a time, so the first
    /// reading goes through `head`, and BSD head takes no `-c 0`. Checked
    /// with BSD (macOS), GNU with mawk (Debian) and BusyBox (Alpine) tools.
    public static func command(logPath: String, from offset: Int64) -> [String] {
        let program = #"/"sessionUpdate":"user_message_chunk"/ { if (match($0, /"promptIndex":[0-9]+/)) print "u " substr($0, RSTART + 14, RLENGTH - 14); next } { print }"#
        return [
            "f=\(AgentShell.quote(updatesPath(logPath: logPath))); o=\(max(0, offset))",
            #"if [ -r "$f" ]; then s=$(wc -c < "$f" | tr -d ' '); [ "$s" -lt "$o" ] && o=0; echo "xf-ends $o $s"; n=$s;"#
                + #" if [ "$s" -gt "$o" ] && [ -n "$(tail -c +$s "$f" | head -c 1)" ]; then w=$((s - o)); [ "$w" -gt 4194304 ] && w=4194304;"#
                + #" p=$(tail -c +$((s - w + 1)) "$f" | head -c $w | tail -n 1 | wc -c | tr -d ' '); n=$((s - p)); [ "$p" -ge "$w" ] && n=$o; fi;"#
                + #" if [ "$n" -gt "$o" ]; then if [ "$o" -gt 0 ]; then tail -c +$((o + 1)) "$f" | head -c $((n - o)); else head -c $n "$f"; fi"#
                + #" | LC_ALL=C grep -E '"sessionUpdate":"(user_message_chunk|turn_completed)"' | LC_ALL=C awk \#(AgentShell.quote(program)); fi;"#
                + #" echo "xf-upto $((n - o))"; else echo xf-no-ends; fi"#,
        ]
    }

    /// `reading` carried on with what the command printed. Nil for a reply
    /// that is not the command's, or one cut short on the way: the next
    /// reading asks again from where this one stood.
    public static func read(_ output: Data, continuing reading: Reading) -> Reading? {
        let lines = output.split(separator: 0x0A, omittingEmptySubsequences: true)
        guard let header = lines.first.map({ String(decoding: $0, as: UTF8.self) }) else { return nil }
        if header == "xf-no-ends" { return Reading() }
        let fields = header.split(separator: " ")
        guard fields.count == 3, fields[0] == "xf-ends", let from = Int64(fields[1]) else { return nil }
        var next = from == reading.offset ? reading : Reading()
        guard next.offset == from else { return nil }
        var upto: Int64?
        for line in lines.dropFirst() {
            if line.starts(with: Array("xf-upto ".utf8)) {
                upto = Int64(String(decoding: line.dropFirst(8), as: UTF8.self))
            } else if line.starts(with: Array("u ".utf8)) {
                next.prompt = Int(String(decoding: line.dropFirst(2), as: UTF8.self))
            } else if let prompt = next.prompt, let end = end(Data(line)) {
                next.ends.byPrompt[prompt, default: []].append(end)
            }
        }
        guard let upto else { return nil }
        next.offset = from + upto
        return next
    }

    /// A `turn_completed` line of the updates file.
    static func end(_ line: Data) -> End? {
        guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any],
              let params = object["params"] as? [String: Any],
              let update = params["update"] as? [String: Any],
              update["sessionUpdate"] as? String == "turn_completed"
        else { return nil }
        let meta = params["_meta"] as? [String: Any] ?? [:]
        let at = (meta["agentTimestampMs"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue / 1000) }
            ?? (object["timestamp"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }
        let words = Self.words(
            stopReason: update["stop_reason"] as? String,
            elapsedMs: (update["elapsed_ms"] as? NSNumber)?.doubleValue,
            category: meta["cancellationCategory"] as? String,
            trigger: meta["cancelTrigger"] as? String,
            result: update["agent_result"] as? String
        )
        return End(text: words.text, at: at, failed: words.failed)
    }

    /// Grok's line for a turn that ended so. A stop reason it does not name
    /// (`max_tokens`, `refusal`, a new one) reads as a finished turn, as on
    /// its screen.
    static func words(stopReason: String?, elapsedMs: Double?, category: String?, trigger: String?, result: String?) -> (text: String, failed: Bool) {
        let took = elapsedMs.map { " in " + duration($0) } ?? ""
        switch stopReason {
        case "cancelled":
            return (cancelled(category: category, trigger: trigger) + took + ".", false)
        case "error":
            var message = (result ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if message.hasSuffix(".") { message.removeLast() }
            if message.isEmpty || message == "Request failed" { message = "Something went wrong" }
            return ("Turn failed" + took + ": " + message + ". Try sending again.", true)
        case "interrupted":
            let message = (result?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 }
                ?? "Grok stopped before this turn finished (the agent process exited or was restarted). Committed tool results were kept."
            return ("Turn failed" + took + ": " + message, true)
        default:
            guard let elapsedMs else { return ("Turn completed.", false) }
            return ("Worked for " + duration(elapsedMs), false)
        }
    }

    /// Why a cancelled turn stopped: the kind of cancel, then the gesture
    /// that asked for it.
    static func cancelled(category: String?, trigger: String?) -> String {
        switch category {
        case "PermissionCancelled": return "Turn cancelled because a permission prompt was dismissed"
        case "PermissionRejected": return "Turn cancelled because a permission was denied"
        case "HookStopped": return "Turn cancelled by a hook"
        case "HookDenied": return "Turn blocked by a hook"
        case "max_turns_reached": return "Turn cancelled after reaching the turn limit"
        default: break
        }
        switch trigger {
        case "ctrl_c", "esc", "mouse", "dashboard_stop": return "Turn cancelled by user"
        case "session_close", "session_delete": return "Turn cancelled because the session closed"
        case "shutdown": return "Turn cancelled because the session shut down"
        default: return "Turn cancelled"
        }
    }

    /// How long, as Grok writes it: "9.9s" under ten seconds, then "12s",
    /// "1m5s", "1h0m"; each unit cut, not rounded.
    static func duration(_ ms: Double) -> String {
        let ms = max(0, ms)
        if ms < 10_000 { return String(format: "%.1fs", ms / 1000) }
        let seconds = Int(ms / 1000)
        if seconds < 60 { return "\(seconds)s" }
        if seconds < 3600 { return "\(seconds / 60)m\(seconds % 60)s" }
        return "\(seconds / 3600)h\(seconds % 3600 / 60)m"
    }
}
