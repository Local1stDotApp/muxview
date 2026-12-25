#if canImport(UIKit)
import MuxviewCore
import UIKit

/// A coding agent's session log as a conversation: what was asked, what the
/// agent answered, and the tools it ran in between.
final class TranscriptView: UIView, UITableViewDataSource, UITableViewDelegate {
    /// A message sent from here that the log does not have yet.
    struct Outgoing: Equatable {
        var text: String
        /// Where it is ("Sending…", "Queued"), shown beside the speaker.
        var status: String
    }

    /// Whether the log goes back further than what was read; see `earlier`.
    enum EarlierState: Equatable {
        case none
        case available
        case loading
        case failed
    }

    private enum Row: Equatable {
        case title(String)
        /// The log goes back further: a row that reads more as it comes into view.
        case earlier
        /// An entry and its place in the log.
        case entry(SessionTranscript.Entry, index: Int)
        /// A run of tool calls between two messages, folded to one line as
        /// Claude Code folds them ("Read 2 files, ran 1 shell command");
        /// `start` is the run's first entry, which stays put as the log
        /// grows. `running` while the agent is still in it.
        case tools(start: Int, entries: [SessionTranscript.Entry], expanded: Bool, running: Bool)
        /// Where the conversation was compacted; a tap shows the summary
        /// that replaced what is above it, in the row after it.
        case compaction(index: Int, automatic: Bool, hasSummary: Bool, expanded: Bool)
        case summary(String)
        case outgoing(Outgoing)
        /// A long tool output's first row: how many lines it has. A tap
        /// opens it in full or folds it again; `index` is its entry.
        case outputHead(index: Int, lines: Int, failed: Bool, open: Bool)
        /// Of a long tool output, its first lines while folded, or one
        /// stretch of it while open: `part` is in UTF-16 units of its text.
        case output(SessionTranscript.Entry, index: Int, part: NSRange, folded: Bool)
    }

    private let agentName: String
    private var rows: [Row]
    /// Shown under the title when the session screen read only the log's end.
    var earlier: EarlierState = .none {
        didSet {
            guard earlier != oldValue else { return }
            if (oldValue == .none) == (earlier == .none), let row = rows.firstIndex(where: { if case .earlier = $0 { return true } else { return false } }) {
                table.reconfigureRows(at: [IndexPath(row: row, section: 0)])
            } else {
                // The row comes or goes above everything: what is read stays put.
                rebuildFromTop(prepended: 0)
                keepAtEnd()
            }
        }
    }
    /// Asks for the stretch of the log before what is shown: the earlier
    /// row came into view, or was tapped after a failed read.
    var onWantsEarlier: (() -> Void)?
    /// The reader's place may have changed: a scroll, a reading, the end
    /// followed or let go. The buttons over the conversation follow it.
    var onPlaceChanged: (() -> Void)?
    private var transcript: SessionTranscript
    /// The agent is at work: the run it is still in reads as Claude Code
    /// words it meanwhile ("Running 1 shell command…"). The rows are made
    /// again when it changes, as for a new reading.
    var agentWorking = false {
        didSet {
            guard agentWorking != oldValue else { return }
            if held == nil { held = (transcript, outgoing) }
            releaseHeld()
        }
    }
    /// Shown after the log's own rows until the log has them.
    private var outgoing: [Outgoing] = []
    /// Runs of tool calls and compaction summaries opened by a tap, by their first entry.
    private var expanded: Set<Int> = []
    /// Long tool outputs opened in full, by their entry.
    private var openOutputs: Set<Int> = []
    /// Rows cut to a few lines that a tap opened whole, by their entry: a
    /// tool call's input in its own lines, a long note.
    private var openInputs: Set<Int> = []
    private let table = UITableView(frame: .zero, style: .plain)
    /// What the navigation bar floats over.
    var scrollView: UIScrollView { table }
    /// Room after the last row when nothing floats over the end.
    static let endInset: CGFloat = 28
    /// How far up from this view's bottom edge controls float over the
    /// conversation (a message field); the last row stays clear of them.
    /// Zero when nothing floats there.
    var bottomClearance: CGFloat = 0 {
        didSet { if abs(oldValue - bottomClearance) > 0.5 { setNeedsLayout() } }
    }
    /// Rendered text by row; Markdown is only worked out for rows that scroll in.
    private var rendered: [Int: NSAttributedString] = [:]
    /// Each row's height as last drawn. A reload measures only the rows on
    /// screen; the others' estimates would move what the reader looks at.
    private var heights: [Int: CGFloat] = [:]
    private var renderedWidth: CGFloat = 0
    /// The last line while the agent is at work.
    private let activity = TranscriptActivityView()
    /// Under it, what the agent still runs in the background.
    private let backgroundWork = TranscriptBackgroundView()
    /// Both, as the conversation's last row: a section of its own after the
    /// rows, which the table lays out with them. As the table's footer they
    /// were placed apart from the rows, and could be left where the end had
    /// been, over the newest message, with the newest row behind the field.
    private let activityLines = UIStackView()
    private static let activitySection = 1
    /// Whether the table has that row, and its height.
    private var activityShown = false
    private var activityHeight: CGFloat = 0

