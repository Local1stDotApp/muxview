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
    /// Claude Code starts with Ultracode on, at whatever effort. It holds for
    /// the process, so a session continued without this has it off.
    public var ultracode: Bool

    public init(mode: String? = nil, effort: String? = nil, model: String? = nil, ultracode: Bool = false) {
        self.mode = mode
        self.effort = effort
        self.model = model
        self.ultracode = ultracode
    }

    /// Options kept by an older version have no `ultracode`.
    public init(from decoder: Decoder) throws {
        let kept = try decoder.container(keyedBy: CodingKeys.self)
        mode = try kept.decodeIfPresent(String.self, forKey: .mode)
        effort = try kept.decodeIfPresent(String.self, forKey: .effort)
        model = try kept.decodeIfPresent(String.self, forKey: .model)
        ultracode = try kept.decodeIfPresent(Bool.self, forKey: .ultracode) ?? false
    }

    private static let constants = startConstants()

    /// The Permissions form's modes, plus Bypass permissions. XFiles turns
    /// that one on only for a session it starts, never in a settings file.
    public static let modes = constants.modes
    public static let bypassMode = constants.bypassMode
    /// `claude --effort` levels, lowest first.
    public static let efforts = constants.efforts
    /// The models a running Claude Code's `/model` lists by name.
    public static let liveModels = constants.liveModels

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

    /// Every agent XFiles starts takes them.
    public static func applies(to kind: AgentKind) -> Bool { true }

    public static func modes(for kind: AgentKind) -> [String] { startOptionsModes(kind: kind.ffi) }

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
}
