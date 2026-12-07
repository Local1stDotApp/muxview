#if canImport(UIKit)
import GameController
import MuxviewCore
import UIKit

/// Completion in the message box, as the CLIs complete what is typed into
/// their own: `/` at the start offers the agent's commands, `@` before a word
/// offers files and folders, and for Claude Code the next message it suggests
/// in its empty box. The list floats above the box. A tap takes a row; with a
/// keyboard, ↑ and ↓ move, Tab takes the row, Return takes it (and sends a
/// command, as the CLI runs it), and Esc closes the list until the word
/// changes. Tab in the empty box takes the suggestion. It only reads.
@MainActor
final class AgentComposerCompletion: NSObject, UITableViewDataSource, UITableViewDelegate {
    enum Note: Equatable {
        case looking
        case failed(String)
    }

    private enum Row {
        case item(AgentCompletionItem, picked: Bool)
        case note(Note)
        case suggestion(String)
    }

    /// The floating list; the screen puts it above the box and shows it while `shows`.
    let view = FloatingGlassChrome.makeEffectView(cornerRadius: 22, interactive: false)
    private let table = UITableView(frame: .zero, style: .plain)
    private lazy var tableHeight = table.heightAnchor.constraint(equalToConstant: 0)

    private let kind: AgentKind
    private let home: AgentHome
    private let remote: () -> AgentRemote?
    private let folder: () -> String?

    /// The box's text and caret after a row or the suggestion was taken, and whether it goes out now.
    var onTake: ((_ text: String, _ cursor: Int, _ sends: Bool) -> Void)?
    /// The list appeared, changed or went: the screen lays its controls out again.
    var onChange: (() -> Void)?

    /// The word the caret is in, while its rows show or load.
    private var word: AgentCompletionToken?
    private var items: [AgentCompletionItem] = []
    /// The row Tab and Return take: the first with a keyboard, none on touch.
    private var picked = -1
    /// Files still being looked for, or why the rows could not be read.
    private var note: Note?
    /// The next message Claude Code suggests in its empty box.
    private(set) var suggestion: String?
    /// Esc put the suggestion away; a new one shows again.
    private var suggestionShut = false
    /// The word Esc closed the list on; it stays closed until the word changes.
    private var dismissed: AgentCompletionToken?
    private var text = ""
    private var rows: [Row] = []
    private var loading: Task<Void, Never>?
    private var looks: Task<Void, Never>?
    /// The agent was busy when last told: its next idle moment brings a suggestion.
    private var working = true

    private struct Kept<Value> {
        let key: String
        let value: Value
        let at: Date
    }

    // What the server listed is kept a little while, so a word typed letter
    // by letter costs one listing, not one a key.
    private var commands: Kept<[AgentCommand]>?
    private var listing: Kept<(query: String, paths: [String])>?
    /// A new command or file shows within this.
    private static let listSeconds: TimeInterval = 30