    init(transcript: SessionTranscript) {
        // Product names, shown as the speaker; not translated.
        agentName = transcript.agent.kind.speakerName
        self.transcript = transcript
        rows = Self.rows(for: transcript, expanded: [], openOutputs: [], earlier: .none, working: false)
        super.init(frame: .zero)

        backgroundColor = VisualTokens.canvas
        table.translatesAutoresizingMaskIntoConstraints = false
        table.backgroundColor = .clear
        table.separatorStyle = .none
        // Rows that open and fold take a tap: a run of tools, a compaction,
        // a long output, a tool call cut short.
        table.allowsSelection = true
        table.dataSource = self
        table.delegate = self
        table.rowHeight = UITableView.automaticDimension
        table.estimatedRowHeight = 72
        table.contentInset = UIEdgeInsets(top: 4, left: 0, bottom: Self.endInset, right: 0)
        table.accessibilityIdentifier = "transcript"
        table.register(TranscriptCell.self, forCellReuseIdentifier: TranscriptCell.reuseID)
        table.register(TranscriptEarlierCell.self, forCellReuseIdentifier: TranscriptEarlierCell.reuseID)
        table.register(TranscriptActivityCell.self, forCellReuseIdentifier: TranscriptActivityCell.reuseID)
        addSubview(table)
        NSLayoutConstraint.activate([
            table.topAnchor.constraint(equalTo: topAnchor),
            table.leadingAnchor.constraint(equalTo: leadingAnchor),
            table.trailingAnchor.constraint(equalTo: trailingAnchor),
            table.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        activityLines.axis = .vertical
        activityLines.addArrangedSubview(activity)
        activityLines.addArrangedSubview(backgroundWork)
        activity.isHidden = true
        backgroundWork.isHidden = true
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in
            // The next layout renders everything again, as for another width:
            // the views in the table hear of the new size only after this one.
            self.renderedWidth = 0
            self.setNeedsLayout()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// Shows a longer reading of the same session, for a log that is still
    /// being written. Stays at the end when the reader was there. Waits
    /// while the reader scrolls, and while it would redraw a row they have
    /// text selected in; the newest reading shows once they let go.
    ///
    /// `prepended` entries were read from before what was shown: the reader
    /// stays on the rows they were reading, which keep their place counted
    /// from the end. That shows at once; a reading still waiting is dropped,
    /// as it lacks them, and the next one brings what it had.
    func update(transcript: SessionTranscript, outgoing: [Outgoing] = [], prepended: Int = 0) {
        guard prepended == 0 else {
            held = nil
            holdTimer?.invalidate()
            holdTimer = nil
            self.transcript = transcript
            self.outgoing = outgoing
            rebuildFromTop(prepended: prepended)
            keepAtEnd()
            return
        }
        held = (transcript, outgoing)
        releaseHeld()
    }

    /// The reading waiting for the reader to let go.
    private var held: (transcript: SessionTranscript, outgoing: [Outgoing])?
    /// Looks again while a reading waits: a touch that never became a drag,
    /// or a selection tapped away, ends no scroll to hear about.
    private var holdTimer: Timer?

    /// A finger on the conversation, or a fling still moving.
    private var scrolling: Bool { table.isTracking || table.isDecelerating }

    /// The row on screen with text selected in it, to copy.
    private var selectedRow: Int? {
        table.indexPathsForVisibleRows?.first {
            $0.section == 0 && (table.cellForRow(at: $0) as? TranscriptCell)?.hasSelection == true
        }?.row
    }

    private func releaseHeld() {
        guard let next = held else { return }
        if !scrolling, apply(transcript: next.transcript, outgoing: next.outgoing) {
            held = nil
            holdTimer?.invalidate()
            holdTimer = nil
            return
        }
        guard holdTimer == nil else { return }
        holdTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] timer in
            guard self != nil else { timer.invalidate(); return }
            Task { @MainActor in self?.releaseHeld() }
        }
    }

    /// Back to the end for a reader who follows it, unless they are
    /// scrolling or have text selected: it would move under them.
    func keepAtEnd() {
        guard followsEnd, !scrolling, selectedRow == nil else { return }
        scrollToEnd(animated: false)
    }

    /// Past this many changed rows, one reload is cheaper than row updates.
    private static let rowUpdateLimit = 40

    /// Only the rows that changed are drawn again: the log grows at its end,
    /// so the rows above, the reader's place and a selection in them stay.
    /// Changes nothing and returns false when it would draw again a row
    /// with text selected in it, which drops the selection.
    private func apply(transcript: SessionTranscript, outgoing: [Outgoing]) -> Bool {
        let old = rows
        let new = Self.rows(for: transcript, expanded: expanded, openOutputs: openOutputs, earlier: earlier, working: agentWorking)
            + outgoing.map(Row.outgoing)
        var same = 0
        while same < min(old.count, new.count), old[same] == new[same] { same += 1 }
        let found = findQuery.isEmpty ? (matches: findMatches, current: findCurrent) : refound(transcript: transcript, outgoing: outgoing)
        let findMoved = found.current.map { found.matches[$0] } != findCurrent.map { findMatches[$0] }
        let top = followsEnd ? nil : table.indexPathsForVisibleRows?.first { $0.section == 0 }?.row
        let inPlace = table.window != nil && table.numberOfRows(inSection: 0) == old.count && !findMoved
            && max(old.count, new.count) - same <= Self.rowUpdateLimit
            && (top.map { same > $0 } ?? true)
        if let selected = selectedRow, !inPlace || selected >= same { return false }

        let take = { [self] in
            self.transcript = transcript
            self.outgoing = outgoing
            rows = new
            (findMatches, findCurrent) = found
            outputMatches.removeAll()
            rendered = rendered.filter { $0.key < same }
            heights = heights.filter { $0.key < same }
        }
        guard same < max(old.count, new.count) else {
            take()
            keepAtEnd()
            return true
        }
        if inPlace {
            let paths = { (range: Range<Int>) in range.map { IndexPath(row: $0, section: 0) } }
            UIView.performWithoutAnimation {
                table.performBatchUpdates {
                    // In here, not before: a table about to get another width
                    // reads its rows once more as the batch starts, and UIKit
                    // throws when it finds them changed already.
                    take()
                    table.deleteRows(at: paths(new.count..<max(new.count, old.count)), with: .none)
                    table.reloadRows(at: paths(same..<min(old.count, new.count)), with: .none)
                    table.insertRows(at: paths(old.count..<max(old.count, new.count)), with: .none)
                }
            }
        } else {
            // The top row on screen changed, or the table has not shown
            // rows yet: all of them again, the reader kept on what they read.
            take()
            reloadKeepingPlace()
        }
        keepAtEnd()
        onPlaceChanged?()
        return true
    }

    /// Rows came or went above the conversation; the reader stays on the
    /// rows they were reading, which keep their place counted from the end.
    /// So does a reader at the end: with a finger on the screen (a swipe
    /// at the bottom asks for the stretch before when the read part is
    /// short) the end is not scrolled back to, and the old offset fell
    /// among the rows read in, near the top.
    private func rebuildFromTop(prepended: Int) {
        // The first row of the conversation on screen, not the title or the
        // earlier row above it: those stay at the top as the rows come in.
        let anchor = topVisibleRow(from: headCount)
        let fromEnd = anchor.map { rows.count - $0.row }
        let oldCount = rows.count
        let oldHead = headCount
        expanded = Set(expanded.map { $0 + prepended })
        openOutputs = Set(openOutputs.map { $0 + prepended })
        openInputs = Set(openInputs.map { $0 + prepended })
        findMatches = findMatches.map { $0.shifted(by: prepended) }
        rows = Self.rows(for: transcript, expanded: expanded, openOutputs: openOutputs, earlier: earlier, working: agentWorking)
            + outgoing.map(Row.outgoing)
        rendered.removeAll()
        outputMatches.removeAll()
        // The rows that were there move down; their heights go with them.
        let shift = rows.count - oldCount
        heights = Dictionary(uniqueKeysWithValues: heights.compactMap { row, height in
            row >= oldHead && row + shift >= headCount ? (row + shift, height) : nil
        })
        if !findQuery.isEmpty { refindKeepingCurrent() }
        table.reloadData()
        if let anchor, let fromEnd, rows.count - fromEnd >= 0, rows.count - fromEnd < rows.count {
            table.layoutIfNeeded()
            table.contentOffset.y = table.rectForRow(at: IndexPath(row: rows.count - fromEnd, section: 0)).minY - anchor.offset
        }
        // A conversation still shorter than the screen reads on by itself.
        askForEarlierIfNear()
        onPlaceChanged?()
    }

    /// The rows above the conversation: its title and the earlier row.
    private var headCount: Int {
        rows.prefix { row in
            switch row {
            case .title, .earlier: return true
            default: return false
            }
        }.count
    }

    /// The reader follows the end: they were taken there, or scrolled there
    /// themselves. Only their own scrolling changes it, so a line added while
    /// a scroll to the end is still moving is followed too.
    private var followsEnd = false

    /// For a run opened or closed by a tap, or by Find: every row again.
    private func rebuildRows() {
        // A reader up in the conversation stays on what they read: the rows
        // above are measured again, and their estimated heights would move it.
        let before = rows.count
        rows = Self.rows(for: transcript, expanded: expanded, openOutputs: openOutputs, earlier: earlier, working: agentWorking)
            + outgoing.map(Row.outgoing)
        rendered.removeAll()
        outputMatches.removeAll()
        // Rows open or close in the middle: heights after that point no longer match.
        if rows.count < before { heights = heights.filter { $0.key < rows.count } }
        if !findQuery.isEmpty { refindKeepingCurrent() }
        reloadKeepingPlace()
        onPlaceChanged?()
    }

    /// Reloads the rows; a reader up in the conversation stays on what they read.
    private func reloadKeepingPlace() {
        let anchor = followsEnd ? nil : topVisibleRow()
        table.reloadData()
        if let anchor, anchor.row < rows.count {
            table.layoutIfNeeded()
            table.contentOffset.y = table.rectForRow(at: IndexPath(row: anchor.row, section: 0)).minY - anchor.offset
        }
    }

    /// The first row on screen (from `from` on) and how far below the top of the screen it starts.
    private func topVisibleRow(from first: Int = 0) -> (row: Int, offset: CGFloat)? {
        guard let path = table.indexPathsForVisibleRows?.first(where: { $0.section == 0 && $0.row >= first }) else { return nil }
        return (path.row, table.rectForRow(at: path).minY - table.contentOffset.y)
    }

    /// Whether the reader follows the end; see `followsEnd`.
    var isAtEnd: Bool { followsEnd }

    private func reachesEnd(height: CGFloat) -> Bool {
        table.contentOffset.y >= table.contentSize.height - height + table.adjustedContentInset.bottom - 60
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        defer { onPlaceChanged?() }
        // The reader's own drag or fling; a scroll made in code leaves it.
        guard scrollView.isTracking || scrollView.isDecelerating else { return }
        followsEnd = reachesEnd(height: table.bounds.height)
        askForEarlierIfNear()
    }

    /// A tap on the status bar is the reader's own scroll too, though made
    /// in code: they leave the end. Still following it, the conversation
    /// went back down at the next line the agent wrote, or once the stretch
    /// before had come in.
    func scrollViewShouldScrollToTop(_ scrollView: UIScrollView) -> Bool {
        followsEnd = false
        return true
    }

    func scrollViewDidScrollToTop(_ scrollView: UIScrollView) {
        askForEarlierIfNear()
    }

    func scrollToEnd(animated: Bool) {
        followsEnd = true
        guard !rows.isEmpty else { return }
        let end = activityShown ? IndexPath(row: 0, section: Self.activitySection) : IndexPath(row: rows.count - 1, section: 0)
        table.layoutIfNeeded()
        table.scrollToRow(at: end, at: .bottom, animated: animated)
        // The rows on the way are measured, which moves the end: once more.
        table.layoutIfNeeded()
        table.scrollToRow(at: end, at: .bottom, animated: animated)
        onPlaceChanged?()
    }

    // MARK: - The person's previous message

    /// Whether the jump to the end shows: the reader left it, and is more
    /// than a little way up from it.
    var showsJumpToEnd: Bool {
        guard !followsEnd else { return false }
        let end = table.contentSize.height - table.bounds.height + table.adjustedContentInset.bottom
        return end - table.contentOffset.y >= 120
    }

    /// Whether the person has a message above what shows.
    var hasUserMessageAbove: Bool { userRowAbove() != nil }

    private static func isUserRow(_ row: Row) -> Bool {
        if case .entry(let entry, _) = row, entry.kind == .user { return true }
        return false
    }

    /// The row of the person's nearest message above what shows: the last
    /// row of theirs that starts above the top of the open part, under the bar.
    private func userRowAbove() -> Int? {
        // A row a jump left at the top is not above: only one that starts higher.
        let line = table.contentOffset.y + table.adjustedContentInset.top - 4
        let visible = (table.indexPathsForVisibleRows ?? []).filter { $0.section == 0 && $0.row < rows.count }.map(\.row)
        for row in visible.sorted(by: >) where Self.isUserRow(rows[row])
            && table.rectForRow(at: IndexPath(row: row, section: 0)).minY < line {
            return row
        }
        return rows[..<min(visible.min() ?? rows.count, rows.count)].lastIndex(where: Self.isUserRow)
    }

    /// Brings the person's nearest message above what shows to the top,
    /// under the bar. False when what was read has none there.
    @discardableResult
    func scrollToUserMessageAbove() -> Bool {
        guard let row = userRowAbove() else { return false }
        let path = IndexPath(row: row, section: 0)
        table.layoutIfNeeded()
        table.scrollToRow(at: path, at: .top, animated: false)
        // The rows on the way are measured, which moves it: once more.
        table.layoutIfNeeded()
        table.scrollToRow(at: path, at: .top, animated: false)
        // A message in the last screen can't come to the top: the end, followed.
        let end = table.contentSize.height - table.bounds.height + table.adjustedContentInset.bottom
        followsEnd = table.contentOffset.y >= end - 4
        onPlaceChanged?()
        return true
    }

    /// The top of what was read: where the conversation begins, or the row
    /// that reads further back.
    func scrollToTop() {
        followsEnd = false
        table.layoutIfNeeded()
        table.setContentOffset(CGPoint(x: 0, y: -table.adjustedContentInset.top), animated: false)
        askForEarlierIfNear()
        onPlaceChanged?()
    }

    /// Shows what the agent is doing after the last row, or takes it away.
    func setActivity(_ text: TranscriptActivityView.Text?) {
        guard activity.text != text || activity.isHidden != (text == nil) else { return }
        activity.text = text
        activity.isHidden = text == nil
        // Sized again on every change, not only when it shows: Claude Code's
        // own line takes over from "Working", and a tip or a subagent's steps
        // come under it and go. A row left at its old height squeezed or
        // stretched the line, and its mark no longer sat on its words.
        updateActivityRow()
    }

    /// Shows what the agent runs in the background, under the activity line.
    func setBackground(_ rows: [TranscriptBackgroundView.Row]?) {
        guard backgroundWork.rows != rows else { return }
        backgroundWork.rows = rows
        backgroundWork.isHidden = rows?.isEmpty ?? true
        updateActivityRow()
    }

    /// Adds the activity row, sizes it to what it shows, or takes it away,
    /// as the table's own change of that row; a reader at the end stays there.
    private func updateActivityRow() {
        let shows = !activity.isHidden || !backgroundWork.isHidden
        let height = shows ? activityLines.systemLayoutSizeFitting(
            CGSize(width: max(table.bounds.width, 1), height: 0),
            withHorizontalFittingPriority: .required,
            verticalFittingPriority: .fittingSizeLevel
        ).height : 0
        // What the table has, asked first: a table yet to read its rows
        // reads them as they were.
        let shown = table.numberOfRows(inSection: Self.activitySection) > 0
        guard shows != shown || (shows && abs(height - activityHeight) > 0.5) else { return }
        let path = IndexPath(row: 0, section: Self.activitySection)
        UIView.performWithoutAnimation {
            table.performBatchUpdates {
                // In here, as in `apply`.
                activityShown = shows
                activityHeight = height
                if !shows {
                    table.deleteRows(at: [path], with: .none)
                } else if shown {
                    table.reloadRows(at: [path], with: .none)
                } else {
                    table.insertRows(at: [path], with: .none)
                }
            }
        }
        keepAtEnd()
    }

    /// The height the table had when last laid out.
    private var laidOutHeight: CGFloat = 0

    override func layoutSubviews() {
        // Shorter or taller (the keyboard came up or went down): a reader at
        // the end stays at the end, as in Messages.
        let oldHeight = laidOutHeight
        super.layoutSubviews()
        laidOutHeight = table.bounds.height
        let insetChanged = applyBottomInset()
        if oldHeight > 0, insetChanged || abs(laidOutHeight - oldHeight) > 0.5 {
            keepAtEnd()
        }
        // A Markdown table lays out by the width it has, so a rotation renders again.
        guard abs(bounds.width - renderedWidth) > 0.5 else { return }
        renderedWidth = bounds.width
        rendered.removeAll()
        heights.removeAll()
        // Not inside the turn's own animation: a stack view that hides or
        // shows a label in one can keep its room as it was, which cut rows.
        UIView.performWithoutAnimation {
            table.reloadData()
            table.layoutIfNeeded()
        }
        // The end first: the activity row's labels take a new text size only
        // once they are on screen again, and its height follows theirs.
        keepAtEnd()
        backgroundWork.textSizeChanged()
        updateActivityRow()
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        setNeedsLayout()
    }

    /// The end clears the floating controls. Worked out here, once this view
    /// has its frame: its safe area (the home indicator, which the table's
    /// own inset already covers) is only current then. True when it changed.
    private func applyBottomInset() -> Bool {
        let floats = bottomClearance > 0
        let inset = floats ? max(0, bottomClearance - safeAreaInsets.bottom) : Self.endInset
        guard abs(table.contentInset.bottom - inset) > 0.5 else { return false }
        table.contentInset.bottom = inset
        table.verticalScrollIndicatorInsets.bottom = floats ? inset : 0
        return true
    }

    /// The messages, with each run of tool calls and their results folded
    /// into one row, and the rows of the runs that are open after it, as
    /// the core folds them (`TranscriptFold`). The run under way reads as
    /// running while the agent is `working`.
    private static func rows(
        for transcript: SessionTranscript, expanded: Set<Int>, openOutputs: Set<Int>, earlier: EarlierState, working: Bool
    ) -> [Row] {
        var rows: [Row] = []
        if let title = transcript.title { rows.append(.title(title)) }
        if earlier != .none { rows.append(.earlier) }
        let entries = transcript.entries
        let underWay = SessionTranscript.toolsUnderWay(entries, openCalls: transcript.openCalls, working: working)
        for row in TranscriptFold.rows(entries, expanded: expanded, openOutputs: openOutputs) {
            switch row {
            case .message(let index):
                rows.append(.entry(entries[index], index: index))
            case .tools(let start, let count, let open):
                rows.append(.tools(start: start, entries: Array(entries[start..<start + count]), expanded: open, running: start == underWay))
            case .compaction(let index, let automatic, let open):
                rows.append(.compaction(index: index, automatic: automatic, hasSummary: !entries[index].text.isEmpty, expanded: open))
            case .summary(_, let text):
                rows.append(.summary(text))
            case .outputHead(let index, let lines, let failed, let open):
                rows.append(.outputHead(index: index, lines: lines, failed: failed, open: open))
            case .output(let index, let part, let folded, _):
                rows.append(.output(entries[index], index: index, part: part, folded: folded))
            }
        }
        return rows
    }

    /// The long output a row opens or folds on a tap: its head, or its preview.
    private static func outputToggle(_ row: Row) -> Int? {
        switch row {
        case .outputHead(let index, _, _, _): index
        case .output(_, let index, _, true): index
        default: nil
        }
    }


    /// The entry a row opens or closes on a tap.
    private static func toggle(_ row: Row) -> Int? {
        switch row {
        case .tools(let start, _, _, _): start
        case .compaction(let index, _, true, _): index
        default: nil
        }
    }

    // MARK: - Table

    func numberOfSections(in tableView: UITableView) -> Int { 2 }

    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        section == Self.activitySection ? (activityShown ? 1 : 0) : rows.count
    }

