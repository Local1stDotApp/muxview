import Foundation
import MuxviewFFI

/// What comes after a pick in one of Codex's pickers.
public enum CodexPickStep: Equatable, Sendable {
    /// Codex shows another step (a model's reasoning levels, "More
    /// reasoning…", the Full Access question, or the list again after Cancel).
    case picker(CodexScreens.Picker)
    /// Codex is back at its box; its footer as it reads now.
    case done(CodexScreens.Footer?)
}

/// Changing a running Codex session from the phone through Codex's own
/// `/model` and `/permissions` pickers and Shift+Tab, as at the desk (see
/// `CodexScreens`). The app shows each step's rows in Codex's words and
/// presses the keys for the row picked. Nothing is written: where Codex's
/// Enter would also save the pick as the default (`enter default`), only
/// `s` (this session only) is pressed, and a step that offers no `s` is
/// left. Every call blocks; run it off the main actor.
extension AgentRemote {
    /// Codex's footer now; nil while its box is not on screen. `tries` reads
    /// again while a picker is still closing.
    public func codexFooter(_ agent: HerdrAgent, tries: Int = 1) throws -> CodexScreens.Footer? {
        try core { try $0.codexFooter(agent: agent.ffi, tries: Int32(clamping: tries)) }.map(CodexScreens.Footer.init)
    }

    /// One look at a resting Codex's screen: a picker or question it waits
    /// at though Herdr reads it as idle, what it runs in the background, and
    /// its footer.
    public func codexScreen(_ agent: HerdrAgent) throws -> CodexScreens.Look {
        CodexScreens.Look(try core { try $0.codexScreen(agent: agent.ffi) })
    }

    /// Types `command` (`/model`, `/permissions`) into an idle Codex whose
    /// box is empty and returns the picker it opens.
    public func openCodexPicker(_ agent: HerdrAgent, command: String) throws -> CodexScreens.Picker {
        CodexScreens.Picker(try core { try $0.openCodexPicker(agent: agent.ffi, command: command) })
    }

    /// Picks `row` of `shown`, the step the app showed: `s` where Codex
    /// offers it, else Enter. Returns what Codex shows next.
    public func pickCodexRow(_ agent: HerdrAgent, in shown: CodexScreens.Picker, row: Int) throws -> CodexPickStep {
        CodexPickStep(try core { try $0.pickCodexRow(agent: agent.ffi, shown: shown.ffi, row: Int32(clamping: row)) })
    }

    /// Whether the footer names the level and model just picked. Codex's
    /// default level may read as "default".
    static func footer(_ footer: CodexScreens.Footer, shows effort: String?, model: String?, isDefault: Bool) -> Bool {
        if let model, footer.model.caseInsensitiveCompare(model) != .orderedSame { return false }
        guard let effort else { return true }
        return footer.effort == effort || (footer.effort == nil && isDefault)
    }

    /// Esc until Codex is back at its box, as at the desk; each Esc goes
    /// back one step.
    public func closeCodexPicker(_ agent: HerdrAgent) throws {
        try core { try $0.closeCodexPicker(agent: agent.ffi) }
    }

    /// Shift+Tab until the footer shows Plan mode `on` (or off). Codex cycles
    /// Default and Plan. Returns the footer as it reads then.
    public func setCodexPlan(_ agent: HerdrAgent, on: Bool) throws -> CodexScreens.Footer {
        CodexScreens.Footer(try core { try $0.setCodexPlan(agent: agent.ffi, on: on) })
    }
}
