import Foundation
import MuxviewFFI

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
            claudeActivityLine(activity: ffi, seconds: Int32(clamping: seconds))
        }

        /// `(25m 9s · ↓ 105.6k tokens)`, `seconds` later than it was read.
        public func parenthetical(after seconds: Int = 0) -> String? {
            claudeActivityParenthetical(activity: ffi, seconds: Int32(clamping: seconds))
        }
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
        claudeIsSideQuestion(text: text)
    }
}