    func tableView(_ tableView: UITableView, heightForRowAt indexPath: IndexPath) -> CGFloat {
        indexPath.section == Self.activitySection ? activityHeight : UITableView.automaticDimension
    }

    func tableView(_ tableView: UITableView, estimatedHeightForRowAt indexPath: IndexPath) -> CGFloat {
        if indexPath.section == Self.activitySection { return activityHeight }
        if let height = heights[indexPath.row] { return height }
        // A stretch of a long output is as tall as its lines, near enough.
        if case .output(let entry, _, let part, let folded) = rows[indexPath.row] {
            let lines = folded ? 4 : ToolOutput.lineCount((entry.text as NSString).substring(with: part))
            return CGFloat(max(lines, 1)) * Self.monoFont.lineHeight + 8
        }
        return 72
    }

    func tableView(_ tableView: UITableView, willDisplay cell: UITableViewCell, forRowAt indexPath: IndexPath) {
        guard indexPath.section == 0 else { return }
        heights[indexPath.row] = cell.frame.height
    }

    /// Asks for the stretch before once the reader is within a screen of the
    /// top, as a chat app loads history. Decided by where the conversation
    /// stands, not by the row being drawn: a reload draws it for a moment at
    /// the old place, before the reader's place is put back.
    private func askForEarlierIfNear() {
        guard earlier == .available,
              let row = rows.firstIndex(where: { if case .earlier = $0 { return true } else { return false } })
        else { return }
        let bottom = table.rectForRow(at: IndexPath(row: row, section: 0)).maxY
        guard table.contentOffset.y + table.adjustedContentInset.top < bottom + table.bounds.height else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self, self.earlier == .available else { return }
            self.onWantsEarlier?()
        }
    }

    private func takesTap(_ row: Row) -> Bool {
        if case .earlier = row { return earlier == .available || earlier == .failed }
        return Self.toggle(row) != nil || Self.outputToggle(row) != nil || Self.input(row) != nil
    }

    /// The entry of a row cut to a few lines, which a tap opens whole or
    /// folds again: a tool call's input, a note. The tap is on
    /// its text (which stays selectable, so the tap is the text's own), or
    /// on the room around it. Nothing is cut without a way to read it all.
    private static func input(_ row: Row) -> Int? {
        guard case .entry(let entry, let index) = row else { return nil }
        switch entry.kind {
        case .tool: return entry.text.isEmpty ? nil : index
        // A command's output over several lines already shows whole.
        case .note: return entry.text.contains("\n") ? nil : index
        case .user, .assistant, .thinking, .toolResult, .compacted, .turn: return nil
        }
    }

    /// Opens a row's whole text when it is cut short, or folds it again.
    /// Returns whether anything changed.
    @discardableResult
    private func toggleInput(_ index: Int) -> Bool {
        guard let row = rows.firstIndex(where: { Self.input($0) == index }) else { return false }
        if openInputs.contains(index) {
            openInputs.remove(index)
        } else {
            // A short call already shows whole: nothing to open.
            guard let cell = table.cellForRow(at: IndexPath(row: row, section: 0)) as? TranscriptCell,
                  cell.isTruncated else { return false }
            openInputs.insert(index)
        }
        heights = heights.filter { $0.key < row }
        rebuildRows()
        return true
    }

    func tableView(_ tableView: UITableView, shouldHighlightRowAt indexPath: IndexPath) -> Bool {
        indexPath.section == 0 && takesTap(rows[indexPath.row])
    }

    func tableView(_ tableView: UITableView, willSelectRowAt indexPath: IndexPath) -> IndexPath? {
        indexPath.section == 0 && takesTap(rows[indexPath.row]) ? indexPath : nil
    }

    func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard indexPath.section == 0 else { return }
        if case .earlier = rows[indexPath.row] {
            onWantsEarlier?()
            return
        }
        if let input = Self.input(rows[indexPath.row]) {
            toggleInput(input)
            return
        }
        if let output = Self.outputToggle(rows[indexPath.row]) {
            if openOutputs.contains(output) { openOutputs.remove(output) } else { openOutputs.insert(output) }
        } else if let start = Self.toggle(rows[indexPath.row]) {
            if expanded.contains(start) { expanded.remove(start) } else { expanded.insert(start) }
        } else {
            return
        }
        heights = heights.filter { $0.key <= indexPath.row }
        rebuildRows()
    }

    func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        if indexPath.section == Self.activitySection {
            let cell = tableView.dequeueReusableCell(withIdentifier: TranscriptActivityCell.reuseID, for: indexPath)
            (cell as? TranscriptActivityCell)?.hold(activityLines)
            return cell
        }
        if case .earlier = rows[indexPath.row] {
            let cell = tableView.dequeueReusableCell(withIdentifier: TranscriptEarlierCell.reuseID, for: indexPath)
            (cell as? TranscriptEarlierCell)?.configure(earlier)
            return cell
        }
        let cell = tableView.dequeueReusableCell(withIdentifier: TranscriptCell.reuseID, for: indexPath)
        guard let cell = cell as? TranscriptCell else { return cell }
        let index = indexPath.row
        let style: TranscriptCell.Style
        var speaker: String?
        var status: String?
        var segment = TranscriptCell.Segment.whole
        var lines: Int?
        switch rows[index] {
        case .title, .earlier:
            style = .title
        case .outputHead:
            style = .outputHead
            segment = .top
        case .output(let entry, let at, _, let folded):
            let failed = entry.kind == .toolResult(failed: true)
            style = failed ? .failedResult : .result
            if folded { lines = ToolOutput.previewLines(failed: failed) }
            // The block goes on into the row after while that row is more of the output.
            var more = false
            if index + 1 < rows.count, case .output(_, at, _, _) = rows[index + 1] { more = true }
            segment = more ? .middle : .bottom
        case .tools:
            style = .tools
            // Codex's, Grok's and the Antigravity CLI's steps, a line each, all of them.
            if transcript.agent.headsEachStep { lines = 0 }
        case .compaction:
            style = .compaction
        case .summary:
            style = .summary
        case .outgoing(let message):
            style = .user
            speaker = MuxviewL10n.string("agent_transcript_you")
            status = message.status
        case .entry(let entry, _):
            switch entry.kind {
            case .user:
                style = .user
                speaker = MuxviewL10n.string("agent_transcript_you")
            case .assistant:
                style = .assistant
                // One name per answer, not one per paragraph of it, with the
                // time and model Claude Code's detailed view heads it with.
                if index == 0 || !isAssistant(rows[index - 1]) || entry.reply != nil { speaker = agentName }
                if let reply = entry.reply {
                    let heading = [reply.at.map { Self.doneTime($0) }, reply.model].compactMap { $0 }.joined(separator: " · ")
                    if !heading.isEmpty { status = heading }
                }
            case .thinking:
                style = .thinking
            case .tool:
                style = .tool
            case .toolResult(let failed):
                style = failed ? .failedResult : .result
            case .note, .compacted, .turn:
                style = .note
            }
            // Open, the whole text; a tool call's input in its own lines.
            if let input = Self.input(rows[index]), openInputs.contains(input) { lines = 0 }
        }
        let width = max(120, tableView.bounds.width - 2 * TranscriptCell.sideMargin - 2 * style.padding.width)
        let text = rendered[index] ?? {
            let made = Self.text(
                for: rows[index], width: width, inputOpen: Self.input(rows[index]).map(openInputs.contains) ?? false,
                agent: transcript.agent, codex: transcript.agent == .codex, grok: transcript.agent == .grok,
                steps: transcript.agent.headsEachStep
            )
            rendered[index] = made
            return made
        }()
        let found = highlighted(text, row: index)
        // A command's output over several lines shows whole: it is what the person asked to see.
        var printed = false
        if case .entry(let entry, _) = rows[index], entry.kind == .note, entry.text.contains("\n") { printed = true }
        cell.configure(
            style: style, speaker: speaker, status: status, text: found.text, row: index, showsAll: found.holdsCurrent || printed,
            segment: segment, lines: lines, opens: Self.outputToggle(rows[index]) != nil
        )
        if case .outgoing = rows[index] {
            cell.accessibilityIdentifier = "transcript-outgoing-\(index - (rows.count - outgoing.count))"
        }
        if let input = Self.input(rows[index]) {
            // Its text stays selectable, so the tap is the text's own.
            let open = openInputs.contains(input)
            cell.onTextTap = { [weak self] in self?.toggleInput(input) ?? false }
            cell.textAction = (MuxviewL10n.string(open ? "agent_collapse" : "agent_expand"), { [weak self] in self?.toggleInput(input) ?? false })
        }
        if case .tools(_, let run, let open, _) = rows[index] {
            cell.accessibilityTraits = .button
            cell.accessibilityLabel = text.string
            cell.accessibilityValue = Self.failedCount(run) > 0 ? "⚠︎ \(Self.failedCount(run))" : nil
            cell.accessibilityHint = MuxviewL10n.string(open ? "agent_collapse" : "agent_expand")
            cell.accessibilityIdentifier = "transcript-tools-\(index)"
        }
        if case .outputHead(_, let count, _, let open) = rows[index] {
            cell.accessibilityTraits = .button
            cell.accessibilityLabel = MuxviewL10n.plural("agent_output_lines", count: count)
            cell.accessibilityHint = MuxviewL10n.string(open ? "agent_collapse" : "agent_expand")
            cell.accessibilityIdentifier = "transcript-output-\(index)"
        }
        if case .output(_, _, _, true) = rows[index] {
            // A folded output's first lines open it, as its head does.
            cell.accessibilityTraits = .button
            cell.accessibilityLabel = text.string
            cell.accessibilityHint = MuxviewL10n.string("agent_expand")
        }
        if case .compaction(_, let automatic, let hasSummary, let open) = rows[index] {
            cell.isAccessibilityElement = true
            cell.accessibilityTraits = hasSummary ? .button : .staticText
            // The words, without the chevron's attachment character.
            cell.accessibilityLabel = Self.compactionWords(automatic: automatic)
            cell.accessibilityHint = hasSummary ? MuxviewL10n.string(open ? "agent_collapse" : "agent_expand") : nil
            cell.accessibilityIdentifier = "transcript-compaction-\(index)"
        }
        return cell
    }

    private func isAssistant(_ row: Row) -> Bool {
        if case .entry(let entry, _) = row, entry.kind == .assistant { return true }
        return false
    }

    // MARK: - Find

    /// What Find looks for; empty when Find is closed.
    private var findQuery = ""
    private var findMatches: [TranscriptSearch.Match] = []
    private var findCurrent: Int?

    /// How many matches the conversation read so far holds.
    var findMatchCount: Int { findMatches.count }

    /// The match shown, from 1, and how many there are; nil with no match.
    var findPosition: (index: Int, count: Int)? {
        findCurrent.map { ($0 + 1, findMatches.count) }
    }

    /// Finds `query` and shows the match nearest what is on screen. Returns
    /// how many there are.
    @discardableResult
    func find(_ query: String) -> Int {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        findQuery = trimmed
        outputMatches.removeAll()
        findMatches = TranscriptSearch.matches(of: trimmed, in: transcript, outgoing: outgoing.map(\.text))
        findCurrent = TranscriptSearch.startIndex(in: findMatches, near: placeOnScreen())
        reloadKeepingPlace()
        if let findCurrent { reveal(findMatches[findCurrent]) }
        return findMatches.count
    }

    /// The next match (1) or the one before (-1), round the ends.
    func findStep(_ delta: Int) {
        guard let current = findCurrent, !findMatches.isEmpty else { return }
        findCurrent = TranscriptSearch.step(current, by: delta, count: findMatches.count)
        reloadKeepingPlace()
        if let findCurrent { reveal(findMatches[findCurrent]) }
    }

    /// Closes Find: the highlights go, opened runs stay open.
    func endFind() {
        findQuery = ""
        outputMatches.removeAll()
        findMatches = []
        findCurrent = nil
        reloadKeepingPlace()
    }

    /// The log grew while Find is open: the same match stays current.
    private func refindKeepingCurrent() {
        (findMatches, findCurrent) = refound(transcript: transcript, outgoing: outgoing)
    }

    /// Find's matches in a reading, the current one kept.
    private func refound(transcript: SessionTranscript, outgoing: [Outgoing]) -> (matches: [TranscriptSearch.Match], current: Int?) {
        let current = findCurrent.map { findMatches[$0] }
        let matches = TranscriptSearch.matches(of: findQuery, in: transcript, outgoing: outgoing.map(\.text))
        return (matches, current.flatMap { matches.firstIndex(of: $0) } ?? (matches.isEmpty ? nil : matches.count - 1))
    }

    /// The place of the row in the middle of the screen.
    private func placeOnScreen() -> TranscriptSearch.Place? {
        let middle = CGPoint(x: table.bounds.midX, y: table.contentOffset.y + table.bounds.height / 2)
        guard !followsEnd, let path = table.indexPathForRow(at: middle) ?? table.indexPathsForVisibleRows?.last else { return nil }
        // The working line has no text of the conversation: the row above it.
        for row in stride(from: path.section == 0 ? path.row : rows.count - 1, through: 0, by: -1) {
            if let place = place(ofRow: row) { return place }
        }
        return nil
    }

    /// The place a row shows text from, for matching it.
    private func place(ofRow row: Int) -> TranscriptSearch.Place? {
        guard rows.indices.contains(row) else { return nil }
        switch rows[row] {
        case .title: return .title
        case .entry(_, let index): return .entry(index)
        case .summary:
            if row > 0, case .compaction(let index, _, _, _) = rows[row - 1] { return .entry(index) }
            return nil
        case .outgoing: return .outgoing(row - (rows.count - outgoing.count))
        case .output(_, let index, _, _): return .entry(index)
        case .tools, .compaction, .earlier, .outputHead: return nil
        }
    }

    /// The row that shows a match: of a long output, the stretch it is in.
    private func row(of match: TranscriptSearch.Match) -> Int? {
        if let range = outputRange(of: match) {
            return rows.indices.first {
                if case .output(_, let index, let part, _) = rows[$0], match.place == .entry(index) {
                    return NSLocationInRange(range.location, part)
                }
                return false
            }
        }
        return rows.indices.first { self.place(ofRow: $0) == match.place }
    }

    /// Find's matches in a long output's whole text, by its entry. A row
    /// shows a stretch of the text, so they are worked out on the whole.
    private var outputMatches: [Int: [NSRange]] = [:]

    private func outputRanges(_ index: Int, text: String) -> [NSRange] {
        if let known = outputMatches[index] { return known }
        let found = TranscriptSearch.ranges(of: findQuery, in: text as NSString)
        outputMatches[index] = found
        return found
    }

    /// Where a match in a long output is in its whole text; nil for a match elsewhere.
    private func outputRange(of match: TranscriptSearch.Match) -> NSRange? {
        guard case .entry(let index) = match.place, transcript.entries.indices.contains(index) else { return nil }
        let entry = transcript.entries[index]
        guard case .toolResult(let failed) = entry.kind, ToolOutput.folds(entry.text, failed: failed) else { return nil }
        let ranges = outputRanges(index, text: entry.text)
        return ranges.indices.contains(match.occurrence) ? ranges[match.occurrence] : ranges.last
    }

    /// Opens what folds the match away, then scrolls to it.
    private func reveal(_ match: TranscriptSearch.Match) {
        if case .entry(let index) = match.place {
            var opens: Int?
            for row in rows {
                if case .tools(let start, let run, false, _) = row, (start..<(start + run.count)).contains(index) { opens = start }
                if case .compaction(index, _, true, false) = row { opens = index }
            }
            // A long output opens in full, wherever in it the match is.
            let opensOutput = outputRange(of: match) != nil && !openOutputs.contains(index)
            // So does a tool call's input, for a match past its folded line.
            var opensInput = false
            if transcript.entries.indices.contains(index), case .tool = transcript.entries[index].kind,
               !openInputs.contains(index) {
                let entry = transcript.entries[index]
                let folded = TranscriptSearch.text(of: .init(kind: entry.kind, text: SessionTranscript.oneLine(entry.text)))
                opensInput = TranscriptSearch.count(of: findQuery, in: folded) <= match.occurrence
            }
            if opens != nil || opensOutput || opensInput {
                let at = rows.firstIndex { row in
                    if let opens, Self.toggle(row) == opens { return true }
                    if opensInput, Self.input(row) == index { return true }
                    return opensOutput && Self.outputToggle(row) == index
                }
                if let opens { expanded.insert(opens) }
                if opensOutput { openOutputs.insert(index) }
                if opensInput { openInputs.insert(index) }
                if let at { heights = heights.filter { $0.key <= at } }
                rebuildRows()
            }
        }
        guard let row = row(of: match) else { return }
        let path = IndexPath(row: row, section: 0)
        followsEnd = false
        table.layoutIfNeeded()
        table.scrollToRow(at: path, at: .middle, animated: false)
        // In a long answer, the match itself comes into view.
        table.layoutIfNeeded()
        guard let cell = table.cellForRow(at: path) as? TranscriptCell,
              let range = currentRange(row: row, in: cell.shownText),
              let rect = cell.rect(of: range)
        else { return }
        let target = cell.convert(rect, to: table).insetBy(dx: 0, dy: -60)
        let visible = CGRect(origin: table.contentOffset, size: table.bounds.size)
            .inset(by: table.adjustedContentInset)
        if !visible.contains(target) {
            table.scrollRectToVisible(target, animated: false)
        }
    }

    /// The current match's range in a row's text, when the row holds it.
    private func currentRange(row: Int, in text: NSAttributedString?) -> NSRange? {
        guard let text, let current = findCurrent else { return nil }
        if case .output(_, _, let part, _) = rows[row], let range = outputRange(of: findMatches[current]) {
            let common = NSIntersectionRange(range, part)
            return common.length > 0 ? NSRange(location: common.location - part.location, length: common.length) : nil
        }
        let ranges = TranscriptSearch.ranges(of: findQuery, in: text.string as NSString)
        guard !ranges.isEmpty else { return nil }
        return ranges[min(findMatches[current].occurrence, ranges.count - 1)]
    }

    /// The row's text with the matches marked, the current one strongest.
    private func highlighted(_ text: NSAttributedString, row: Int) -> (text: NSAttributedString, holdsCurrent: Bool) {
        guard !findQuery.isEmpty, let place = place(ofRow: row) else { return (text, false) }
        if case .output(let entry, let index, let part, _) = rows[row] {
            return highlightedOutput(text, entry: entry, index: index, part: part)
        }
        let ranges = TranscriptSearch.ranges(of: findQuery, in: text.string as NSString)
        let holdsCurrent = findCurrent.map { findMatches[$0].place == place } ?? false
        guard !ranges.isEmpty else { return (text, holdsCurrent) }
        let out = NSMutableAttributedString(attributedString: text)
        for range in ranges {
            out.addAttribute(.backgroundColor, value: UIColor.systemYellow.withAlphaComponent(0.3), range: range)
        }
        if holdsCurrent, let current = findCurrent {
            let range = ranges[min(findMatches[current].occurrence, ranges.count - 1)]
            out.addAttributes([.backgroundColor: UIColor.systemYellow, .foregroundColor: UIColor.black], range: range)
        }
        return (out, holdsCurrent)
    }

    /// A stretch of a long output with the matches in it marked. They are
    /// found in the whole output, so one across two rows shows in both.
    private func highlightedOutput(
        _ text: NSAttributedString, entry: SessionTranscript.Entry, index: Int, part: NSRange
    ) -> (text: NSAttributedString, holdsCurrent: Bool) {
        let shown = { (range: NSRange) -> NSRange? in
            let common = NSIntersectionRange(range, part)
            guard common.length > 0 else { return nil }
            return NSRange(location: common.location - part.location, length: common.length)
        }
        let ranges = outputRanges(index, text: entry.text).compactMap(shown)
        let current = findCurrent.flatMap { findMatches[$0].place == .entry(index) ? outputRange(of: findMatches[$0]) : nil }
        let currentShown = current.flatMap(shown)
        guard !ranges.isEmpty else { return (text, false) }
        let out = NSMutableAttributedString(attributedString: text)
        for range in ranges where NSMaxRange(range) <= out.length {
            out.addAttribute(.backgroundColor, value: UIColor.systemYellow.withAlphaComponent(0.3), range: range)
        }
        if let range = currentShown, NSMaxRange(range) <= out.length {
            out.addAttributes([.backgroundColor: UIColor.systemYellow, .foregroundColor: UIColor.black], range: range)
        }
        return (out, currentShown != nil)
    }

    // MARK: - Text

    private static var monoFont: UIFont {
        UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 13, weight: .regular))
    }

    private static func failedCount(_ run: [SessionTranscript.Entry]) -> Int {
        SessionTranscript.failedCount(run)
    }

    private static func toolsSummary(_ run: [SessionTranscript.Entry], agent: SessionTranscript.Agent, running: Bool) -> String {
        SessionTranscript.toolsSummary(run, agent: agent, running: running)
    }

    /// The chevron of a row that opens, in a lane as wide as the widest
    /// way it points: the words after it stay put when it turns.
    private static func chevron(open: Bool, font: UIFont) -> NSAttributedString {
        let configuration = UIImage.SymbolConfiguration(font: font, scale: .small)
        guard let right = UIImage(systemName: "chevron.right", withConfiguration: configuration),
              let down = UIImage(systemName: "chevron.down", withConfiguration: configuration)
        else { return NSAttributedString() }
        let image = open ? down : right
        let room = max(right.size.width, down.size.width) - image.size.width
        // Kerning centres it in the lane: after a zero-width space before
        // it, and after the space that follows it.
        let out = NSMutableAttributedString(string: "\u{200B}", attributes: [.font: font, .kern: room / 2])
        out.append(NSAttributedString(attachment: NSTextAttachment(
            image: image.withTintColor(.tertiaryLabel, renderingMode: .alwaysOriginal)
        )))
        out.append(NSAttributedString(string: " ", attributes: [.font: font, .kern: room / 2]))
        return out
    }

    private static func compactionWords(automatic: Bool) -> String {
        MuxviewL10n.string(automatic ? "agent_transcript_compacted_auto" : "agent_transcript_compacted")
    }

    /// `inputOpen`: a tool call shows its whole input, in its own lines.
    /// When a turn ended, as Claude Code writes it after "done": the time
    /// today, the weekday and time this week, the date before that.
    static func doneTime(_ date: Date, now: Date = Date()) -> String {
        let calendar = Calendar.current
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: date), to: calendar.startOfDay(for: now)).day ?? 0
        let template = days == 0 ? "jmm" : (days > 0 && days < 7 ? "EEEEjmm" : "EEEEMMMdjmm")
        let formatter = DateFormatter()
        formatter.setLocalizedDateFormatFromTemplate(template)
        return formatter.string(from: date)
    }

    /// When a Codex turn ended, as Codex writes it: the time today, "Aug 24
    /// at 2:39 PM" this year, "Aug 24, 2025 at 2:39 PM" before.
    static func codexTime(_ date: Date, now: Date = Date()) -> String {
        let calendar = Calendar.current
        let time = DateFormatter()
        time.setLocalizedDateFormatFromTemplate("jmm")
        if calendar.isDate(date, inSameDayAs: now) { return time.string(from: date) }
        let day = DateFormatter()
        day.setLocalizedDateFormatFromTemplate(calendar.isDate(date, equalTo: now, toGranularity: .year) ? "MMMd" : "yMMMd")
        return day.string(from: date) + " at " + time.string(from: date)
    }

    /// `steps`: a run of tools shows a line per call, as the agent's screen
    /// heads them; else it is summed up in `agent`'s words.
    private static func text(
        for row: Row, width: CGFloat, inputOpen: Bool = false, agent: SessionTranscript.Agent = .claudeCode,
        codex: Bool = false, grok: Bool = false, steps: Bool = false
    ) -> NSAttributedString {
        switch row {
        case .earlier:
            return NSAttributedString()
        case .compaction(_, let automatic, let hasSummary, let open):
            let font = UIFont.preferredFont(forTextStyle: .footnote)
            let out = NSMutableAttributedString()
            if hasSummary { out.append(chevron(open: open, font: font)) }
            // From the left, as the terminal sets "✻ Conversation compacted".
            out.append(NSAttributedString(
                string: (codex ? "• " : "✻ ") + compactionWords(automatic: automatic),
                attributes: [.font: font.bold(), .foregroundColor: UIColor.secondaryLabel]
            ))
            return out
        case .summary(let text):
            let blocks = MarkdownDocument.parse(text)
            let out = NSMutableAttributedString(
                attributedString: MarkdownRenderer.render(blocks, width: width, tasksAreTappable: false)
            )
            if out.string.hasSuffix("\n") { out.deleteCharacters(in: NSRange(location: out.length - 1, length: 1)) }
            return out
        case .tools(_, let run, let open, let running):
            let mono = monoFont
            let out = NSMutableAttributedString(attributedString: chevron(open: open, font: mono))
            // Codex's, Grok's and the Antigravity CLI's screens head every
            // step ("• Ran git status"), where Claude Code folds them ("Ran 2
            // shell commands"): one line each.
            let summary = steps
                ? SessionTranscript.stepHeadings(run).joined(separator: "\n")
                : toolsSummary(run, agent: agent, running: running)
            out.append(NSAttributedString(string: summary, attributes: [
                .font: mono, .foregroundColor: UIColor.secondaryLabel,
            ]))
            let failed = failedCount(run)
            if failed > 0 {
                // A failure shows while folded.
                out.append(NSAttributedString(string: "  ⚠︎ \(failed)", attributes: [
                    .font: UIFont.monospacedSystemFont(ofSize: mono.pointSize, weight: .semibold),
                    .foregroundColor: UIColor.systemRed,
                ]))
            }
            return out
        case .outputHead(_, let count, let failed, let open):
            let mono = monoFont
            let out = NSMutableAttributedString(attributedString: chevron(open: open, font: mono))
            out.append(NSAttributedString(string: MuxviewL10n.plural("agent_output_lines", count: count), attributes: [
                .font: mono, .foregroundColor: failed ? UIColor.systemRed : UIColor.tertiaryLabel,
            ]))
            return out
        case .output(let entry, _, let part, _):
            let failed = entry.kind == .toolResult(failed: true)
            return NSAttributedString(string: (entry.text as NSString).substring(with: part), attributes: [
                .font: monoFont,
                .foregroundColor: failed ? UIColor.systemRed : UIColor.secondaryLabel,
            ])
        case .outgoing(let message):
            // Lighter until the agent has it, then the log's own row takes its place.
            let style = NSMutableParagraphStyle()
            style.lineSpacing = 2
            return NSAttributedString(string: message.text, attributes: [
                .font: UIFont.preferredFont(forTextStyle: .body),
                .foregroundColor: UIColor.secondaryLabel,
                .paragraphStyle: style,
            ])
        case .title(let title):
            let size = UIFont.preferredFont(forTextStyle: .title2).pointSize
            return NSAttributedString(string: title, attributes: [
                .font: UIFont.systemFont(ofSize: size, weight: .bold),
                .foregroundColor: UIColor.label,
            ])
        case .entry(let entry, _):
            switch entry.kind {
            case .user:
                let style = NSMutableParagraphStyle()
                style.lineSpacing = 2
                return NSAttributedString(string: entry.text, attributes: [
                    .font: UIFont.preferredFont(forTextStyle: .body),
                    .foregroundColor: UIColor.label,
                    .paragraphStyle: style,
                ])
            case .assistant:
                let blocks = MarkdownDocument.parse(entry.text)
                let out = NSMutableAttributedString(
                    attributedString: MarkdownRenderer.render(blocks, width: width, tasksAreTappable: false)
                )
                // The closing line break would leave a blank line under the
                // answer. A code block keeps it: its fill is drawn into it.
                if case .code? = blocks.last {} else if out.string.hasSuffix("\n") {
                    out.deleteCharacters(in: NSRange(location: out.length - 1, length: 1))
                }
                return out
            case .thinking:
                return thought(entry.text, width: width)
            case .tool(let name):
                let mono = monoFont
                let bold = UIFont.monospacedSystemFont(ofSize: mono.pointSize, weight: .semibold)
                let out = NSMutableAttributedString(string: name, attributes: [.font: bold, .foregroundColor: UIColor.secondaryLabel])
                if !entry.text.isEmpty {
                    let input = inputOpen ? entry.text : SessionTranscript.oneLine(entry.text)
                    out.append(NSAttributedString(string: "  " + input, attributes: [
                        .font: mono, .foregroundColor: UIColor.secondaryLabel,
                    ]))
                }
                return out
            case .toolResult(let failed):
                return NSAttributedString(string: entry.text.isEmpty ? "—" : entry.text, attributes: [
                    .font: monoFont,
                    .foregroundColor: failed ? UIColor.systemRed : UIColor.secondaryLabel,
                ])
            case .turn(let at):
                // As the terminal ends a turn: Claude Code's "✻ Cogitated for 1m 2s ·
                // done 6:05 PM", Codex's "─ Worked for 1m 50s • 2:39 PM ─", Grok
                // Build's bare "Worked for 7.3s" (its clock is on the messages).
                let line = grok ? entry.text
                    : codex ? "─ " + entry.text + (at.map { " • " + Self.codexTime($0) } ?? "") + " ─"
                    : "✻ " + entry.text + (at.map { " · done " + Self.doneTime($0) } ?? "")
                return NSAttributedString(string: line, attributes: [
                    .font: UIFont.preferredFont(forTextStyle: .footnote),
                    .foregroundColor: UIColor.secondaryLabel,
                ])
            case .note, .compacted:
                // From the left, after the mark the terminal sets before it
                // ("⎿  Read notes.md (2 lines)", "● Task … completed"); several
                // lines (a command's output, a hook's error) in its columns.
                let size = UIFont.preferredFont(forTextStyle: .footnote).pointSize
                let several = entry.text.contains("\n")
                let font = several ? UIFont.monospacedSystemFont(ofSize: size, weight: .regular) : UIFont.preferredFont(forTextStyle: .footnote)
                guard let mark = entry.mark else {
                    return NSAttributedString(string: entry.text, attributes: [.font: font, .foregroundColor: UIColor.secondaryLabel])
                }
                let lead = mark + (mark == "⎿" ? "  " : " ")
                let style = NSMutableParagraphStyle()
                // Wrapped and further lines start under the text, not the mark.
                style.headIndent = (lead as NSString).size(withAttributes: [.font: font]).width
                let out = NSMutableAttributedString(string: lead, attributes: [
                    .font: font, .foregroundColor: UIColor.tertiaryLabel, .paragraphStyle: style,
                ])
                out.append(NSAttributedString(string: entry.text, attributes: [
                    .font: font, .foregroundColor: UIColor.secondaryLabel, .paragraphStyle: style,
                ]))
                if let firstBreak = out.string.firstIndex(of: "\n") {
                    // Its further lines start under the text too, as the terminal indents them.
                    let rest = NSMutableParagraphStyle()
                    rest.headIndent = style.headIndent
                    rest.firstLineHeadIndent = style.headIndent
                    let start = out.string.utf16.distance(from: out.string.startIndex, to: firstBreak) + 1
                    out.addAttribute(.paragraphStyle, value: rest, range: NSRange(location: start, length: out.length - start))
                }
                return out
            }
        }
    }
}

