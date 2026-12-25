#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One setting with a few known values, applied when a row is tapped: the
/// tapped row spins until the file is written, and a later tap waits its turn
/// instead of being dropped.
@MainActor
final class AgentChoiceViewController: UITableViewController {
    struct Option {
        /// nil stands for "not set": the key is left out of the file.
        var value: String?
        var title: String
        var detail: String?
    }

    private let titleText: String
    private let footer: String?
    private var options: [Option]
    private var selected: String?
    /// Lets the person type a value the list does not have.
    private let allowsOther: Bool
    private let apply: (String?) async throws -> Void
    private var applying: String??
    private var queued: String??
    private let identifier: String

    init(
        title: String,
        footer: String?,
        options: [Option],
        selected: String?,
        allowsOther: Bool = false,
        identifier: String,
        apply: @escaping (String?) async throws -> Void
    ) {
        titleText = title
        self.footer = footer
        self.options = options
        self.selected = selected
        self.allowsOther = allowsOther
        self.identifier = identifier
        self.apply = apply
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = titleText
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.accessibilityIdentifier = identifier
        if let selected, !options.contains(where: { $0.value == selected }) {
            options.append(Option(value: selected, title: selected, detail: nil))
        }
    }

    override func numberOfSections(in tableView: UITableView) -> Int { 1 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        options.count + (allowsOther ? 1 : 0)
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? { footer }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        var content = UIListContentConfiguration.subtitleCell()
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        content.textToSecondaryTextVerticalPadding = 3
        if indexPath.row < options.count {
            let option = options[indexPath.row]
            content.text = option.title
            content.secondaryText = option.detail
            if case .some(let pending) = applying, pending == option.value {
                cell.accessoryView = AgentRowSpinner.view()
            } else if case .some(let next) = queued, next == option.value {
                cell.accessoryView = AgentRowSpinner.view()
            } else if applying == nil, queued == nil, option.value == selected {
                cell.accessoryType = .checkmark
            }
            cell.accessibilityIdentifier = "\(identifier)-\(option.value ?? "unset")"
        } else {
            content.text = MuxviewL10n.string("agent_other_value")
            content.textProperties.color = VisualTokens.accent
            cell.accessibilityIdentifier = "\(identifier)-other"
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        if indexPath.row < options.count {
            choose(options[indexPath.row].value)
        } else {
            askForOther()
        }
    }

    private func askForOther() {
        let alert = UIAlertController(title: titleText, message: nil, preferredStyle: .alert)
        alert.addTextField { field in
            field.autocapitalizationType = .none
            field.autocorrectionType = .no
            field.smartDashesType = .no
            field.text = self.selected
            field.accessibilityIdentifier = "\(self.identifier)-field"
        }
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default) { [weak self, weak alert] _ in
            guard let self, let text = alert?.textFields?.first?.text?.trimmingCharacters(in: .whitespaces) else { return }
            let value: String? = text.isEmpty ? nil : text
            if let value, !self.options.contains(where: { $0.value == value }) {
                self.options.append(Option(value: value, title: value, detail: nil))
            }
            self.choose(value)
        })
        present(alert, animated: true)
    }

    private func choose(_ value: String?) {
        if applying != nil {
            // One write at a time to the same file; the latest tap goes next.
            queued = .some(value)
            tableView.reloadData()
            return
        }
        guard value != selected else { return }
        applying = .some(value)
        tableView.reloadData()
        Task { [weak self] in
            guard let self else { return }
            do {
                try await self.apply(value)
                self.selected = value
            } catch {
                AgentAlert.show(error, from: self)
            }
            self.applying = nil
            if case .some(let next) = self.queued {
                self.queued = nil
                self.choose(next)
            } else {
                self.tableView.reloadData()
            }
        }
    }
}

/// Claude Code's installed plugins with a switch each, saved to
/// `enabledPlugins` in `settings.json`.
@MainActor
final class AgentPluginsViewController: UITableViewController {
    private let context: AgentContext
    private var installed: [String]
    private var enabled: [String: Bool]
    private var writing: Set<String> = []

    init(context: AgentContext, installed: [String], enabled: [String: Bool]) {
        self.context = context
        self.installed = installed
        self.enabled = enabled
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = MuxviewL10n.string("agent_plugins")
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.accessibilityIdentifier = "agent-plugins"
    }

