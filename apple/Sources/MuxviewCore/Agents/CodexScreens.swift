import Foundation
import MuxviewFFI

/// The pickers Codex CLI's `/model` and `/permissions` open (0.169), as
/// `herdr agent read --source visible` prints them. XFiles reads them to
/// change a running session with the keys a person uses at the desk.
///
/// A picker is a numbered list over a line of keys (`enter select · esc
/// back`); `›` marks the row the cursor is on, `(current)` the session's
/// value and `(default)` the one its settings name. Codex draws some (the
/// Full Access question) over the conversation, from a column to the right,
/// so rows are read from the column of that keys line.
public enum CodexScreens {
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

        public func index(of label: String) -> Int? {
            codexPickerIndexOf(picker: ffi, label: label).map(Int.init)
        }
    }
}