extension TranscriptView {
    /// What the agent thought, grey and slanted as the terminal dims it,
    /// with its Markdown (Codex's bold headings) still read.
    fileprivate static func thought(_ text: String, width: CGFloat) -> NSAttributedString {
        let blocks = MarkdownDocument.parse(text)
        let out = NSMutableAttributedString(
            attributedString: MarkdownRenderer.render(blocks, width: width, tasksAreTappable: false)
        )
        if case .code? = blocks.last {} else if out.string.hasSuffix("\n") {
            out.deleteCharacters(in: NSRange(location: out.length - 1, length: 1))
        }
        let whole = NSRange(location: 0, length: out.length)
        let base = UIFont.preferredFont(forTextStyle: .body)
        out.enumerateAttribute(.font, in: whole) { value, range, _ in
            let font = value as? UIFont ?? base
            // Scripts without a slanted face (Chinese, Japanese) keep their own.
            let traits = font.fontDescriptor.symbolicTraits.union(.traitItalic)
            guard let slanted = font.fontDescriptor.withSymbolicTraits(traits) else { return }
            out.addAttribute(.font, value: UIFont(descriptor: slanted, size: font.pointSize), range: range)
        }
        out.addAttribute(.foregroundColor, value: UIColor.secondaryLabel, range: whole)
        return out
    }
}

