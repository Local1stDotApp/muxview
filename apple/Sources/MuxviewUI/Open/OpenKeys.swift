#if canImport(UIKit)
import UIKit

/// The keys that move between what is open, the same on a phone's row and in
/// an app's tabs. Holding ⌘ lists them.
@MainActor
public enum OpenKeys {
    public enum Action: String {
        case next, previous, waiting, overview, close, newTerminal, newSession
    }

    /// `offersNew`: the app opens a terminal with ⌘T and a session with ⌘N.
    public static func commands(
        count: Int, offersNew: Bool, target: AnyObject, move: Selector, pick: Selector
    ) -> [UIKeyCommand] {
        guard count > 0 else { return [] }
        func key(_ action: Action, _ input: String, _ flags: UIKeyModifierFlags, _ title: String) -> UIKeyCommand {
            let command = UIKeyCommand(
                title: MuxviewL10n.string(title), action: move, input: input, modifierFlags: flags, propertyList: action.rawValue
            )
            command.discoverabilityTitle = command.title
            // Before the system's own use of Tab, and a terminal's.
            command.wantsPriorityOverSystemBehavior = true
            return command
        }
        var keys: [UIKeyCommand] = []
        if count > 1 {
            keys.append(key(.next, "\t", .control, "agent_open_key_next"))
            keys.append(key(.previous, "\t", [.control, .shift], "agent_open_key_previous"))
        }
        keys.append(key(.waiting, "j", .command, "agent_open_key_waiting"))
        keys.append(key(.overview, "\\", [.command, .shift], "agent_open_show_all"))
        keys.append(key(.close, "w", .command, "agent_close"))
        if offersNew {
            keys.append(key(.newTerminal, "t", .command, "agent_open_terminal"))
            keys.append(key(.newSession, "n", .command, "agent_new_session"))
        }
        // The numbers work without crowding the list.
        for number in 1...9 where number <= count || number == 9 {
            let command = UIKeyCommand(action: pick, input: String(number), modifierFlags: .command)
            command.wantsPriorityOverSystemBehavior = true
            keys.append(command)
        }
        return keys
    }

    /// The next page after `page` whose agent waits for the person, around the end.
    public static func nextWaiting(in all: [OpenPage], after page: OpenPage?) -> OpenPage? {
        guard !all.isEmpty else { return nil }
        let start = page.flatMap { current in all.firstIndex { $0 === current } } ?? -1
        return (1...all.count).lazy
            .map { all[(start + $0 + all.count) % all.count] }
            .first { $0.tone == .waiting && $0 !== page }
    }

    /// "Show Everything Open" and "New session", for an app's own menus.
    public static var showAllTitle: String { MuxviewL10n.string("agent_open_show_all") }
    public static var newSessionTitle: String { MuxviewL10n.string("agent_new_session") }

    public static func action(of command: UIKeyCommand) -> Action? {
        (command.propertyList as? String).flatMap(Action.init)
    }

    /// iOS hands ⌃Tab to the text view with the keyboard before it looks at
    /// the key commands around it. Such a view asks here first, in its
    /// `pressesBegan`: true when the key moved on and isn't the text's.
    public static func takesTab(_ presses: Set<UIPress>, from view: UIResponder) -> Bool {
        guard let key = presses.lazy.compactMap(\.key).first(where: { $0.keyCode == .keyboardTab }) else { return false }
        let flags = key.modifierFlags.intersection([.control, .shift, .alternate, .command])
        guard flags.contains(.control) else { return false }
        for responder in sequence(first: view, next: \.next) {
            guard let command = responder.keyCommands?.first(where: { $0.input == "\t" && $0.modifierFlags == flags }),
                  let action = command.action
            else { continue }
            return UIApplication.shared.sendAction(action, to: responder, from: command, for: nil)
        }
        return false
    }
}
#endif