    override func numberOfSections(in tableView: UITableView) -> Int { 1 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        max(installed.count, 1)
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        MuxviewL10n.format("agent_saved_to", "settings.json", context.hostName)
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.selectionStyle = .none
        var content = UIListContentConfiguration.subtitleCell()
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        guard indexPath.row < installed.count else {
            content.text = MuxviewL10n.string("agent_none_yet")
            content.textProperties.color = VisualTokens.metaLabel
            cell.contentConfiguration = content
            return cell
        }
        let key = installed[indexPath.row]
        let parts = AgentPlugins.split(key)
        content.text = parts.name
        content.secondaryText = parts.marketplace
        content.image = UIImage(systemName: "puzzlepiece.extension")
        content.imageProperties.tintColor = VisualTokens.documentTint
        cell.contentConfiguration = content
        if writing.contains(key) {
            cell.accessoryView = AgentRowSpinner.view()
        } else {
            let toggle = UISwitch()
            toggle.isOn = enabled[key] ?? false
            toggle.accessibilityIdentifier = "agent-plugin-\(parts.name)"
            toggle.addAction(UIAction { [weak self, weak toggle] _ in
                guard let self, let toggle else { return }
                self.set(key, enabled: toggle.isOn)
            }, for: .valueChanged)
            cell.accessoryView = toggle
        }
        return cell
    }

    private func set(_ key: String, enabled on: Bool) {
        writing.insert(key)
        tableView.reloadData()
        let path = (context.home.path as NSString).appendingPathComponent("settings.json")
        let context = self.context
        Task { [weak self] in
            do {
                // Read again at save time, so other changes to the file are kept.
                let current = try await context.files.read(path) ?? Data()
                let next = try AgentClaudeSettings.applying(plugin: key, enabled: on, to: current)
                try await context.files.write(next, folder: context.home.path, name: "settings.json", makeFolder: false)
                self?.enabled[key] = on
            } catch {
                if let self { AgentAlert.show(error, from: self) }
            }
            self?.writing.remove(key)
            self?.tableView.reloadData()
        }
    }
}

/// Codex's installed plugins. Codex installs and turns them on and off
/// itself (`/plugins`), so they are listed, not switched.
@MainActor
final class CodexPluginsViewController: UITableViewController {
    private let context: AgentContext
    private let plugins: [CodexPlugin]

    init(context: AgentContext, plugins: [CodexPlugin]) {
        self.context = context
        self.plugins = plugins
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = MuxviewL10n.string("agent_plugins")
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.accessibilityIdentifier = "agent-plugins"
    }

    override func numberOfSections(in tableView: UITableView) -> Int { 1 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        max(plugins.count, 1)
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        MuxviewL10n.string("agent_codex_plugins_footer")
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        var content = UIListContentConfiguration.subtitleCell()
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        guard indexPath.row < plugins.count else {
            cell.selectionStyle = .none
            content.text = MuxviewL10n.string("agent_none_yet")
            content.textProperties.color = VisualTokens.metaLabel
            cell.contentConfiguration = content
            return cell
        }
        let plugin = plugins[indexPath.row]
        content.text = plugin.displayName
        content.secondaryText = [plugin.summary, [plugin.version, plugin.marketplace].compactMap { $0 }.joined(separator: " · ")]
            .compactMap { $0 }.joined(separator: "\n")
        content.image = UIImage(systemName: "puzzlepiece.extension")
        content.imageProperties.tintColor = VisualTokens.documentTint
        cell.contentConfiguration = content
        // A tap shows the plugin's folder, where the app has a file browser.
        if context.canShowFiles {
            cell.accessoryType = .disclosureIndicator
        } else {
            cell.selectionStyle = .none
        }
        cell.accessibilityIdentifier = "agent-plugin-\(plugin.name)"
        return cell
    }

    /// The plugin's folder in Files: its skills, its manifest.
    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard indexPath.row < plugins.count, context.canShowFiles else { return }
        context.showInFiles(path: plugins[indexPath.row].folder)
    }
}

/// Words for setting values, and the read-change-write of the settings files.
@MainActor
enum AgentSettingsCopy {
    static func modelTitle(_ model: String?) -> String {
        guard let model else { return MuxviewL10n.string("agent_mode_unset") }
        switch model {
        // Product names; not translated.
        case "opus": return "Opus"
        case "sonnet": return "Sonnet"
        case "haiku": return "Haiku"
        case "fable": return "Fable"
        case "opusplan": return MuxviewL10n.string("agent_model_opusplan")
        default: return model
        }
    }

    static func modelDetail(_ model: String?, agent: AgentKind) -> String? {
        switch model {
        case nil: return MuxviewL10n.format("agent_unset_detail", agent.displayName)
        case "opusplan": return MuxviewL10n.string("agent_model_opusplan_detail")
        default: return nil
        }
    }