/// The row above the conversation when only the log's end was read: it
/// reads the stretch before as it comes into view, with a spinner meanwhile.
private final class TranscriptEarlierCell: UITableViewCell {
    static let reuseID = "transcript-earlier"
    private let spinner = UIActivityIndicatorView(style: .medium)
    private let label = UILabel()

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        backgroundColor = .clear
        selectionStyle = .none
        label.font = .preferredFont(forTextStyle: .footnote)
        label.adjustsFontForContentSizeCategory = true
        label.textColor = .secondaryLabel
        label.numberOfLines = 0
        label.textAlignment = .center
        let stack = UIStackView(arrangedSubviews: [spinner, label])
        stack.axis = .horizontal
        stack.spacing = 8
        stack.alignment = .center
        stack.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: contentView.centerXAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: contentView.layoutMarginsGuide.leadingAnchor),
            stack.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 14),
            stack.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -10),
        ])
        isAccessibilityElement = true
        accessibilityIdentifier = "transcript-earlier"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    func configure(_ state: TranscriptView.EarlierState) {
        switch state {
        case .loading, .available, .none:
            spinner.startAnimating()
            spinner.isHidden = false
            label.text = MuxviewL10n.string("agent_transcript_loading_earlier")
            accessibilityTraits = .staticText
        case .failed:
            spinner.stopAnimating()
            spinner.isHidden = true
            label.text = MuxviewL10n.string("agent_transcript_earlier_failed")
            accessibilityTraits = .button
        }
        accessibilityLabel = label.text
    }
}

