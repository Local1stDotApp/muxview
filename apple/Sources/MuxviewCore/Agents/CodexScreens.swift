import Foundation
import MuxviewFFI

/// Codex CLI's own screens (0.169), as `herdr agent read --source visible`
/// prints them: the footer under its input box, and the pickers `/model` and
/// `/permissions` open. XFiles reads them to change a running session with
/// the keys a person uses at the desk.
///
/// The footer reads `GPT-6-Luna high · ~ · thread name`, with "Plan mode
/// (⇧tab to cycle)" at the end of the line under it while Plan mode is on.
/// A picker is a numbered list over a line of keys (`enter select · esc
/// back`); `›` marks the row the cursor is on, `(current)` the session's
/// value and `(default)` the one its settings name. Codex draws some (the
/// Full Access question) over the conversation, from a column to the right,
/// so rows are read from the column of that keys line.
public enum CodexScreens {
    public struct Footer: Equatable, Sendable {
        /// The model as Codex names it ("GPT-6-Luna").
        public let model: String
        /// `model_reasoning_effort`; nil where Codex shows "default".
        public let effort: String?
        public let plan: Bool

        public init(model: String, effort: String?, plan: Bool) {
            self.model = model
            self.effort = effort
            self.plan = plan
        }
    }

    // MARK: - Pickers

    public struct Picker: Equatable, Sendable {
        public struct Row: Equatable, Sendable {
            public let number: Int
            /// "Extra high", without the "(current)" mark.
            public let label: String
            /// The words after it, wrapped lines joined.
            public let detail: String
            public let isCurrent: Bool
            public let isDefault: Bool

            public init(number: Int, label: String, detail: String, isCurrent: Bool, isDefault: Bool) {
                self.number = number
                self.label = label
                self.detail = detail
                self.isCurrent = isCurrent
                self.isDefault = isDefault
            }
        }

        /// The lines above the rows: "Select Reasoning Level for GPT-6-Luna".
        public let title: String
        public let rows: [Row]
        /// Index into `rows` of the row the cursor is on.
        public let cursor: Int?
        /// The keys line offers `s`: the pick holds for this session only.
        public let offersSessionOnly: Bool
        /// The keys line says `enter default`: Enter would also save the pick
        /// as the default in `config.toml`.
        public let enterSavesDefault: Bool

        public init(title: String, rows: [Row], cursor: Int?, offersSessionOnly: Bool, enterSavesDefault: Bool) {
            self.title = title
            self.rows = rows
            self.cursor = cursor
            self.offersSessionOnly = offersSessionOnly
            self.enterSavesDefault = enterSavesDefault
        }

        public var current: Int? { codexPickerCurrent(picker: ffi).map(Int.init) }

        public func index(of label: String) -> Int? {
            codexPickerIndexOf(picker: ffi, label: label).map(Int.init)
        }
    }
}
