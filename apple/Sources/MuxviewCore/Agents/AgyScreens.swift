import Foundation
import MuxviewFFI

/// The screens of every kind of agent, for the parts XFiles reads the same
/// way whichever agent draws them.
public enum AgentScreens {
    /// What the agent shows around its box besides what was typed, or the
    /// terminal's last lines while it shows no box. Empty only when the
    /// terminal is.
    public static func statusLines(kind: AgentKind, screen: String) -> [String] {
        screensStatusLines(kind: kind.ffi, screen: screen)
    }

    /// The keys a dialog's buttons press, with their labels: those that pick
    /// its choices, then the ones its terminal offers around them (arrows
    /// where no choice has a key, Esc, Enter). Grok Build's Esc only moves
    /// to its scrollback, and one of its choices has no key: its own Tab
    /// (the next choice), Enter (the one marked `(●)`) and Ctrl+C (cancel,
    /// as its key hints say) stand in.
    public static func dialogKeys(kind: AgentKind, in dialog: String) -> [(label: String, key: String)] {
        screensDialogKeys(kind: kind.ffi, dialog: dialog).map { (label: $0.label, key: $0.key) }
    }

    /// What a dialog's button sends: its key, except a numbered choice in a
    /// Codex list that takes no digits, where the arrows move from the
    /// marked choice to it and Enter picks it, as at the desk. A digit sent
    /// there did nothing.
    public static func keysPressed(for key: String, kind: AgentKind, in dialog: String) -> [String] {
        screensKeysPressed(key: key, kind: kind.ffi, dialog: dialog)
    }
}