/// The conversation's last row while the agent works: the working line and,
/// under it, what runs in the background.
private final class TranscriptActivityCell: UITableViewCell {
    static let reuseID = "transcript-activity"

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        backgroundColor = .clear
        selectionStyle = .none
        // Its lines are read as they are, each with its own identifier.
        isAccessibilityElement = false
        accessibilityIdentifier = "transcript-activity"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// Shows the lines: one set of them, held by whichever cell is the row now.
    func hold(_ lines: UIView) {
        guard lines.superview !== contentView else { return }
        lines.removeFromSuperview()
        lines.frame = contentView.bounds
        lines.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        contentView.addSubview(lines)
    }
}

private final class TranscriptCell: UITableViewCell {
    static let reuseID = "transcript-row"
    static let sideMargin: CGFloat = 16

    enum Style {
        case title, user, assistant, tool, tools, result, failedResult
        /// What the agent thought on the way.
        case thinking
        /// A long output's first row: how many lines it has.
        case outputHead
        /// Claude Code's own lines: a command's output, where it compacted.
        case note, compaction, summary

        /// Rows a tap opens and closes.
        var isToggle: Bool { self == .tools || self == .compaction || self == .outputHead }

        /// Space between the block's edge and its text.
        var padding: CGSize {
            switch self {
            case .user: CGSize(width: 12, height: 10)
            case .result, .failedResult, .outputHead: CGSize(width: 10, height: 8)
            case .summary: CGSize(width: 12, height: 10)
            case .title, .assistant, .thinking, .tool, .tools, .note, .compaction: .zero
            }
        }

        /// Gap above the row: a new turn stands apart, tool traffic stays tight.
        var gapAbove: CGFloat {
            switch self {
            case .title: 12
            case .user: 18
            case .assistant: 12
            case .thinking, .tool, .tools, .note, .summary: 6
            case .result, .failedResult, .outputHead: 4
            case .compaction: 20
            }
        }

        var fill: UIColor {
            switch self {
            case .user: VisualTokens.focusFill
            case .result, .failedResult, .outputHead, .summary: .tertiarySystemFill
            case .title, .assistant, .thinking, .tool, .tools, .note, .compaction: .clear
            }
        }

        /// Tool calls are context, and a session has far more of them than
        /// messages; a few lines keep the talk in view, and a tap opens the
        /// rest. An output shows whole: a long one folds behind its own row
        /// (`ToolOutput`).
        var lineLimit: Int {
            switch self {
            case .tool: 2
            case .tools, .compaction, .outputHead: 1
            case .note: 4
            // Claude Code shows a thought whole, as it does a reply.
            case .title, .user, .assistant, .thinking, .summary, .result, .failedResult: 0
            }
        }
    }

    /// Where the row is in a block that runs over several rows: a long
    /// output, under its head, reads as one block.
    enum Segment {
        case whole, top, middle, bottom

        var corners: CACornerMask {
            switch self {
            case .whole: [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMaxYCorner]
            case .top: [.layerMinXMinYCorner, .layerMaxXMinYCorner]
            case .middle: []
            case .bottom: [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
            }
        }

        /// The block goes on from the row above.
        var joinsAbove: Bool { self == .middle || self == .bottom }
        /// The block goes on into the row below.
        var joinsBelow: Bool { self == .top || self == .middle }
    }