    /// A mode's name. Bypass permissions is named too, though only XFiles'
    /// start options offer it: a settings file may still say it.
    static func modeTitle(_ mode: String?) -> String {
        guard let mode else { return MuxviewL10n.string("agent_mode_unset") }
        if let key = codexPresetKey(mode) { return MuxviewL10n.string(key) }
        return AgentStartOptions.modes.contains(mode) ? MuxviewL10n.string("agent_mode_\(mode)") : mode
    }

    /// A mode's detail for `kind`: the Antigravity CLI's auto mode asks for
    /// less than Claude Code's.
    static func modeDetail(_ mode: String?, kind: AgentKind) -> String? {
        if kind == .agy, mode == "auto" { return MuxviewL10n.string("agent_mode_auto_agy_detail") }
        return modeDetail(mode)
    }

    static func modeDetail(_ mode: String?) -> String? {
        guard let mode else { return MuxviewL10n.string("agent_mode_unset_detail") }
        if let key = codexPresetKey(mode) { return MuxviewL10n.string(key + "_detail") }
        return AgentStartOptions.modes.contains(mode) ? MuxviewL10n.string("agent_mode_\(mode)_detail") : nil
    }

    /// Codex's `/permissions` presets have their own names.
    private static func codexPresetKey(_ mode: String) -> String? {
        switch mode {
        case AgentStartOptions.codexAsk: return "agent_codex_preset_ask"
        case AgentStartOptions.codexApproveForMe: return "agent_codex_preset_approve_for_me"
        case AgentStartOptions.codexFullAccess: return "agent_codex_preset_full_access"
        case AgentStartOptions.codexReadOnly: return "agent_codex_preset_read_only"
        default: return nil
        }
    }

    static func effortTitle(_ effort: String?) -> String {
        guard let effort else { return MuxviewL10n.string("agent_mode_unset") }
        if AgentStartOptions.efforts.contains(effort) || AgentStartOptions.codexEfforts.contains(effort) || effort == "ultra" {
            return MuxviewL10n.string("agent_effort_\(effort)")
        }
        // A level Codex has and this version does not name ("minimal"): as Codex writes it.
        return effort.prefix(1).uppercased() + effort.dropFirst()
    }

    /// "Bypass permissions · Effort: Max · Ultracode", or nil when XFiles adds nothing.
    static func startSummary(_ options: AgentStartOptions, context: AgentContext) -> String? {
        let kind = context.kind
        guard AgentStartOptions.applies(to: kind) else { return nil }
        let known = options.known(for: kind, codex: context.codexModels)
        let parts = [
            known.mode.map(modeTitle),
            known.model.map { context.modelTitle($0) },
            known.effort.map { MuxviewL10n.format("agent_effort_value", effortTitle($0)) },
            known.ultracode ? MuxviewL10n.string("agent_ultracode") : nil,
        ].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    static func codexTitle(_ value: String?, key: String) -> String {
        guard let value else { return MuxviewL10n.string("agent_mode_unset") }
        let known = key == CodexConfigToml.approvalPolicy ? CodexConfigToml.approvalPolicies : CodexConfigToml.sandboxModes
        guard known.contains(value) else { return value }
        return MuxviewL10n.string("agent_codex_\(value.replacingOccurrences(of: "-", with: "_"))")
    }

    static func codexDetail(_ value: String?, key: String) -> String? {
        guard let value else { return MuxviewL10n.format("agent_unset_detail", AgentKind.codex.displayName) }
        let known = key == CodexConfigToml.approvalPolicy ? CodexConfigToml.approvalPolicies : CodexConfigToml.sandboxModes
        guard known.contains(value) else { return nil }
        return MuxviewL10n.string("agent_codex_\(value.replacingOccurrences(of: "-", with: "_"))_detail")
    }

    /// Reads `settings.json` again, changes it, and writes it back.
    static func editSettings(_ context: AgentContext, _ change: (Data) throws -> Data) async throws {
        let path = (context.home.path as NSString).appendingPathComponent("settings.json")
        let next = try change(try await context.files.read(path) ?? Data())
        try await context.files.write(next, folder: context.home.path, name: "settings.json", makeFolder: false)
    }

    /// Reads `config.toml` again, changes it, and writes it back.
    static func editConfig(_ context: AgentContext, _ change: (String) -> String) async throws {
        let path = (context.home.path as NSString).appendingPathComponent("config.toml")
        let current = try await context.files.read(path).map { String(decoding: $0, as: UTF8.self) } ?? ""
        try await context.files.write(Data(change(current).utf8), folder: context.home.path, name: "config.toml", makeFolder: false)
    }
}
#endif
