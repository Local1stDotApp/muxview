import Foundation
import MuxviewFFI

/// How XFiles starts an agent through Herdr: the permissions and the
/// effort of the new process, put on its command line the way a person types
/// them at the desk (`claude --dangerously-skip-permissions --effort max`,
/// `codex --approve-for-me -c model_reasoning_effort="high"`). Unset adds
/// nothing, and the agent's own settings decide. The words are Muxview's
/// Rust core's (`AgentStartOptions`).
public struct AgentStartOptions: Codable, Equatable, Sendable {
    /// One of `modes(for:)`; nil leaves it to the agent's settings.
    public var mode: String?
    /// One of `efforts(for:)`; nil leaves it to the agent.
    public var effort: String?
    /// One of `models(for:)`; nil leaves it to the agent's settings. Given on
    /// the command line it holds for that session only, unlike `/model`,
    /// which Claude Code also saves as the default for new sessions.
    public var model: String?

    public init(mode: String? = nil, effort: String? = nil, model: String? = nil) {
        self.mode = mode
        self.effort = effort
        self.model = model
    }

    private static let constants = startConstants()

    /// The Permissions form's modes, plus Bypass permissions. XFiles turns
    /// that one on only for a session it starts, never in a settings file.
    public static let modes = constants.modes
    public static let bypassMode = constants.bypassMode
    /// `claude --effort` levels, lowest first.
    public static let efforts = constants.efforts
    /// `claude --model` aliases, the ones the Model setting offers.
    public static let models = constants.models

    /// Codex's permission presets, as its `/permissions` lists them: Ask for
    /// approval, Approve for me, Full Access, Read Only.
    public static let codexAsk = constants.codexAsk
    public static let codexApproveForMe = constants.codexApproveForMe
    public static let codexFullAccess = constants.codexFullAccess
    public static let codexReadOnly = constants.codexReadOnly
    public static let codexModes = constants.codexModes

    /// A preset's row in Codex's `/permissions`, in Codex's English.
    public static func codexPresetLabel(_ preset: String) -> String? {
        startOptionsCodexPresetLabel(preset: preset)
    }

    /// `model_reasoning_effort` values, lowest first; `/model` names them
    /// Low, Medium, High, Extra high and Max.
    public static let codexEfforts = constants.codexEfforts

    /// Grok Build's `--permission-mode` values, which are Claude Code's
    /// names, so they read as Claude Code's do; `bypassPermissions` is its
    /// "always-approve".
    public static let grokModes = constants.grokModes
    /// `grok --reasoning-effort`: the levels `/effort` offers on its models.
    public static let grokEfforts = constants.grokEfforts
    /// The Antigravity CLI's `--mode` values, by Claude Code's names
    /// (`accept-edits` is Accept edits); Bypass permissions is its
    /// `--dangerously-skip-permissions`.
    public static let agyModes = constants.agyModes
    /// `agy --effort` levels, lowest first.
    public static let agyEfforts = constants.agyEfforts

    /// Every agent XFiles starts takes them.
    public static func applies(to kind: AgentKind) -> Bool { true }

    public static func modes(for kind: AgentKind) -> [String] { startOptionsModes(kind: kind.ffi) }

    public static func efforts(for kind: AgentKind) -> [String] { startOptionsEfforts(kind: kind.ffi) }

    /// Codex's and Grok Build's models come from the list each keeps
    /// (`CodexModelCatalog`, passed as `codex` for either); without it, none
    /// are offered and a new session starts on the model its settings name.
    /// The Antigravity CLI keeps no such list, so it offers none.
    public static func models(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> [String] {
        startOptionsModels(kind: kind.ffi, codex: codex?.ffi)
    }

    /// The efforts to offer; for Codex and Grok Build, those the model takes
    /// (any listed model's for no model), or the usual ones without its list.
    public static func efforts(for kind: AgentKind, model: String? = nil, codex: CodexModelCatalog?) -> [String] {
        startOptionsEffortsFor(kind: kind.ffi, model: model, codex: codex?.ffi)
    }

    /// The values this version knows for `kind`; one stored by a newer
    /// version is dropped. A Codex or Grok Build model or effort is checked
    /// against the agent's list when it is at hand (`codex`); without it,
    /// any model the agent may take stays.
    public func known(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> AgentStartOptions {
        AgentStartOptions(startOptionsKnown(options: ffi, kind: kind.ffi, codex: codex?.ffi))
    }

    public func isEmpty(for kind: AgentKind) -> Bool { startOptionsIsEmpty(options: ffi, kind: kind.ffi) }

    /// What goes on the agent's command line ahead of its own arguments.
    /// Claude Code takes "default" for Manual, as older versions do.
    public func arguments(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> [String] {
        startOptionsArguments(options: ffi, kind: kind.ffi, codex: codex?.ffi)
    }

    /// The preset a Codex turn ran under, from its `turn_context`: the
    /// sandbox, the approval policy and who reviews approvals. Nil when it
    /// is none of the four (a custom profile).
    public static func codexPreset(approval: String?, reviewer: String?, sandbox: String?) -> String? {
        startOptionsCodexPreset(approval: approval, reviewer: reviewer, sandbox: sandbox)
    }
}

/// A model id from a session log, as people say it: `claude-opus-5-5` is
/// "Opus 5.5". Ids of other makers (Codex's `gpt-5-codex`) stay as written.
public enum AgentModelName {
    public static func display(_ id: String) -> String { agentModelDisplay(id: id) }
}