    private let speakerLabel = UILabel()
    private let block = UIView()
    private let body: UITextView
    private var top: NSLayoutConstraint!
    private var insets: [NSLayoutConstraint] = []

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        // TextKit 1, so MarkdownLayoutManager can draw an answer's code fills.
        let storage = NSTextStorage()
        let layout = MarkdownLayoutManager()
        let container = NSTextContainer(size: CGSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        storage.addLayoutManager(layout)
        body = UITextView(frame: .zero, textContainer: container)
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        backgroundColor = .clear
        selectionStyle = .none

        speakerLabel.font = .preferredFont(forTextStyle: .footnote).bold()
        speakerLabel.adjustsFontForContentSizeCategory = true
        speakerLabel.textColor = .secondaryLabel
        block.layer.cornerRadius = 14
        block.layer.cornerCurve = .continuous
        body.isScrollEnabled = false
        body.isEditable = false
        body.backgroundColor = .clear
        body.textContainerInset = .zero
        body.textContainer.lineBreakMode = .byTruncatingTail
        // Web links set their own colour.
        body.linkTextAttributes = [:]

        let stack = UIStackView(arrangedSubviews: [speakerLabel, block])
        stack.axis = .vertical
        stack.spacing = 5
        stack.translatesAutoresizingMaskIntoConstraints = false
        body.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(stack)
        block.addSubview(body)
        top = stack.topAnchor.constraint(equalTo: contentView.topAnchor)
        insets = [
            body.topAnchor.constraint(equalTo: block.topAnchor),
            body.leadingAnchor.constraint(equalTo: block.leadingAnchor),
            block.trailingAnchor.constraint(equalTo: body.trailingAnchor),
            block.bottomAnchor.constraint(equalTo: body.bottomAnchor),
        ]
        NSLayoutConstraint.activate(insets + [
            top,
            stack.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: Self.sideMargin),
            stack.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -Self.sideMargin),
            stack.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// The text as shown, matches marked.
    var shownText: NSAttributedString? { body.attributedText }

    /// Some of the text is selected, to copy. Only a focused text view
    /// shows its selection; one left behind by a tap elsewhere does not count.
    var hasSelection: Bool { body.isFirstResponder && body.selectedRange.length > 0 }

    /// A tap on the text, for a row whose text opens and folds; long press
    /// still selects it. Returns whether the row changed.
    var onTextTap: (() -> Bool)? {
        didSet { textTap.isEnabled = onTextTap != nil }
    }

    /// The same for VoiceOver, by name.
    var textAction: (name: String, run: () -> Bool)? {
        didSet {
            body.accessibilityCustomActions = textAction.map { action in
                [UIAccessibilityCustomAction(name: action.name) { _ in action.run() }]
            }
        }
    }

    private lazy var textTap: UITapGestureRecognizer = {
        let tap = UITapGestureRecognizer(target: self, action: #selector(textTapped))
        // Not the cell: a table cell, as a gesture's delegate, turns down
        // gestures it does not know.
        tap.delegate = textTapDelegate
        tap.isEnabled = false
        body.addGestureRecognizer(tap)
        return tap
    }()
    private let textTapDelegate = BesideTextGestures()

    @objc private func textTapped() { _ = onTextTap?() }

    /// The text runs past the lines the row shows.
    var isTruncated: Bool {
        layoutIfNeeded()
        let layout = body.layoutManager
        let shown = layout.glyphRange(for: body.textContainer)
        if NSMaxRange(shown) < layout.numberOfGlyphs { return true }
        guard shown.length > 0 else { return false }
        return layout.truncatedGlyphRange(inLineFragmentForGlyphAt: NSMaxRange(shown) - 1).location != NSNotFound
    }

    /// Where `range` of the text sits, in this cell's coordinates.
    func rect(of range: NSRange) -> CGRect? {
        layoutIfNeeded()
        let layout = body.layoutManager
        let glyphs = layout.glyphRange(forCharacterRange: range, actualCharacterRange: nil)
        guard glyphs.length > 0 else { return nil }
        let rect = layout.boundingRect(forGlyphRange: glyphs, in: body.textContainer)
        return body.convert(rect, to: self)
    }

    /// `showsAll` lifts the line limit, for a row that holds the match Find
    /// shows; `lines` sets one instead of the style's. `opens` makes the
    /// whole row a toggle, as a folded output's preview is.
    func configure(
        style: Style, speaker: String?, status: String? = nil, text: NSAttributedString, row: Int, showsAll: Bool = false,
        segment: Segment = .whole, lines: Int? = nil, opens: Bool = false
    ) {
        if let speaker, let status {
            let out = NSMutableAttributedString(string: speaker, attributes: [
                .font: speakerLabel.font as Any, .foregroundColor: UIColor.secondaryLabel,
            ])
            out.append(NSAttributedString(string: " · " + status, attributes: [
                .font: UIFont.preferredFont(forTextStyle: .footnote), .foregroundColor: UIColor.tertiaryLabel,
            ]))
            speakerLabel.attributedText = out
        } else {
            speakerLabel.attributedText = nil
            speakerLabel.text = speaker
        }
        speakerLabel.isHidden = speaker == nil
        block.backgroundColor = style.fill
        block.layer.maskedCorners = segment.corners
        top.constant = segment.joinsAbove ? 0 : style.gapAbove
        let padding = style.padding
        insets[0].constant = segment.joinsAbove ? 0 : padding.height
        insets[1].constant = padding.width
        insets[2].constant = padding.width
        // A little room between a long output's head and its first line.
        insets[3].constant = segment.joinsBelow ? (style == .outputHead ? 3 : 0) : padding.height
        body.textContainer.maximumNumberOfLines = showsAll ? 0 : (lines ?? style.lineLimit)
        body.attributedText = Self.alignedByScript(text)
        // A row folded again keeps its text, and the reused text view its
        // open height, unless the new line limit is laid out anew.
        body.layoutManager.textContainerChangedGeometry(body.textContainer)
        body.invalidateIntrinsicContentSize()
        body.accessibilityIdentifier = "transcript-text-\(row)"
        onTextTap = nil
        textAction = nil
        // A folded run is tapped as a whole; its text must not take the tap.
        let toggles = style.isToggle || opens
        body.isUserInteractionEnabled = !toggles
        isAccessibilityElement = toggles
        accessibilityTraits = .none
        accessibilityLabel = nil
        accessibilityValue = nil
        accessibilityHint = nil
        accessibilityIdentifier = "transcript-row-\(row)"
    }
}

/// Lets a tap on a row's text go on beside the text view's own taps and
/// presses, so the text stays selectable.
private final class BesideTextGestures: NSObject, UIGestureRecognizerDelegate {
    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool { true }
}

extension TranscriptCell {
    /// Each paragraph runs in the direction of its own script: an English
    /// answer reads left to right in an Arabic interface, and an Arabic
    /// question right to left in an English one.
    static func alignedByScript(_ text: NSAttributedString) -> NSAttributedString {
        let out = NSMutableAttributedString(attributedString: text)
        let string = out.string as NSString
        var location = 0
        while location < string.length {
            let range = string.paragraphRange(for: NSRange(location: location, length: 0))
            if range.length > 0, let rtl = firstStrongIsRightToLeft(string.substring(with: range)) {
                let existing = out.attribute(.paragraphStyle, at: range.location, effectiveRange: nil) as? NSParagraphStyle
                let style = (existing?.mutableCopy() as? NSMutableParagraphStyle) ?? NSMutableParagraphStyle()
                style.baseWritingDirection = rtl ? .rightToLeft : .leftToRight
                style.alignment = rtl ? .right : .left
                out.addAttribute(.paragraphStyle, value: style, range: range)
            }
            location = max(NSMaxRange(range), location + 1)
        }
        return out
    }

    /// The direction of the first letter; nil for a paragraph without letters.
    private static func firstStrongIsRightToLeft(_ text: String) -> Bool? {
        for scalar in text.unicodeScalars {
            let value = scalar.value
            // Hebrew, Arabic, Syriac, Thaana, N'Ko and their presentation forms.
            if (0x0590...0x08FF).contains(value) || (0xFB1D...0xFDFF).contains(value) || (0xFE70...0xFEFF).contains(value) {
                return true
            }
            if scalar.properties.isAlphabetic { return false }
        }
        return nil
    }
}

private extension UIFont {
    func bold() -> UIFont {
        guard let descriptor = fontDescriptor.withSymbolicTraits(.traitBold) else { return self }
        return UIFont(descriptor: descriptor, size: 0)
    }
}

/// The line a transcript ends in while its agent works, as the terminal
/// draws it: its own spinner mark turning (Claude Code's "· ✢ ✳ ✶ ✻ ✽" and
/// back, a frame each 120 ms; Codex's "•" blinking with "◦" each 600 ms),
/// then what it is doing and for how long. Also used under a mirrored
/// terminal screen.
final class TranscriptActivityView: UIView {
    enum Spinner: Equatable {
        case claude
        case codex
        /// Grok Build's braille dots.
        case grok
        /// The Antigravity CLI's braille dots.
        case agy

        static func of(_ kind: AgentKind) -> Spinner {
            switch kind {
            case .claude: .claude
            case .codex: .codex
            case .grok: .grok
            case .agy: .agy
            }
        }

        /// The frames and how long each shows, from the CLIs' own code
        /// (Claude Code 2.1.327). "✳" is also an emoji; the selector after
        /// it asks for the plain symbol.
        var frames: [String] {
            switch self {
            case .claude: ["·", "✢", "✳\u{FE0E}", "✶", "✻", "✽", "✽", "✻", "✶", "✳\u{FE0E}", "✢", "·"]
            case .codex: ["•", "◦"]
            // Read off their screens: Grok Build 1.0.92, Antigravity CLI 1.5.22.
            case .grok: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
            case .agy: ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"]
            }
        }

        var interval: TimeInterval {
            switch self {
            case .claude: 0.12
            case .codex: 0.6
            case .grok, .agy: 0.08
            }
        }

        /// The marks a working line read off the screen starts with.
        static let marks: Set<Character> = ["·", "✢", "*", "✳", "✶", "✻", "✽", "•", "◦"]
    }

    struct Text: Equatable {
        var label: String
        var detail: String?
        /// Between the label and the detail: " · ", or " " for Claude Code's
        /// own "Processing… (2m 5s)".
        var separator = " · "
        /// Lines under it, as the terminal shows them under its working
        /// line (`⎿ Tip: …`).
        var notes: [String] = []
        /// What the terminal draws under the call in progress (a
        /// subagent's latest steps, a command's output so far).
        var progress: [String] = []
        /// The steps the terminal draws as under way over its working line,
        /// top first: calls made together run side by side.
        var steps: [ClaudeScreens.Step] = []
        var spinner: Spinner = .claude
    }

    var text: Text? {
        didSet {
            guard text != oldValue else { return }
            render()
        }
    }

    private let mark = UILabel()
    private let label = UILabel()
    /// A row for each step under way, over the working line.
    private let stepRows = UIStackView()
    private var timer: Timer?
    private var frame_ = 0

    override init(frame: CGRect) {
        super.init(frame: frame)
        mark.font = UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .monospacedSystemFont(ofSize: 15, weight: .semibold))
        mark.adjustsFontForContentSizeCategory = true
        mark.textColor = VisualTokens.accent
        mark.textAlignment = .center
        mark.isAccessibilityElement = false
        label.adjustsFontForContentSizeCategory = true
        label.numberOfLines = 1
        label.lineBreakMode = .byTruncatingTail
        let stack = UIStackView(arrangedSubviews: [mark, label])
        stack.axis = .horizontal
        stack.spacing = 6
        stack.alignment = .firstBaseline
        stepRows.axis = .vertical
        stepRows.spacing = 8
        stepRows.isHidden = true
        // The steps under way stand over the working line, as in the terminal.
        let column = UIStackView(arrangedSubviews: [stepRows, stack])
        column.axis = .vertical
        column.spacing = 10
        column.translatesAutoresizingMaskIntoConstraints = false
        addSubview(column)
        NSLayoutConstraint.activate([
            // One width for every frame, so the words never move.
            mark.widthAnchor.constraint(equalToConstant: 14),
            column.topAnchor.constraint(equalTo: topAnchor, constant: 14),
            column.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -10),
            // Lined up with the transcript's text.
            column.leadingAnchor.constraint(equalTo: leadingAnchor, constant: TranscriptCell.sideMargin - 4),
            column.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -TranscriptCell.sideMargin),
        ])
        // An element, with its identifier, once it shows something (see render()).
        isAccessibilityElement = false
        accessibilityTraits = [.staticText, .updatesFrequently]
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        turn()
    }

