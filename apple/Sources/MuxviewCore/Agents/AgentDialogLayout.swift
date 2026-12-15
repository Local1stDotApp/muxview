import Foundation

/// A Claude Code dialog sorted into what a native card draws: a title, the
/// code or diff it asks about, its question, its choices and its key hints.
/// It is read from the same screen as the terminal card, and every line of
/// the dialog lands in one part, so the card shows all the terminal does.
/// A dialog that doesn't sort cleanly (no numbered choices, say) has no
/// layout and keeps the terminal card.
public struct AgentDialogLayout: Equatable, Sendable {
    public struct Choice: Equatable, Sendable {
        /// The digit that picks it; nil for an entry without one (a
        /// multi-select question's "Next"), which the arrows reach.
        public var key: String?
        public var label: String
        /// What follows " · " in its line ("auto mode handles these prompts for you").
        public var note: String?
        /// The key its line names last: "shift+tab" for "(shift+tab)".
        public var hint: String?
        /// The lines under it: an option's description.
        public var detail: String?
        /// The terminal's marker (❯) is on it: Enter picks it.
        public var marked: Bool
        /// A multi-select box: false for `[ ]`, true for `[✔]`; nil without one.
        public var checked: Bool?
        /// A rule sets it apart from the choices above ("Chat about this").
        public var setApart: Bool
        /// Its place in the list, entries without a digit included.
        public var position: Int

        public init(key: String?, label: String, note: String? = nil, hint: String? = nil, detail: String? = nil,
                    marked: Bool = false, checked: Bool? = nil, setApart: Bool = false, position: Int) {
            self.key = key
            self.label = label
            self.note = note
            self.hint = hint
            self.detail = detail
            self.marked = marked
            self.checked = checked
            self.setApart = setApart
            self.position = position
        }
    }

    public enum CodeLine: Equatable, Sendable {
        case plain(String)
        case added(String)
        case removed(String)

        public var text: String {
            switch self {
            case .plain(let text), .added(let text), .removed(let text): return text
            }
        }
    }

    public enum Part: Equatable, Sendable {
        /// AskUserQuestion's tabs: "☐ Cache size", "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →".
        case tabs(String)
        /// "Edit file"; the note is what the line puts at its far end.
        case title(String, note: String?)
        /// Words, wrapped lines joined again.
        case text(String)
        /// Lines as the terminal shows them: a diff, a command.
        case code([CodeLine])
        /// What the choices answer, right above them.
        case question(String)
    }

    public var parts: [Part]
    public var choices: [Choice]
    public var footer: String?

    public init(parts: [Part], choices: [Choice], footer: String?) {
        self.parts = parts
        self.choices = choices
        self.footer = footer
    }

    /// The keys a choice's button sends: its digit, or the arrows from the
    /// marked choice to it and Enter, as at the desk.
    public func keys(for choice: Choice) -> [String] {
        if let key = choice.key { return [key] }
        guard let marked = choices.first(where: \.marked) else { return [] }
        let steps = choice.position - marked.position
        return Array(repeating: steps > 0 ? "down" : "up", count: abs(steps)) + ["enter"]
    }

}

/// A blocked agent's dialog: its text as the terminal card shows it, and
/// its native layout when it has one.
public struct AgentDialogRead: Sendable {
    public let text: String
    public let layout: AgentDialogLayout?

    public init(text: String, layout: AgentDialogLayout?) {
        self.text = text
        self.layout = layout
    }
}
