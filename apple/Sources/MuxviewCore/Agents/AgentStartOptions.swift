import Foundation

/// How XFiles starts an agent through Herdr: the permissions and the
/// effort of the new process, put on its command line the way a person types
/// them at the desk (`claude --dangerously-skip-permissions --effort max`,
/// `codex --approve-for-me -c model_reasoning_effort="high"`). Unset adds
/// nothing, and the agent's own settings decide.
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

    /// The Permissions form's modes, plus Bypass permissions. XFiles turns
    /// that one on only for a session it starts, never in a settings file.
    public static let modes = AgentPermissions.knownModes + [bypassMode]
    public static let bypassMode = "bypassPermissions"
    /// `claude --effort` levels, lowest first.
    public static let efforts = ["low", "medium", "high", "xhigh", "max"]
    /// `claude --model` aliases, the ones the Model setting offers.
    public static let models = AgentClaudeSettings.knownModels

    /// Codex's permission presets, as its `/permissions` lists them (Codex
    /// CLI 0.169): Ask for approval, Approve for me, Full Access, Read Only.
    public static let codexAsk = "on-request"
    public static let codexApproveForMe = "approve-for-me"
    public static let codexFullAccess = "full-access"
    public static let codexReadOnly = "read-only"
    public static let codexModes = [codexAsk, codexApproveForMe, codexFullAccess, codexReadOnly]
    /// A preset's row in Codex's `/permissions`, in Codex's English.
    public static func codexPresetLabel(_ preset: String) -> String? {
        switch preset {
        case codexAsk: return "Ask for approval"
        case codexApproveForMe: return "Approve for me"
        case codexFullAccess: return "Full Access"
        case codexReadOnly: return "Read Only"
        default: return nil
        }
    }

    /// `model_reasoning_effort` values, lowest first; `/model` names them
    /// Low, Medium, High, Extra high and Max.
    public static let codexEfforts = ["low", "medium", "high", "xhigh", "max"]

    /// Grok Build's `--permission-mode` values, which are Claude Code's
    /// names, so they read as Claude Code's do; `bypassPermissions` is its
    /// "always-approve".
    public static let grokModes = ["default", "acceptEdits", "auto", "plan", bypassMode]
    /// `grok --reasoning-effort`: the levels `/effort` offers on its models.
    public static let grokEfforts = ["low", "medium", "high", "xhigh"]
    /// The Antigravity CLI's `--mode` values, by Claude Code's names
    /// (`accept-edits` is Accept edits); Bypass permissions is its
    /// `--dangerously-skip-permissions`.
    public static let agyModes = ["acceptEdits", "auto", "plan", bypassMode]
    /// `agy --effort` levels, lowest first.
    public static let agyEfforts = ["low", "medium", "high", "xhigh", "max"]

    /// Every agent XFiles starts takes them.
    public static func applies(to kind: AgentKind) -> Bool { true }

    public static func modes(for kind: AgentKind) -> [String] {
        switch kind {
        case .claude: return modes
        case .codex: return codexModes
        case .grok: return grokModes
        case .agy: return agyModes
        }
    }

    public static func efforts(for kind: AgentKind) -> [String] {
        switch kind {
        case .claude: return efforts
        case .codex: return codexEfforts
        case .grok: return grokEfforts
        case .agy: return agyEfforts
        }
    }

    /// Codex's and Grok Build's models come from the list each keeps
    /// (`CodexModelCatalog`, passed as `codex` for either); without it, none
    /// are offered and a new session starts on the model its settings name.
    /// The Antigravity CLI keeps no such list, so it offers none.
    public static func models(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> [String] {
        switch kind {
        case .claude: return models
        case .codex, .grok: return codex?.listed.map(\.slug) ?? []
        case .agy: return []
        }
    }

    /// The efforts to offer; for Codex and Grok Build, those the model takes
    /// (any listed model's for no model), or the usual ones without its list.
    public static func efforts(for kind: AgentKind, model: String? = nil, codex: CodexModelCatalog?) -> [String] {
        switch kind {
        case .codex: return codex?.efforts(for: model) ?? codexEfforts
        case .grok:
            guard let levels = codex?.efforts(for: model), !levels.isEmpty else { return grokEfforts }
            return levels
        case .claude, .agy: return efforts(for: kind)
        }
    }

    /// The values this version knows for `kind`; one stored by a newer
    /// version is dropped. A Codex or Grok Build model or effort is checked
    /// against the agent's list when it is at hand (`codex`); without it,
    /// any model the agent may take stays.
    public func known(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> AgentStartOptions {
        if kind == .grok {
            let model = self.model.flatMap { id -> String? in
                guard let codex else { return id.isEmpty ? nil : id }
                return codex.model(id)?.slug
            }
            return AgentStartOptions(
                mode: mode.flatMap { Self.grokModes.contains($0) ? $0 : nil },
                effort: effort.flatMap { Self.efforts(for: .grok, model: model, codex: codex).contains($0) ? $0 : nil },
                model: model
            )
        }
        guard kind == .codex else {
            return AgentStartOptions(
                mode: mode.flatMap { Self.modes(for: kind).contains($0) ? $0 : nil },
                effort: effort.flatMap { Self.efforts(for: kind).contains($0) ? $0 : nil },
                model: model.flatMap { Self.models(for: kind).contains($0) ? $0 : nil }
            )
        }
        let model = self.model.flatMap { slug -> String? in
            guard let codex else { return slug.isEmpty ? nil : slug }
            return codex.model(slug)?.slug
        }
        let effort = self.effort.flatMap { level -> String? in
            let offered = codex.map { $0.efforts(for: model) } ?? CodexModelCatalog.effortOrder
            return offered.contains(level) ? level : nil
        }
        return AgentStartOptions(mode: mode.flatMap { Self.codexModes.contains($0) ? $0 : nil }, effort: effort, model: model)
    }

    public func isEmpty(for kind: AgentKind) -> Bool {
        let options = known(for: kind)
        return options.mode == nil && options.effort == nil && options.model == nil
    }

    /// What goes on the agent's command line ahead of its own arguments.
    /// Claude Code takes "default" for Manual, as older versions do.
    public func arguments(for kind: AgentKind, codex: CodexModelCatalog? = nil) -> [String] {
        let options = known(for: kind, codex: codex)
        var words: [String] = []
        switch kind {
        case .claude:
            if let mode = options.mode {
                words += mode == Self.bypassMode ? ["--dangerously-skip-permissions"] : ["--permission-mode", mode]
            }
            if let model = options.model { words += ["--model", model] }
            if let effort = options.effort { words += ["--effort", effort] }
        case .codex:
            switch options.mode {
            case Self.codexAsk?: words += ["--sandbox", "workspace-write", "--ask-for-approval", "on-request"]
            case Self.codexApproveForMe?: words += ["--approve-for-me"]
            case Self.codexFullAccess?: words += ["--sandbox", "danger-full-access", "--ask-for-approval", "never"]
            case Self.codexReadOnly?: words += ["--sandbox", "read-only", "--ask-for-approval", "on-request"]
            default: break
            }
            if let model = options.model { words += ["--model", model] }
            if let effort = options.effort { words += ["-c", "model_reasoning_effort=\"\(effort)\""] }
        case .grok:
            if let mode = options.mode { words += ["--permission-mode", mode] }
            if let model = options.model { words += ["--model", model] }
            if let effort = options.effort { words += ["--reasoning-effort", effort] }
        case .agy:
            switch options.mode {
            case Self.bypassMode?: words += ["--dangerously-skip-permissions"]
            case "acceptEdits"?: words += ["--mode", "accept-edits"]
            case let mode?: words += ["--mode", mode]
            case nil: break
            }
            if let model = options.model { words += ["--model", model] }
            if let effort = options.effort { words += ["--effort", effort] }
        }
        return words
    }

    /// The preset a Codex turn ran under, from its `turn_context`: the
    /// sandbox, the approval policy and who reviews approvals. Nil when it
    /// is none of the four (a custom profile).
    public static func codexPreset(approval: String?, reviewer: String?, sandbox: String?) -> String? {
        switch sandbox {
        case "read-only": return codexReadOnly
        case "danger-full-access": return approval == "never" ? codexFullAccess : nil
        case "workspace-write":
            if let reviewer, reviewer != "user" { return codexApproveForMe }
            return approval == "on-request" ? codexAsk : nil
        default: return nil
        }
    }
}

/// A model id from a session log, as people say it: `claude-opus-5-5` is
/// "Opus 5.5". Ids of other makers (Codex's `gpt-5-codex`) stay as written.
public enum AgentModelName {
    public static func display(_ id: String) -> String {
        var rest = id.trimmingCharacters(in: .whitespaces)
        var suffix = ""
        if rest.lowercased().hasSuffix("[1m]") {
            rest = String(rest.dropLast(4))
            suffix = " (1M)"
        }
        guard rest.lowercased().hasPrefix("claude-") else { return id }
        // Dated snapshots end in -YYYYMMDD.
        var parts = rest.dropFirst("claude-".count).split(separator: "-").map(String.init)
        if let last = parts.last, last.count == 8, last.allSatisfy(\.isNumber) { parts.removeLast() }
        let numbers = parts.filter { $0.allSatisfy(\.isNumber) && !$0.isEmpty }
        let words = parts.filter { !$0.allSatisfy(\.isNumber) }
        // Older ids put the version first (claude-3-5-sonnet); newer ones the family.
        guard let family = words.first, words.count == 1, !numbers.isEmpty else { return id }
        return family.prefix(1).uppercased() + family.dropFirst() + " " + numbers.joined(separator: ".") + suffix
    }
}