    init(kind: AgentKind, home: AgentHome, remote: @escaping () -> AgentRemote?, folder: @escaping () -> String?) {
        self.kind = kind
        self.home = home
        self.remote = remote
        self.folder = folder
        super.init()
        table.backgroundColor = .clear
        table.separatorStyle = .none
        table.rowHeight = UITableView.automaticDimension
        table.estimatedRowHeight = 44
        table.contentInset = UIEdgeInsets(top: 6, left: 0, bottom: 6, right: 0)
        table.contentInsetAdjustmentBehavior = .never
        table.delaysContentTouches = false
        table.dataSource = self
        table.delegate = self
        table.register(CompletionCell.self, forCellReuseIdentifier: CompletionCell.id)
        table.accessibilityIdentifier = "agent-completion"
        table.accessibilityLabel = MuxviewL10n.string("agent_completion_list")
        table.translatesAutoresizingMaskIntoConstraints = false
        view.contentView.addSubview(table)
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: view.layer)
        NSLayoutConstraint.activate([
            table.topAnchor.constraint(equalTo: view.contentView.topAnchor),
            table.bottomAnchor.constraint(equalTo: view.contentView.bottomAnchor),
            table.leadingAnchor.constraint(equalTo: view.contentView.leadingAnchor),
            table.trailingAnchor.constraint(equalTo: view.contentView.trailingAnchor),
            tableHeight,
        ])
        view.isHidden = true
    }

    /// Whether the list has rows to show.
    var shows: Bool { !rows.isEmpty }
    private var listShows: Bool { word != nil && (!items.isEmpty || note != nil) }
    private var suggestionShows: Bool { !listShows && suggestion != nil && !suggestionShut && text.isEmpty }

    /// A keyboard is in use: the first row starts picked, and Return takes it.
    private var keyboard = false

    // MARK: - Following the box

    /// Follows the box: call whenever its text or caret moves, or it gains or
    /// loses the focus. `keyPressedAt` is when a hardware key was last pressed in it.
    func follow(text: String, selection: NSRange, composing: Bool, focused: Bool, keyPressedAt: Date?) {
        self.text = text
        // A keyboard GameController knows, or one just typed on: the first is
        // not always known yet when the first word is typed.
        keyboard = GCKeyboard.coalesced != nil || keyPressedAt.map { Date().timeIntervalSince($0) < 2 } == true
        let next = focused && !composing && selection.length == 0
            ? AgentCompletion.token(text: text, cursor: selection.location) : nil
        guard let next else {
            close()
            return
        }
        if next == word, listShows || loading != nil {
            redraw()
            return
        }
        if next == dismissed {
            redraw()
            return
        }
        dismissed = nil
        word = next
        loading?.cancel()
        loading = Task { [weak self] in
            // Commands come from memory after the first look; files need a look on the server.
            try? await Task.sleep(for: .milliseconds(next.kind == .command ? 40 : 120))
            guard !Task.isCancelled else { return }
            await self?.load(next)
        }
        redraw()
    }

    private func load(_ wanted: AgentCompletionToken) async {
        let slow: Task<Void, Never>? = wanted.kind == .file ? Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(350))
            guard let self, !Task.isCancelled, word == wanted, items.isEmpty else { return }
            note = .looking
            redraw()
        } : nil
        defer { slow?.cancel() }
        do {
            let found = try await rows(for: wanted)
            guard !Task.isCancelled, word == wanted else { return }
            // No match closes the list, as the CLIs' menus close.
            items = found
            picked = !found.isEmpty && keyboard ? 0 : -1
            note = nil
        } catch {
            guard !Task.isCancelled, word == wanted else { return }
            items = []
            picked = -1
            note = .failed(error.localizedDescription)
        }
        loading = nil
        redraw()
    }

    private func rows(for word: AgentCompletionToken) async throws -> [AgentCompletionItem] {
        switch word.kind {
        case .command:
            return AgentCompletion.commandItems(try await commandList(), query: word.query, kind: kind)
        case .file:
            guard let cwd = folder() else { return [] }
            return AgentCompletion.fileItems(try await files(cwd: cwd, query: word.query), query: word.query, kind: kind)
        }
    }

    private func commandList() async throws -> [AgentCommand] {
        let cwd = folder()
        let key = cwd ?? ""
        if let kept = commands, kept.key == key, Date().timeIntervalSince(kept.at) < Self.listSeconds { return kept.value }
        guard let remote = remote() else { return AgentCompletion.builtIn(kind) }
        let home = self.home
        let read = try await BlockingWork.run(priority: .userInitiated) { try remote.commands(home: home, cwd: cwd) }
        commands = Kept(key: key, value: read, at: Date())
        return read
    }

    private func files(cwd: String, query: String) async throws -> [String] {
        if let kept = listing, kept.key == cwd, Date().timeIntervalSince(kept.at) < Self.listSeconds,
           let narrowed = AgentFileSearch.narrowed(listedFor: kept.value.query, paths: kept.value.paths, query: query) {
            return narrowed
        }
        guard let remote = remote() else { return [] }
        let read = try await BlockingWork.run(priority: .userInitiated) { try remote.completionFiles(cwd: cwd, query: query) }
        listing = Kept(key: cwd, value: (query, read), at: Date())
        return read
    }

    func close() {
        loading?.cancel()
        loading = nil
        word = nil
        items = []
        picked = -1
        note = nil
        redraw()
    }

    // MARK: - Keys

    /// The keys the list takes now, for the box's key commands.
    var keyInputs: [String] {
        if listShows {
            var keys = [UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow, UIKeyCommand.inputEscape]
            if !items.isEmpty { keys.append("\t") }
            if picked >= 0 { keys.append("\r") }
            return keys
        }
        return suggestionShows ? ["\t", UIKeyCommand.inputEscape] : []
    }

    func press(_ input: String) {
        switch input {
        case UIKeyCommand.inputDownArrow: move(1)
        case UIKeyCommand.inputUpArrow: move(-1)
        case "\t": if listShows { take(max(picked, 0), byReturn: false) } else { takeSuggestion() }
        case "\r": take(picked, byReturn: true)
        case UIKeyCommand.inputEscape:
            if listShows {
                dismissed = word
                close()
            } else {
                suggestionShut = true
                redraw()
            }
        default: break
        }
    }

    private func move(_ step: Int) {
        guard !items.isEmpty else { return }
        picked = picked < 0 ? (step > 0 ? 0 : items.count - 1) : (picked + step + items.count) % items.count
        redraw()
        table.scrollToRow(at: IndexPath(row: picked, section: 0), at: .none, animated: false)
    }

    private func take(_ index: Int, byReturn: Bool) {
        guard items.indices.contains(index), let word else { return }
        let item = items[index]
        let edit = AgentCompletion.apply(text: text, token: word, item: item)
        let sends = byReturn && item.enterSends
        var taken = edit.text
        if sends {
            while let last = taken.unicodeScalars.last, CharacterSet.whitespacesAndNewlines.contains(last) {
                taken.unicodeScalars.removeLast()
            }
        }
        close()
        // A folder goes on listing what is inside it: the box moved, so the list follows.
        onTake?(taken, min(edit.cursor, (taken as NSString).length), sends)
    }

    private func takeSuggestion() {
        guard let suggestion else { return }
        onTake?(suggestion, (suggestion as NSString).length, false)
    }

    // MARK: - Claude Code's suggested next message

    /// What Herdr says of the agent, after each look: its first idle moment
    /// after work brings Claude Code's suggestion; work takes it away.
    func live(_ agent: HerdrAgent?) {
        guard let agent, agent.status.acceptsPrompt else {
            working = true
            dropSuggestion()
            return
        }
        guard working else { return }
        working = false
        guard kind == .claude, let remote = remote() else { return }
        looks?.cancel()
        looks = Task { [weak self] in
            // Claude Code writes its suggestion a moment after its turn ends.
            var waited = 0
            for at in [800, 2500, 6000] {
                try? await Task.sleep(for: .milliseconds(at - waited))
                waited = at
                guard !Task.isCancelled else { return }
                let found = try? await BlockingWork.run(priority: .utility) { try remote.promptSuggestion(agent) }
                guard let self, !Task.isCancelled else { return }
                if let found = found ?? nil {
                    if found != suggestion { suggestionShut = false }
                    suggestion = found
                    redraw()
                    return
                }
            }
        }
    }

    /// A message went out: what was suggested is past.
    func dropSuggestion() {
        looks?.cancel()
        looks = nil
        guard suggestion != nil else { return }
        suggestion = nil
        redraw()
    }

    // MARK: - Drawing

    private func redraw() {
        if listShows {
            rows = items.isEmpty
                ? (note.map { [Row.note($0)] } ?? [])
                : items.enumerated().map { Row.item($0.element, picked: $0.offset == picked) }
        } else if suggestionShows, let suggestion {
            rows = [.suggestion(suggestion)]
        } else {
            rows = []
        }
        let offset = table.contentOffset
        table.reloadData()
        if !rows.isEmpty {
            table.layoutIfNeeded()
            let font = UIFont.preferredFont(forTextStyle: .body)
            let most = (max(44, ceil(font.lineHeight) + 20)) * 5.5 + 12
            tableHeight.constant = min(table.contentSize.height + 12, most)
            table.isScrollEnabled = table.contentSize.height + 12 > most
            if picked < 0, !table.isTracking { table.contentOffset = CGPoint(x: 0, y: -6) } else { table.contentOffset = offset }
        }
        view.accessibilityElementsHidden = rows.isEmpty
        onChange?()
    }

    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { rows.count }

    func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: CompletionCell.id, for: indexPath) as! CompletionCell
        switch rows[indexPath.row] {
        case let .item(item, picked): cell.show(item: item, picked: picked)
        case let .note(note): cell.show(note: note)
        case let .suggestion(text): cell.show(suggestion: text, keycap: keyboard || GCKeyboard.coalesced != nil)
        }
        return cell
    }

    func tableView(_ tableView: UITableView, shouldHighlightRowAt indexPath: IndexPath) -> Bool {
        if case .note = rows[indexPath.row] { return false }
        return true
    }

    func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: false)
        switch rows[indexPath.row] {
        case .item: take(indexPath.row, byReturn: false)
        case .suggestion: takeSuggestion()
        case .note: break
        }
    }
}