    /// Turns the mark while the line shows on screen.
    private func turn() {
        guard let spinner = text?.spinner, window != nil else {
            timer?.invalidate()
            timer = nil
            return
        }
        mark.text = spinner.frames[frame_ % spinner.frames.count]
        guard timer == nil || timer?.timeInterval != spinner.interval else { return }
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: spinner.interval, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, let spinner = self.text?.spinner else { return }
                self.frame_ += 1
                self.mark.text = spinner.frames[self.frame_ % spinner.frames.count]
            }
        }
    }

    private func render() {
        // Hidden in an activity row that stays (work in the background), an
        // empty line was still found by VoiceOver and UI tests as "working".
        // Not being an element was not enough: the table still listed the
        // hidden line by its identifier (Codex 0.173 keeps a stopped command
        // running in the background), so it carries one only while it shows.
        isAccessibilityElement = text != nil
        accessibilityIdentifier = text == nil ? nil : "agent-activity"
        guard let text else {
            turn()
            mark.text = nil
            label.attributedText = nil
            showSteps([])
            accessibilityLabel = nil
            return
        }
        turn()
        showSteps(text.steps)
        // The mark read off the screen gives way to the one turning here.
        var words = text.label
        if let first = words.first, Spinner.marks.contains(first), words.dropFirst().first == " " {
            words = String(words.dropFirst(2))
        }
        let font = UIFont.preferredFont(forTextStyle: .subheadline)
        let out = NSMutableAttributedString(string: words, attributes: [
            .font: UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .systemFont(ofSize: 15, weight: .semibold)),
            .foregroundColor: VisualTokens.accent,
        ])
        if let detail = text.detail {
            out.append(NSAttributedString(string: text.separator + detail, attributes: [
                .font: font,
                .foregroundColor: UIColor.secondaryLabel,
            ]))
        }
        let under = text.progress + text.notes
        out.append(Self.under(under))
        label.numberOfLines = under.isEmpty ? 1 : 0
        label.attributedText = out
        let steps = text.steps.flatMap { [$0.title] + $0.under }
        accessibilityLabel = (steps + [text.detail.map { text.label + ", " + $0 } ?? text.label] + under).joined(separator: ", ")
    }

    /// The lines the terminal draws under a step or the working line, each
    /// on a line of its own after the one above, set as it sets them: "⎿"
    /// and two spaces, then the words, and every wrapped or further line
    /// under the words, not under the mark. Joined as they were, a long
    /// command wrapped back under the "⎿" and its output's next lines
    /// started there too.
    static func under(_ lines: [String]) -> NSAttributedString {
        let font = UIFont.preferredFont(forTextStyle: .footnote)
        let mark = "⎿"
        let lead = mark + "  "
        let hangs = lines.contains { $0.hasPrefix(mark) }
        let indent = hangs ? (lead as NSString).size(withAttributes: [.font: font]).width : 0
        let out = NSMutableAttributedString()
        for line in lines {
            let marked = line.hasPrefix(mark)
            let style = NSMutableParagraphStyle()
            style.headIndent = indent
            style.firstLineHeadIndent = marked ? 0 : indent
            let words = marked ? lead + line.dropFirst().trimmingCharacters(in: .whitespaces) : line
            out.append(NSAttributedString(string: "\n" + words, attributes: [
                .font: font,
                .foregroundColor: UIColor.secondaryLabel,
                .paragraphStyle: style,
            ]))
        }
        return out
    }

    /// Each step under way as the terminal draws it: its line behind the grey
    /// dot of a step that runs (drawn always; the terminal blinks it), and
    /// the lines under it ("⎿ $ cargo test (7s)").
    private func showSteps(_ steps: [ClaudeScreens.Step]) {
        stepRows.arrangedSubviews.forEach { $0.removeFromSuperview() }
        stepRows.isHidden = steps.isEmpty
        for step in steps {
            let dot = UILabel()
            dot.text = "●"
            dot.font = mark.font
            dot.adjustsFontForContentSizeCategory = true
            dot.textColor = .tertiaryLabel
            dot.textAlignment = .center
            dot.isAccessibilityElement = false
            let words = UILabel()
            words.numberOfLines = 0
            words.adjustsFontForContentSizeCategory = true
            let out = NSMutableAttributedString(string: step.title, attributes: [
                .font: UIFont.preferredFont(forTextStyle: .subheadline),
                .foregroundColor: UIColor.label,
            ])
            out.append(Self.under(step.under))
            words.attributedText = out
            let row = UIStackView(arrangedSubviews: [dot, words])
            row.axis = .horizontal
            row.spacing = 6
            row.alignment = .firstBaseline
            dot.widthAnchor.constraint(equalToConstant: 14).isActive = true
            stepRows.addArrangedSubview(row)
        }
    }
}

/// What the agent still runs in the background, under the conversation, as
/// Claude Code lists it under its footer: a heading, then a row each.
final class TranscriptBackgroundView: UIView {
    enum Row: Equatable {
        /// An agent, or the shell commands: words alone.
        case text(String)
        /// A workflow: its words, and under them a bar for how far it has got.
        case workflow(AgentConversation.BackgroundWorkflow)

        /// For a screen reader, which sees neither the bar's colour nor the
        /// mark that say how a workflow ended.
        fileprivate var spoken: String {
            switch self {
            case .text(let words): return words
            case .workflow(let workflow):
                let name = switch workflow.state {
                case .running: workflow.name
                case .completed: workflow.name + ", " + MuxviewL10n.string("agent_finished")
                case .failed: workflow.name + ", " + MuxviewL10n.string("agent_background_trouble")
                }
                return workflow.stats.isEmpty ? name : name + " · " + workflow.stats
            }
        }
    }

    var rows: [Row]? {
        didSet {
            guard rows != oldValue else { return }
            render()
        }
    }

    private let heading = UILabel()
    /// The heading, then the rows' views.
    private let list = UIStackView()
    private var rowViews: [TranscriptBackgroundRow] = []

    override init(frame: CGRect) {
        super.init(frame: frame)
        heading.text = MuxviewL10n.string("agent_background")
        heading.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .semibold))
        heading.adjustsFontForContentSizeCategory = true
        heading.textColor = .secondaryLabel
        heading.numberOfLines = 0
        list.axis = .vertical
        list.addArrangedSubview(heading)
        list.translatesAutoresizingMaskIntoConstraints = false
        addSubview(list)
        NSLayoutConstraint.activate([
            list.topAnchor.constraint(equalTo: topAnchor, constant: 6),
            list.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -10),
            list.leadingAnchor.constraint(equalTo: leadingAnchor, constant: TranscriptCell.sideMargin),
            list.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -TranscriptCell.sideMargin),
        ])
        // An element once it shows something (see render()).
        isAccessibilityElement = false
        accessibilityTraits = [.staticText, .updatesFrequently]
        accessibilityIdentifier = "agent-background"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// The rows change every couple of seconds while time ticks, so a view
    /// that shows the same thing goes on showing it: a bar moves on from
    /// where it stood, and nothing is drawn from the start again.
    private func render() {
        let rows = rows ?? []
        var old = rowViews
        rowViews = rows.map { row in
            guard let same = old.firstIndex(where: { $0.goesOn(as: row) }) else { return TranscriptBackgroundRow(row) }
            let view = old.remove(at: same)
            view.show(row)
            return view
        }
        old.forEach { $0.removeFromSuperview() }
        for (index, view) in rowViews.enumerated() {
            let place = index + 1 // The heading comes first.
            guard list.arrangedSubviews.count <= place || list.arrangedSubviews[place] !== view else { continue }
            list.insertArrangedSubview(view, at: place)
        }
        isAccessibilityElement = !rows.isEmpty
        accessibilityLabel = rows.isEmpty ? nil : ([heading.text ?? ""] + rows.map(\.spoken)).joined(separator: ", ")
    }

    /// The words follow the text size by themselves; the mark drawn among a
    /// workflow's doesn't.
    func textSizeChanged() {
        rowViews.forEach { $0.showWords() }
    }
}

/// One row of what runs in the background: words, and a workflow's bar.
private final class TranscriptBackgroundRow: UIView {
    /// The bar's length on a wide screen: enough to read off, without a line
    /// right across a tablet.
    private static let barWidth: CGFloat = 280

    private var row: TranscriptBackgroundView.Row
    private let label = UILabel()
    private let bar: UIProgressView?

    init(_ row: TranscriptBackgroundView.Row) {
        self.row = row
        if case .workflow = row { bar = UIProgressView(progressViewStyle: .default) } else { bar = nil }
        super.init(frame: .zero)
        label.numberOfLines = 0
        label.adjustsFontForContentSizeCategory = true
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        var constraints = [
            label.leadingAnchor.constraint(equalTo: leadingAnchor),
            label.trailingAnchor.constraint(equalTo: trailingAnchor),
        ]
        if let bar {
            bar.translatesAutoresizingMaskIntoConstraints = false
            addSubview(bar)
            let wide = bar.trailingAnchor.constraint(equalTo: trailingAnchor)
            wide.priority = .defaultHigh
            constraints += [
                label.topAnchor.constraint(equalTo: topAnchor, constant: 2),
                bar.topAnchor.constraint(equalTo: label.bottomAnchor, constant: 5),
                bar.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -6),
                bar.leadingAnchor.constraint(equalTo: leadingAnchor),
                bar.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
                bar.widthAnchor.constraint(lessThanOrEqualToConstant: Self.barWidth),
                wide,
            ]
        } else {
            constraints += [
                label.topAnchor.constraint(equalTo: topAnchor),
                label.bottomAnchor.constraint(equalTo: bottomAnchor),
            ]
        }
        NSLayoutConstraint.activate(constraints)
        showWords()
        showProgress(animated: false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// Whether `next` can be this row a moment later: words, or the workflow
    /// of that name. One that ended doesn't run again: that is another run of
    /// it, whose bar starts afresh.
    func goesOn(as next: TranscriptBackgroundView.Row) -> Bool {
        switch (row, next) {
        case (.text, .text): return true
        case (.workflow(let now), .workflow(let next)):
            return now.name == next.name && (now.state == .running || now.state == next.state)
        default: return false
        }
    }

    func show(_ next: TranscriptBackgroundView.Row) {
        guard next != row else { return }
        row = next
        showWords()
        showProgress(animated: window != nil)
    }

    func showWords() {
        let font = UIFont.preferredFont(forTextStyle: .footnote)
        let words: String
        var mark: UIImage?
        switch row {
        case .text(let text): words = text
        case .workflow(let workflow):
            words = [workflow.name, workflow.stats].filter { !$0.isEmpty }.joined(separator: " · ")
            let symbol: String? = switch workflow.state {
            case .running: nil
            case .completed: "checkmark.circle.fill"
            case .failed: "exclamationmark.circle.fill"
            }
            mark = symbol.flatMap(UIImage.init(systemName:))?.withTintColor(Self.tint(workflow.state), renderingMode: .alwaysOriginal)
        }
        let style: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: UIColor.secondaryLabel]
        let out = NSMutableAttributedString(string: words, attributes: style)
        if let mark {
            // The colour alone doesn't tell everyone how it ended. The mark
            // keeps within the line, font and all, so a row that ends grows
            // no taller, and the space doesn't break: it stays with the last
            // word.
            let attachment = NSTextAttachment(image: mark)
            let side = font.pointSize.rounded()
            attachment.bounds = CGRect(x: 0, y: (font.capHeight - side) / 2, width: side, height: side)
            let end = NSMutableAttributedString(string: "\u{00A0}")
            end.append(NSAttributedString(attachment: attachment))
            end.addAttributes(style, range: NSRange(location: 0, length: end.length))
            out.append(end)
        }
        label.attributedText = out
    }

    private func showProgress(animated: Bool) {
        guard let bar, case .workflow(let workflow) = row else { return }
        bar.progressTintColor = Self.tint(workflow.state)
        bar.setProgress(Float(workflow.percent) / 100, animated: animated)
    }

    private static func tint(_ state: AgentConversation.BackgroundWorkflow.State) -> UIColor {
        switch state {
        case .running: VisualTokens.accent
        case .completed: .systemGreen
        case .failed: .systemRed
        }
    }
}
#endif