/// One row: a command or path, its argument hint, where it comes from, and
/// what it does; or a note; or Claude Code's suggestion.
private final class CompletionCell: UITableViewCell {
    static let id = "completion"
    private let label = UILabel()
    private let hint = UILabel()
    private let tagLabel = UILabel()
    private let tagBox = UIView()
    private let detail = UILabel()
    private let keycap = UILabel()
    private var picked = false

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        backgroundColor = .clear
        let mono = UIFontMetrics(forTextStyle: .body).scaledFont(for: .monospacedSystemFont(ofSize: 16, weight: .regular))
        let monoSmall = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 13, weight: .regular))
        label.font = mono
        hint.font = monoSmall
        hint.textColor = .secondaryLabel
        tagLabel.font = .preferredFont(forTextStyle: .caption2)
        tagLabel.textColor = .secondaryLabel
        detail.font = .preferredFont(forTextStyle: .footnote)
        detail.textColor = .secondaryLabel
        keycap.font = UIFontMetrics(forTextStyle: .caption2).scaledFont(for: .monospacedSystemFont(ofSize: 11, weight: .regular))
        keycap.textColor = .secondaryLabel
        keycap.text = " Tab "
        keycap.layer.borderColor = UIColor.separator.cgColor
        keycap.layer.borderWidth = 1
        keycap.layer.cornerRadius = 5
        for item in [label, hint, tagLabel, detail, keycap] {
            item.adjustsFontForContentSizeCategory = true
        }
        tagLabel.translatesAutoresizingMaskIntoConstraints = false
        tagBox.addSubview(tagLabel)
        tagBox.layer.borderColor = UIColor.separator.cgColor
        tagBox.layer.borderWidth = 1
        tagBox.layer.cornerRadius = 5
        NSLayoutConstraint.activate([
            tagLabel.topAnchor.constraint(equalTo: tagBox.topAnchor, constant: 1),
            tagLabel.bottomAnchor.constraint(equalTo: tagBox.bottomAnchor, constant: -1),
            tagLabel.leadingAnchor.constraint(equalTo: tagBox.leadingAnchor, constant: 5),
            tagLabel.trailingAnchor.constraint(equalTo: tagBox.trailingAnchor, constant: -5),
        ])
        // What gives way first when the row is narrow: the description, then the hint.
        detail.setContentCompressionResistancePriority(.defaultLow - 1, for: .horizontal)
        detail.setContentHuggingPriority(.defaultLow - 1, for: .horizontal)
        hint.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        hint.widthAnchor.constraint(lessThanOrEqualToConstant: 150).isActive = true
        for item in [tagBox, keycap] {
            item.setContentCompressionResistancePriority(.required, for: .horizontal)
            item.setContentHuggingPriority(.required, for: .horizontal)
        }
        let stack = UIStackView(arrangedSubviews: [label, hint, tagBox, detail, keycap])
        stack.axis = .horizontal
        stack.spacing = 8
        stack.alignment = .center
        stack.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 10),
            stack.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -10),
            stack.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 18),
            stack.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -18),
            contentView.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
        accessibilityIdentifier = "agent-completion-row"
        label.accessibilityIdentifier = "agent-completion-label"
        hint.accessibilityIdentifier = "agent-completion-hint"
        tagLabel.accessibilityIdentifier = "agent-completion-tag"
        detail.accessibilityIdentifier = "agent-completion-detail"
        // Layer colours don't follow the appearance by themselves.
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (cell: CompletionCell, _: UITraitCollection) in
            let line = UIColor.separator.resolvedColor(with: cell.traitCollection).cgColor
            cell.keycap.layer.borderColor = line
            cell.tagBox.layer.borderColor = line
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not available") }

    func show(item: AgentCompletionItem, picked: Bool) {
        let command = item.kind == .command
        label.text = item.label
        label.textColor = .label
        label.numberOfLines = 1
        label.font = UIFontMetrics(forTextStyle: .body).scaledFont(for: .monospacedSystemFont(ofSize: 16, weight: .regular))
        // A long path keeps its start and its file's name.
        label.lineBreakMode = command ? .byTruncatingTail : .byTruncatingMiddle
        label.setContentCompressionResistancePriority(command ? .required : .defaultLow + 1, for: .horizontal)
        label.setContentHuggingPriority(.required, for: .horizontal)
        hint.text = item.hint
        hint.isHidden = item.hint == nil
        tagLabel.text = item.tag
        tagBox.isHidden = item.tag == nil
        detail.text = item.detail
        detail.isHidden = item.detail.isEmpty
        keycap.isHidden = true
        self.picked = picked
        // VoiceOver reads the row as it reads: the command or path, its hint, where it comes from, what it does.
        accessibilityLabel = [item.label, item.hint, item.tag, item.detail.isEmpty ? nil : item.detail]
            .compactMap { $0 }.joined(separator: ", ")
        accessibilityTraits = picked ? [.button, .selected] : .button
        accessibilityHint = nil
        setNeedsUpdateConfiguration()
    }

    func show(note: AgentComposerCompletion.Note) {
        switch note {
        case .looking:
            label.text = MuxviewL10n.string("agent_completion_looking")
            label.textColor = .secondaryLabel
        case let .failed(message):
            label.text = message
            label.textColor = .systemRed
        }
        label.numberOfLines = 0
        label.font = .preferredFont(forTextStyle: .footnote)
        label.lineBreakMode = .byWordWrapping
        label.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        label.setContentHuggingPriority(.defaultLow, for: .horizontal)
        for item in [hint, tagBox, detail, keycap] { item.isHidden = true }
        picked = false
        accessibilityLabel = label.text
        accessibilityTraits = .staticText
        accessibilityHint = nil
        setNeedsUpdateConfiguration()
    }

    func show(suggestion: String, keycap shows: Bool) {
        label.text = suggestion
        label.textColor = .secondaryLabel
        label.numberOfLines = 3
        label.font = .preferredFont(forTextStyle: .body)
        label.lineBreakMode = .byTruncatingTail
        label.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        label.setContentHuggingPriority(.defaultLow, for: .horizontal)
        for item in [hint, tagBox, detail] { item.isHidden = true }
        keycap.isHidden = !shows
        picked = false
        accessibilityLabel = suggestion
        accessibilityIdentifier = "agent-suggestion"
        accessibilityTraits = .button
        accessibilityHint = MuxviewL10n.string("agent_completion_use_suggestion")
        setNeedsUpdateConfiguration()
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        accessibilityIdentifier = "agent-completion-row"
    }

    override func updateConfiguration(using state: UICellConfigurationState) {
        var background = UIBackgroundConfiguration.clear()
        background.cornerRadius = 14
        background.backgroundInsets = NSDirectionalEdgeInsets(top: 1, leading: 6, bottom: 1, trailing: 6)
        if picked || state.isHighlighted {
            background.backgroundColor = VisualTokens.accent.withAlphaComponent(state.isHighlighted ? 0.22 : 0.14)
        }
        backgroundConfiguration = background
    }

}
#endif
