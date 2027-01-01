#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One session: the conversation from its log, and, while Herdr runs it, a
/// way to answer and to send the next message.
@MainActor
final class AgentSessionViewController: UIViewController, UITextViewDelegate {
    let context: AgentContext
    /// The open page this conversation is; the one a `/new` replaces hands it on.
    weak var page: OpenPage?
    /// The row's dots, right under the title bar.
    private var dots: OpenDotsView?
    /// The way back in the title bar, where the page has one.
    private var back: (() -> Void)?
    private var session: AgentSession?
    private var agent: HerdrAgent?
    /// The pane this screen was opened on, for an agent Herdr cannot tie to a
    /// session; with its Herdr session, because pane ids repeat across sessions.
    private let openedAgentId: String?
    /// The log of a Codex started from here, once found in its sessions folder.
    private var discoveredSessionId: String?
    /// A Codex here moved on to a new conversation at this time (`/new`, or
    /// "clear context" under a plan): its log comes with its first message,
    /// and is a thread begun no earlier than this.
    private let newConversationAt: Date?
    /// The conversation a `/new` handed this screen (Claude Code), kept
    /// while Herdr still names the one before it for the pane.
    private let followedSessionId: String?
    /// What the agent still runs in the background, as the last look found it.
    private var background: AgentConversation.Background?
    /// What slash commands sent from here printed, read off Codex's screen
    /// (Codex keeps none of it in its log): where each goes in the log (the
    /// number of entries it had when the command went), the command, and
    /// its output. Codex's own screen keeps them only until it restarts too.
    private var commandOutputs: [AgentConversation.CommandOutput] = []

    /// The conversation as Muxview's core follows it: its log (from its end,
    /// and earlier stretches as the reader scrolls up), the agent's screen,
    /// the messages on their way. This screen holds the loop: it looks while
    /// it shows (the poll timer) and the conversation goes with it.
    private let conversation: AgentConversation?
    /// The log goes back further than what was read.
    private var hasEarlier = false
    /// A read further back asked of the conversation; the look that reads it
    /// answers.
    private var earlierAnswer: ((AgentConversation.Earlier) -> Void)?
    /// How many turns sent from here ended with the agent's answer: leaving
    /// after one is a calm moment for the rating prompt.
    private var turnsFinished = 0
    /// How many of them the person already left with.
    private var turnsLeftWith = 0
    /// An earlier stretch of the log is being read.
    private var loadingEarlier = false
    /// Told when the stretch being read is in (Find asked while a scroll read).
    private var earlierWaiters: [(Bool) -> Void] = []
    /// Find reads earlier stretches until it has a match.
    private var findingEarlier = false
    /// Text to find once the conversation shows: the session was opened from a search.
    private var findOnOpen: String?
    private var transcriptView: TranscriptView?
    private var dialogText = ""
    /// Claude Code's side-question panel (`/btw`) as last read off its
    /// screen. Its log never holds it; like the panel in place of the box,
    /// the card stands in for the message field until Esc closes it.
    private var sideQuestion: ClaudeScreens.SideQuestion?
    /// The side question's copy key shows ✓ for a moment once it has copied.
    private var copiedAt: Date?
    /// Claude Code's working line as last read off its screen, and when.
    private var screenWorking: (activity: ClaudeScreens.Activity, at: Date)?
    /// The log as last shown: the steps Claude Code's screen draws as under
    /// way are told from calls that have come back by it.
    private var shownLog: SessionTranscript?
    private var screenText = ""
    private var polling = false
    /// A look was asked while one was out: it comes right after.
    private var pollAgain = false
    /// What waits for a look that starts from now on.
    private var lookWaiters: [() -> Void] = []
    private var busy = false
    /// Keys tapped under a question, sent in order.
    private var pendingKeys: [String] = []
    private var sendingKeys = false
    /// An answering key (anything but a move) is on its way.
    private var answerQueued = false {
        didSet { if !answerQueued { stopping = false } }
    }
    /// The key on its way is Stop's.
    private var stopping = false
    /// When the answer reached the terminal: the question stays dimmed until a
    /// look taken since shows what the agent does next, so it never reads as
    /// unanswered for the moment in between.
    private var answerLandedAt: Date?
    private static let movingKeys: Set<String> = ["up", "down", "shift+left", "shift+right"]
    private var pollTimer: Timer?
    private var didScrollToEnd = false

    private let content = UIView()
    private let placeholder = UILabel()
    private let mirror = UITextView()
    /// Floats over the conversation's end, iOS 26 style: no bar behind it.
    /// The conversation runs under it to the screen's bottom edge, its end
    /// held clear by an inset, and blurs where it passes underneath.
    let floatingBar = UIView()
    private let bottomStack = UIStackView()
    /// Over the floating controls at their trailing edge, the jump to the
    /// end, once the reader scrolled up a little way: only a jump they
    /// scrolled for floats over the words.
    private let jumpCapsule = UIView()
    private let jumpGlass = FloatingGlassChrome.makeEffectView(cornerRadius: AgentSessionViewController.shellHeight / 2)
    private let jumpButton = UIButton(type: .system)
    /// In the title bar beside More, sharing its glass, the way Mail keeps
    /// its arrows there: the button to the person's previous message. It is
    /// there whenever the conversation has rows, so it lives in a bar that is
    /// always there and covers none of the words; with nowhere to go it dims
    /// rather than leaving, so the title does not move.
    private lazy var mineItem: UIBarButtonItem = {
        // Not the up arrow alone: that is Send's.
        let item = UIBarButtonItem(
            image: UIImage(systemName: "arrow.up.message"),
            style: .plain, target: self, action: #selector(mineTapped)
        )
        item.accessibilityLabel = MuxviewL10n.string("agent_jump_to_your_message")
        item.accessibilityIdentifier = "agent-jump-to-your-message"
        return item
    }()
    /// A tap on the button to the person's previous message reads further
    /// back while it looks for one; a spinner stands in its place meanwhile.
    private var seekingMine = false
    /// How many earlier stretches one tap on it reads at most.
    private static let mineReads = 8
    /// The agent's question, its note and the keys, on one glass panel.
    private let questionPanel = FloatingGlassChrome.makeEffectView(cornerRadius: 26, interactive: false)
    private let questionStack = UIStackView()
    /// The conversation's end is kept this far above the floating controls.
    private var bottomClearance: CGFloat = 0
    private lazy var screenStackBottom = screenStack.bottomAnchor.constraint(equalTo: content.bottomAnchor)
    private let dialogCard = UIView()
    /// A long question scrolls inside the card, which takes at most part of the screen.
    private let dialogScroll = UIScrollView()
    /// When a message was last sent from here.
    private var lastSentAt: Date?
    /// A new question waits for the card's layout to open where it asks.
    private var questionPending = false
    /// The native card's wrapped lines settle over a pass or two, so it
    /// keeps opening at its question until then, or until it is scrolled.
    private var questionSettlesUntil: Date?
    private let dialogLabel = UILabel()
    /// Claude Code's dialog in the system's own controls, when it sorts
    /// into one (`AgentDialogLayout`); otherwise `dialogLabel` shows it as
    /// the terminal does.
    private let nativeDialog = AgentDialogView()
    private var dialogLayout: AgentDialogLayout?
    private let dialogTextBox = UIView()
    private lazy var dialogTerminalCap = dialogScroll.heightAnchor.constraint(lessThanOrEqualTo: view.heightAnchor, multiplier: 0.4)
    /// The native card holds its choices too, so it may take more of the screen.
    private lazy var dialogNativeCap = dialogScroll.heightAnchor.constraint(lessThanOrEqualTo: view.heightAnchor, multiplier: 0.62)
    private let dialogNote = UILabel()
    private let keysRow = UIStackView()
    /// Under a mirrored screen, what the agent is doing; over a log the
    /// transcript shows it as its last line.
    private let screenActivity = TranscriptActivityView()
    /// Ticks the time a working turn has taken.
    private var activityTimer: Timer?
    /// The last state read out to VoiceOver.
    private var announcedStatus: HerdrAgentStatus?
    /// What the session runs, as the last look found it.
    private var runs: AgentConversation.Runs?
    /// The message the agent was started for.
    private let startedWith: String?
    /// When Start was tapped in New Session, for an agent started there.
    private let startedAt: Date?
    /// That message until it is sent: the agent takes it once it is at its
    /// prompt, after a first question (trust this folder?) if one comes.
    private var firstMessage: String?
    /// Messages sent from here that the log does not show yet; the
    /// conversation shows them after the log's own, marked as on their way.
    private var outbox = AgentOutbox()
    /// Messages typed at the desk that the agent holds for its next step.
    private var deskQueue: [String] = []
    /// The first message's place in the outbox.
    private var firstMessageId: Int?
    /// The log as last read.
    private var logTranscript: SessionTranscript?
    private let composerRow = UIStackView()
    /// The glass capsule around the field and its send button, as Messages draws it.
    private let fieldShell = FloatingGlassChrome.makeEffectView(cornerRadius: AgentSessionViewController.shellHeight / 2, interactive: false)
    /// One line of text in the shell; the field grows from there.
    private static let shellHeight: CGFloat = 44
    private let field = AgentPromptTextView()
    /// Photos, files and pasted images go to the server; their paths into the message.
    private lazy var attachments = AgentAttachmentControl(
        kind: context.kind, presenter: self, field: field, remote: { [weak self] in self?.context.remote }
    )
    private let fieldPlaceholder = UILabel()
    /// `/` commands, `@` files and Claude Code's suggested next message, above the box.
    private lazy var completion = AgentComposerCompletion(
        kind: context.kind, home: context.home, remote: { [weak self] in self?.context.remote },
        folder: { [weak self] in self?.agent?.cwd ?? self?.session?.cwd }
    )
    private let sendButton = AgentSendButton(type: .system)
    /// A typed message is on its way to the agent.
    private var sendingMessage = false
    private let clearedFrom: String?
    /// The message Claude Code took back after a Stop, as its log line reads,
    /// and where the line sits. The log keeps it until the next message
    /// replaces it; it is left out meanwhile, as Claude Code's own screen
    /// leaves it out. The conversation lets it go once the log moves on.
    private var takenBack: AgentConversation.TakenBack?
    private let continueButton = UIButton(configuration: AgentSessionViewController.prominentConfiguration())
    private let continueNote = UILabel()
    /// Five lines; past them the field keeps this height and scrolls.
    private static let fieldMaxHeight: CGFloat = 132
    /// The field's only height rule: its text's height, up to five lines.
    /// The field always scrolls and never sizes itself. A text view switched
    /// between the two loses its height in the layout: switched back after a
    /// long message was sent, it had no height rule left and went to 0.
    private lazy var fieldHeight = field.heightAnchor.constraint(equalToConstant: Self.fieldMaxHeight)
    /// The session the unsent text is kept under: as opened, so it is found again.
    private lazy var draftKey: String? = sessionId ?? openedAgentId

    /// A switch of the running session's mode, model, effort or Ultracode is
    /// under way: the spinner shows in the button that started it.
    private var switching = false
    /// Counts the steps of the switches from here: one that ends leaves the
    /// spinner of the next alone.
    private var switchTurn = 0
    /// One of the agent's pickers, or its question, waits for a pick here.
    private var pickerOpen = false
    /// What a tap came to, not shown yet (`tell`).
    private var untold: UIAlertController?
    /// The files the person agreed on this screen that the agent may save a
    /// switch in (`AgentKind.liveSwitchSaves`): asked once a screen.
    private var liveSavesAgreed: Set<String> = []
    /// Find in the conversation, Safari style: a field floating where the
    /// message field is, the count, and the way to the matches before and after.
    private let findRow = UIStackView()
    private let findShell = FloatingGlassChrome.makeEffectView(cornerRadius: AgentSessionViewController.shellHeight / 2, interactive: false)
    private let findField = UITextField()
    private let findCount = UILabel()
    private let findPrevious = UIButton(type: .system)
    private let findNext = UIButton(type: .system)
    private var finding = false
    private var findDebounce: Timer?

    /// Over a bare terminal screen: what it is, and the way to the whole
    /// conversation when Herdr's session hook is missing.
    private let screenStack = UIStackView()
    private let screenHeader = UIStackView()
    private let screenLabel = UILabel()
    private let linkButton = UIButton(configuration: .plain())
    /// Herdr's session hook would tie this terminal to its log.
    private var offersHook = false
    private var installingLink = false
    /// A log written this recently may still be open in a terminal Herdr does
    /// not see (Zellij, tmux, a plain shell), so Continue asks first.
    private static let recentWrite: TimeInterval = 30 * 60

    /// `clearedFrom`: the session this screen took over from after a `/new`
    /// in the same pane, which Herdr may still name for it.
    /// `newConversationAt`: a Codex's new conversation has no log yet; it is
    /// found once it has (see `newConversationAt`).
    init(
        context: AgentContext, session: AgentSession?, agent: HerdrAgent?, startedWith prompt: String? = nil,
        startedAt: Date? = nil, clearedFrom: String? = nil, newConversationAt: Date? = nil, find: String? = nil
    ) {
        self.startedAt = startedAt
        self.findOnOpen = find
        self.context = context
        self.session = session
        self.agent = agent
        self.openedAgentId = agent?.id
        self.clearedFrom = clearedFrom?.lowercased()
        self.newConversationAt = newConversationAt
        self.followedSessionId = clearedFrom == nil ? nil : agent?.sessionId?.lowercased()
        self.startedWith = prompt
        self.firstMessage = prompt
        // The session shown: the one opened, the one a /new handed over, or
        // the one Herdr names for the agent unless it is the one before a
        // /new; else the terminal's, once the conversation finds it.
        let named = agent?.sessionId?.lowercased()
        let known = session?.id
            ?? (clearedFrom == nil ? nil : named)
            ?? (named == clearedFrom?.lowercased() ? nil : named)
        self.conversation = context.remote.map { remote in
            let memory = AgentHostMemory.of(remote.host)
            if let known, let agent { memory.opened(context.kind, sessionId: known, agent: agent) }
            if startedAt != nil, let agent { memory.noteStarted(agent.id) }
            let conversation = AgentConversation(
                remote: remote, home: context.home, target: known.map { .session($0) } ?? .terminal(agent?.id ?? "")
            )
            // Opened from the list: its log is read at once, not looked up first.
            if let session { conversation.know(session) }
            return conversation
        }
        super.init(nibName: nil, bundle: nil)
        if let prompt, sessionId != nil {
            firstMessageId = conversation?.addWaiting(prompt)
            syncOutgoing()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    var sessionId: String? {
        if let id = session?.id { return id }
        // After a /new Herdr may go on naming the conversation before it.
        if let id = agent?.sessionId?.lowercased(), id != clearedFrom { return id }
        return followedSessionId ?? discoveredSessionId
    }

    /// The conversation comes from a log, or will once it has one; without
    /// one the agent's screen is mirrored, and a sent message shows there.
    private var readsLog: Bool { sessionId != nil || newConversationAt != nil }

    // MARK: - View

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = VisualTokens.canvas
        view.accessibilityIdentifier = "agent-session"
        navigationItem.largeTitleDisplayMode = .never
        buildLayout()
        updateTitle()
        updateMenu()
        // A session XFiles just started opens as the conversation it will
        // be: the message it was given, then the agent at work. The log
        // takes over once the agent writes it. Without a known session
        // there is no log to wait for, so the screen is mirrored instead.
        if session == nil, readsLog {
            if outbox.isEmpty {
                placeholder.text = MuxviewL10n.string("agent_no_log")
            } else {
                render()
            }
        }
        // What was typed here before and not sent.
        if firstMessage == nil, let draftKey {
            field.text = context.draft(session: draftKey)
            followCompletion()
        }
        updateBottom()
        showDots(dots)
        if context.kind == .codex || context.kind == .grok {
            // The models Continue offers, as the agent's list has them.
            Task { [weak self] in
                guard let self, await self.context.refreshCodexModels() else { return }
                self.updateMenu()
            }
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        // Measured at the field's width: a restored draft, a turned screen,
        // larger text.
        fitField()
        updateBottomClearance()
        showQuestion()
    }

    /// The conversation runs under the floating controls; its end, the
    /// mirrored screen and the activity line stay clear of them.
    private func updateBottomClearance() {
        let clearance = floatingBar.isHidden ? 0 : max(0, content.frame.maxY - floatingBar.frame.minY + 14)
        bottomClearance = clearance
        screenStackBottom.constant = -max(clearance, content.safeAreaInsets.bottom)
        transcriptView?.bottomClearance = clearance
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        poll()
        pollTimer?.invalidate()
        // Every 2 s; a tick while a look is out (a slow link) waits for the next.
        pollTimer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                if let untold = self.untold { self.tell(untold) }
                if !self.polling { self.poll() }
            }
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if let untold { tell(untold) }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        activityTimer?.invalidate()
        activityTimer = nil
        pollTimer?.invalidate()
        pollTimer = nil
    }

    /// A turn sent from here ended with its answer, and the person went back
    /// to a list or the files: a calm moment for the system's rating prompt,
    /// if one is due. Not while the agent waits at a question, and not when
    /// another conversation took this one's place.
    func askForReviewOnLeaving(from screens: UIViewController?) {
        guard turnsFinished > turnsLeftWith, agent?.status != .blocked, dialogText.isEmpty else { return }
        // The conversation stays open: only a turn since the last time counts.
        turnsLeftWith = turnsFinished
        let nav = screens as? UINavigationController
        context.host.sessionLeft(from: screens) { [weak nav] in
            // Back in the agent app's lists, not in another conversation.
            !(nav?.topViewController is OpenRowViewController)
        }
    }

    // MARK: - An open page

    /// This conversation shows `session`, or the agent when it has no session yet.
    func shows(_ session: AgentSession?, agent other: HerdrAgent?) -> Bool {
        if let id = session?.id ?? other?.sessionId?.lowercased() { return sessionId == id }
        return other != nil && other?.id == agent?.id
    }

    /// The agent to follow while this screen is out of sight.
    var followed: HerdrAgent? { agent }

    /// Takes over from the conversation before it in the same tab.
    func take(over page: OpenPage?, from old: AgentSessionViewController) {
        self.page = page
        showBack(old.back)
        showDots(old.dots)
        old.dots = nil
        tellPage()
    }

    /// What the page says about itself: its name, and what the agent does.
    func tellPage() {
        guard let page else { return }
        page.title = ownTitle ?? context.kind.displayName
        page.detail = (session?.projectName ?? (session?.cwd ?? agent?.cwd).map { ($0 as NSString).lastPathComponent }) ?? ""
        page.tell(agent.map { dialogText.isEmpty ? $0.status : .blocked })
    }

    /// The conversation's title, once it has one.
    var ownTitle: String? { session?.displayTitle ?? agent?.sessionTitle }

    func showBack(_ back: (() -> Void)?) {
        self.back = back
        guard back != nil else {
            navigationItem.leftBarButtonItem = nil
            return
        }
        guard navigationItem.leftBarButtonItem == nil else { return }
        let item = UIBarButtonItem(
            image: UIImage(systemName: "chevron.backward"), primaryAction: UIAction { [weak self] _ in self?.back?() }
        )
        item.accessibilityLabel = MuxviewL10n.string("agent_back")
        item.accessibilityIdentifier = "agent-back"
        navigationItem.leftBarButtonItem = item
    }

    func showDots(_ dots: OpenDotsView?) {
        if let old = self.dots, old !== dots, old.superview === viewIfLoaded { old.removeFromSuperview() }
        self.dots = dots
        guard isViewLoaded else { return }
        additionalSafeAreaInsets.top = dots == nil ? 0 : OpenDotsView.height
        guard let dots, dots.superview !== view else { return }
        dots.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(dots)
        NSLayoutConstraint.activate([
            dots.centerXAnchor.constraint(equalTo: view.safeAreaLayoutGuide.centerXAnchor),
            dots.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
        ])
        fadeUnderDots()
    }

    /// The conversation fades as it passes under the dots, as under the title.
    private func fadeUnderDots() {
        guard #available(iOS 26.0, *), let dots else { return }
        for old in dots.interactions where old is UIScrollEdgeElementContainerInteraction { dots.removeInteraction(old) }
        guard let scroll = transcriptView?.scrollView else { return }
        let edge = UIScrollEdgeElementContainerInteraction()
        edge.scrollView = scroll
        edge.edge = .top
        dots.addInteraction(edge)
    }

    /// Whether a sideways drag from `point` moves along the row: on the title
    /// bar and the dots, and on the floating bar, except while there is text
    /// to move the caret through.
    func takesSwipe(at point: CGPoint, in other: UIView) -> Bool {
        guard isViewLoaded, presentedViewController == nil else { return false }
        let point = view.convert(point, from: other)
        if point.y < view.safeAreaInsets.top { return true }
        guard !(field.isFirstResponder && field.hasText), !finding, !floatingBar.isHidden else { return false }
        return point.y > view.convert(floatingBar.bounds, from: floatingBar).minY - 6
    }

    /// Where the last row in view ends, down the page's screen.
    var contentEnd: CGFloat? {
        guard let scroll = transcriptView?.scrollView, let page = navigationController?.view ?? viewIfLoaded else { return nil }
        let words = scroll.convert(CGPoint(x: 0, y: scroll.contentSize.height), to: page).y + 12
        return floatingBar.isHidden ? words : min(words, page.convert(floatingBar.bounds, from: floatingBar).minY)
    }

    /// The keyboard goes to the message field.
    func takeFocus() {
        if composerRow.isHidden { becomeFirstResponder() } else { field.becomeFirstResponder() }
    }

    override var canBecomeFirstResponder: Bool { true }

    /// Opens Find with `query`, as from a search of the list.
    func find(_ query: String) {
        guard transcriptView != nil else {
            findOnOpen = query
            return
        }
        findField.text = query
        openFind(focus: false)
    }

    private func buildLayout() {
        // The keyboard guide reaches the screen's edge when the keyboard is
        // down, so the conversation runs under the home indicator.
        view.keyboardLayoutGuide.usesBottomSafeArea = false
        let aboveKeyboard = bottomStack.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor, constant: -8)
        aboveKeyboard.priority = .defaultHigh
        content.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(content)

        placeholder.font = .preferredFont(forTextStyle: .subheadline)
        placeholder.textColor = VisualTokens.metaLabel
        placeholder.numberOfLines = 0
        placeholder.textAlignment = .center
        placeholder.text = MuxviewL10n.string("agent_loading_log")
        placeholder.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(placeholder)

        mirror.isEditable = false
        mirror.backgroundColor = .clear
        mirror.font = UIFontMetrics(forTextStyle: .footnote)
            .scaledFont(for: .monospacedSystemFont(ofSize: 11, weight: .regular))
        mirror.textColor = .label
        mirror.isHidden = true
        mirror.accessibilityIdentifier = "agent-screen"

        let screenIcon = UIImageView(image: UIImage(systemName: "terminal"))
        screenIcon.tintColor = VisualTokens.metaLabel
        screenIcon.preferredSymbolConfiguration = UIImage.SymbolConfiguration(textStyle: .footnote)
        screenIcon.setContentHuggingPriority(.required, for: .horizontal)
        screenLabel.font = .preferredFont(forTextStyle: .footnote)
        screenLabel.adjustsFontForContentSizeCategory = true
        screenLabel.textColor = VisualTokens.metaLabel
        screenLabel.text = MuxviewL10n.string("agent_screen_label")
        screenLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        linkButton.configuration?.title = MuxviewL10n.string("agent_whole_conversation")
        linkButton.configuration?.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attributes in
            var attributes = attributes
            attributes.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .semibold))
            return attributes
        }
        linkButton.configuration?.baseForegroundColor = VisualTokens.accent
        linkButton.configuration?.contentInsets = NSDirectionalEdgeInsets(top: 6, leading: 8, bottom: 6, trailing: 0)
        linkButton.configuration?.imagePadding = 6
        linkButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        linkButton.addTarget(self, action: #selector(linkTapped), for: .touchUpInside)
        linkButton.accessibilityIdentifier = "agent-whole-conversation"
        linkButton.isHidden = true
        screenHeader.axis = .horizontal
        screenHeader.spacing = 6
        screenHeader.alignment = .center
        screenHeader.isLayoutMarginsRelativeArrangement = true
        screenHeader.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 4, leading: 8, bottom: 4, trailing: 8)
        for item in [screenIcon, screenLabel, UIView(), linkButton] {
            screenHeader.addArrangedSubview(item)
        }
        screenHeader.isHidden = true
        screenHeader.accessibilityIdentifier = "agent-screen-header"
        screenStack.axis = .vertical
        screenStack.translatesAutoresizingMaskIntoConstraints = false
        screenStack.addArrangedSubview(screenHeader)
        screenStack.addArrangedSubview(mirror)
        screenActivity.isHidden = true
        screenStack.addArrangedSubview(screenActivity)
        content.addSubview(screenStack)

        floatingBar.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(floatingBar)
        bottomStack.axis = .vertical
        bottomStack.spacing = 10
        bottomStack.translatesAutoresizingMaskIntoConstraints = false
        floatingBar.addSubview(bottomStack)
        buildScrollButtons()

        // The agent's own dialog, drawn as its terminal draws it.
        dialogCard.backgroundColor = UIColor(red: 0.11, green: 0.11, blue: 0.118, alpha: 1)
        // Concentric with the panel around it (26 pt, 10 pt in).
        dialogCard.layer.cornerRadius = 16
        dialogCard.layer.cornerCurve = .continuous
        dialogLabel.font = UIFontMetrics(forTextStyle: .footnote)
            .scaledFont(for: .monospacedSystemFont(ofSize: 12, weight: .regular))
        dialogLabel.textColor = UIColor(white: 0.93, alpha: 1)
        dialogLabel.numberOfLines = 0
        dialogLabel.accessibilityIdentifier = "agent-dialog"
        dialogLabel.translatesAutoresizingMaskIntoConstraints = false
        dialogScroll.translatesAutoresizingMaskIntoConstraints = false
        dialogScroll.indicatorStyle = .white
        dialogScroll.accessibilityIdentifier = "agent-dialog-scroll"
        dialogScroll.alwaysBounceVertical = false
        dialogScroll.panGestureRecognizer.addTarget(self, action: #selector(dialogScrolled(_:)))
        dialogCard.addSubview(dialogScroll)
        // The terminal's text, or the native card: one shows at a time.
        let dialogContent = UIStackView(arrangedSubviews: [dialogTextBox, nativeDialog])
        dialogContent.axis = .vertical
        dialogContent.translatesAutoresizingMaskIntoConstraints = false
        dialogScroll.addSubview(dialogContent)
        dialogTextBox.addSubview(dialogLabel)
        nativeDialog.isHidden = true
        nativeDialog.onChoice = { [weak self] choice in
            guard let self, let layout = self.dialogLayout else { return }
            self.send(keys: layout.keys(for: choice))
        }
        // As tall as the question, up to 40% of the screen. The label never
        // gives way: at the same priority as `fits` it was squeezed to the
        // card and cut off with "…", so a long dialog lost its question and
        // could not scroll.
        let fits = dialogScroll.heightAnchor.constraint(equalTo: dialogScroll.contentLayoutGuide.heightAnchor)
        fits.priority = .defaultHigh
        dialogLabel.setContentCompressionResistancePriority(.required, for: .vertical)
        NSLayoutConstraint.activate([
            dialogScroll.topAnchor.constraint(equalTo: dialogCard.topAnchor),
            dialogScroll.bottomAnchor.constraint(equalTo: dialogCard.bottomAnchor),
            dialogScroll.leadingAnchor.constraint(equalTo: dialogCard.leadingAnchor),
            dialogScroll.trailingAnchor.constraint(equalTo: dialogCard.trailingAnchor),
            fits,
            dialogContent.topAnchor.constraint(equalTo: dialogScroll.contentLayoutGuide.topAnchor),
            dialogContent.bottomAnchor.constraint(equalTo: dialogScroll.contentLayoutGuide.bottomAnchor),
            dialogContent.leadingAnchor.constraint(equalTo: dialogScroll.contentLayoutGuide.leadingAnchor),
            dialogContent.trailingAnchor.constraint(equalTo: dialogScroll.contentLayoutGuide.trailingAnchor),
            dialogContent.widthAnchor.constraint(equalTo: dialogScroll.frameLayoutGuide.widthAnchor),
            dialogLabel.topAnchor.constraint(equalTo: dialogTextBox.topAnchor, constant: 12),
            dialogLabel.bottomAnchor.constraint(equalTo: dialogTextBox.bottomAnchor, constant: -12),
            dialogLabel.leadingAnchor.constraint(equalTo: dialogTextBox.leadingAnchor, constant: 12),
            dialogLabel.trailingAnchor.constraint(equalTo: dialogTextBox.trailingAnchor, constant: -12),
        ])

        dialogNote.font = .preferredFont(forTextStyle: .footnote)
        dialogNote.textColor = VisualTokens.metaLabel
        dialogNote.numberOfLines = 0
        dialogNote.text = MuxviewL10n.format("agent_dialog_note", context.kind.speakerName)

        keysRow.axis = .vertical
        keysRow.spacing = 8

        // The question, its note and the keys float on one glass panel.
        questionStack.axis = .vertical
        questionStack.spacing = 8
        questionStack.translatesAutoresizingMaskIntoConstraints = false
        questionStack.isLayoutMarginsRelativeArrangement = true
        questionStack.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 10, leading: 10, bottom: 10, trailing: 10)
        dialogNote.adjustsFontForContentSizeCategory = true
        // The note sits 4 pt in from the card's text column.
        let noteRow = UIStackView(arrangedSubviews: [dialogNote])
        noteRow.isLayoutMarginsRelativeArrangement = true
        noteRow.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 0, leading: 6, bottom: 0, trailing: 6)
        for item in [dialogCard, noteRow, keysRow] {
            questionStack.addArrangedSubview(item)
        }
        questionPanel.contentView.addSubview(questionStack)
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: questionPanel.layer)
        NSLayoutConstraint.activate([
            questionStack.topAnchor.constraint(equalTo: questionPanel.contentView.topAnchor),
            questionStack.bottomAnchor.constraint(equalTo: questionPanel.contentView.bottomAnchor),
            questionStack.leadingAnchor.constraint(equalTo: questionPanel.contentView.leadingAnchor),
            questionStack.trailingAnchor.constraint(equalTo: questionPanel.contentView.trailingAnchor),
        ])

        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        // The glass shell around it is the field's look; the text view itself is bare.
        field.backgroundColor = .clear
        // One line is as tall as the shell; the send button keeps the trailing end.
        field.textContainerInset = UIEdgeInsets(top: 11, left: 12, bottom: 11, right: 4)
        field.isScrollEnabled = true
        field.delegate = self
        field.accessibilityIdentifier = "agent-message"
        fieldPlaceholder.text = MuxviewL10n.format("agent_message", context.kind.speakerName)
        fieldPlaceholder.font = .preferredFont(forTextStyle: .body)
        fieldPlaceholder.adjustsFontForContentSizeCategory = true
        fieldPlaceholder.textColor = .placeholderText
        fieldPlaceholder.translatesAutoresizingMaskIntoConstraints = false
        field.addSubview(fieldPlaceholder)
        NSLayoutConstraint.activate([
            // On the field's frame, not its scrolling content.
            // Where the text starts: the inset plus the text container's line padding.
            fieldPlaceholder.leadingAnchor.constraint(equalTo: field.frameLayoutGuide.leadingAnchor, constant: 17),
            fieldPlaceholder.trailingAnchor.constraint(lessThanOrEqualTo: field.frameLayoutGuide.trailingAnchor, constant: -8),
            fieldPlaceholder.topAnchor.constraint(equalTo: field.frameLayoutGuide.topAnchor, constant: 11),
        ])
        field.accessibilityLabel = fieldPlaceholder.text
        // One line until the field has its width and is measured.
        let font = field.font ?? .preferredFont(forTextStyle: .body)
        fieldHeight.constant = max(Self.shellHeight, ceil(font.lineHeight + field.textContainerInset.top + field.textContainerInset.bottom))
        fieldHeight.isActive = true
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) {
            (controller: AgentSessionViewController, _: UITraitCollection) in
            controller.view.setNeedsLayout()
        }

        sendButton.addTarget(self, action: #selector(sendTapped), for: .touchUpInside)
        sendButton.accessibilityIdentifier = "agent-send"
        sendButton.translatesAutoresizingMaskIntoConstraints = false
        // Inside the shell at its trailing end, level with the last line, as in Messages.
        field.translatesAutoresizingMaskIntoConstraints = false
        fieldShell.contentView.addSubview(field)
        fieldShell.contentView.addSubview(sendButton)
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: fieldShell.layer)
        NSLayoutConstraint.activate([
            field.topAnchor.constraint(equalTo: fieldShell.contentView.topAnchor),
            field.bottomAnchor.constraint(equalTo: fieldShell.contentView.bottomAnchor),
            field.leadingAnchor.constraint(equalTo: fieldShell.contentView.leadingAnchor),
            field.trailingAnchor.constraint(equalTo: sendButton.leadingAnchor),
            sendButton.trailingAnchor.constraint(equalTo: fieldShell.contentView.trailingAnchor, constant: -6),
            sendButton.bottomAnchor.constraint(equalTo: fieldShell.contentView.bottomAnchor, constant: -6),
            sendButton.widthAnchor.constraint(equalToConstant: 32),
            sendButton.heightAnchor.constraint(equalToConstant: 32),
        ])
        // The paperclip is a glass circle of its own beside the shell.
        attachments.onUploadingChange = { [weak self] in self?.updateBottom() }
        let attach = attachments.button
        var attachLook = Self.glassConfiguration()
        attachLook.image = attach.configuration?.image
        // As tall as the Find arrows in the same glass circles; the
        // paperclip's height makes it look larger at the same size.
        attachLook.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 16, weight: .medium)
        attachLook.baseForegroundColor = .label
        attachLook.cornerStyle = .capsule
        attachLook.contentInsets = .zero
        attach.configuration = attachLook
        attach.widthAnchor.constraint(equalToConstant: Self.shellHeight).isActive = true
        attach.heightAnchor.constraint(equalToConstant: Self.shellHeight).isActive = true
        composerRow.axis = .horizontal
        composerRow.spacing = 8
        composerRow.alignment = .bottom
        composerRow.addArrangedSubview(attach)
        composerRow.addArrangedSubview(fieldShell)
        field.completionKeys = { [weak self] in self?.completion.keyInputs ?? [] }
        field.onCompletionKey = { [weak self] in self?.completion.press($0) }
        completion.onTake = { [weak self] text, cursor, sends in self?.takeCompletion(text, cursor: cursor, sends: sends) }
        completion.onChange = { [weak self] in self?.showCompletion() }

        continueButton.configuration?.title = MuxviewL10n.string("agent_continue")
        continueButton.configuration?.cornerStyle = .capsule
        continueButton.configuration?.buttonSize = .large
        continueButton.configuration?.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attributes in
            var attributes = attributes
            attributes.font = UIFont.preferredFont(forTextStyle: .headline)
            return attributes
        }
        continueButton.addTarget(self, action: #selector(continueTapped), for: .touchUpInside)
        continueButton.accessibilityIdentifier = "agent-continue"
        continueNote.font = .preferredFont(forTextStyle: .footnote)
        continueNote.textColor = VisualTokens.metaLabel
        continueNote.numberOfLines = 0
        continueNote.textAlignment = .center
        updateContinueNote()

        continueNote.adjustsFontForContentSizeCategory = true
        buildFindRow()
        for item in [questionPanel, completion.view, composerRow, findRow, continueButton, continueNote] {
            bottomStack.addArrangedSubview(item)
        }

        NSLayoutConstraint.activate([
            // Edge to edge: the conversation scrolls under the floating title
            // bar and the floating controls, and down to the keyboard or the
            // screen's bottom edge.
            content.topAnchor.constraint(equalTo: view.topAnchor),
            content.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            content.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            content.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),

            placeholder.centerYAnchor.constraint(equalTo: content.centerYAnchor),
            placeholder.leadingAnchor.constraint(equalTo: content.layoutMarginsGuide.leadingAnchor, constant: 16),
            placeholder.trailingAnchor.constraint(equalTo: content.layoutMarginsGuide.trailingAnchor, constant: -16),

            screenStack.topAnchor.constraint(equalTo: content.safeAreaLayoutGuide.topAnchor),
            // Moved up past the floating controls; see `viewDidLayoutSubviews`.
            screenStackBottom,
            screenStack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 8),
            screenStack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -8),

            floatingBar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            floatingBar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            floatingBar.topAnchor.constraint(equalTo: bottomStack.topAnchor),
            floatingBar.bottomAnchor.constraint(equalTo: bottomStack.bottomAnchor),
            // Readable width: on iPad the composer and buttons do not span the
            // screen. On a phone they sit 12 pt in from its edges.
            bottomStack.leadingAnchor.constraint(equalTo: view.readableContentGuide.leadingAnchor, constant: -8),
            bottomStack.trailingAnchor.constraint(equalTo: view.readableContentGuide.trailingAnchor, constant: 8),
            // Just above the keyboard; without it, just above the home indicator.
            bottomStack.bottomAnchor.constraint(lessThanOrEqualTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -6),
            bottomStack.bottomAnchor.constraint(lessThanOrEqualTo: view.keyboardLayoutGuide.topAnchor, constant: -8),
            aboveKeyboard,
            // Once the card is in the view: a long question scrolls past 40% of the screen.
            dialogTerminalCap,
            jumpCapsule.trailingAnchor.constraint(equalTo: bottomStack.trailingAnchor),
            jumpCapsule.bottomAnchor.constraint(equalTo: floatingBar.topAnchor, constant: -10),
        ])
    }

    // MARK: - Jumps

    private func buildScrollButtons() {
        var look = UIButton.Configuration.plain()
        look.image = UIImage(systemName: "arrow.down")
        look.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 16, weight: .medium)
        look.baseForegroundColor = .label
        look.cornerStyle = .capsule
        look.contentInsets = .zero
        jumpButton.configuration = look
        let label = MuxviewL10n.string("agent_jump_to_latest")
        jumpButton.accessibilityLabel = label
        jumpButton.accessibilityIdentifier = "agent-jump-to-latest"
        jumpButton.showsLargeContentViewer = true
        jumpButton.largeContentTitle = label
        jumpButton.addInteraction(UILargeContentViewerInteraction())
        jumpButton.addTarget(self, action: #selector(jumpTapped), for: .touchUpInside)
        jumpButton.translatesAutoresizingMaskIntoConstraints = false
        jumpCapsule.translatesAutoresizingMaskIntoConstraints = false
        jumpCapsule.isHidden = true
        jumpCapsule.alpha = 0
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: jumpCapsule.layer)
        jumpCapsule.addSubview(jumpGlass)
        jumpGlass.contentView.addSubview(jumpButton)
        view.addSubview(jumpCapsule)
        NSLayoutConstraint.activate([
            jumpGlass.topAnchor.constraint(equalTo: jumpCapsule.topAnchor),
            jumpGlass.bottomAnchor.constraint(equalTo: jumpCapsule.bottomAnchor),
            jumpGlass.leadingAnchor.constraint(equalTo: jumpCapsule.leadingAnchor),
            jumpGlass.trailingAnchor.constraint(equalTo: jumpCapsule.trailingAnchor),
            jumpButton.topAnchor.constraint(equalTo: jumpGlass.contentView.topAnchor),
            jumpButton.bottomAnchor.constraint(equalTo: jumpGlass.contentView.bottomAnchor),
            jumpButton.leadingAnchor.constraint(equalTo: jumpGlass.contentView.leadingAnchor),
            jumpButton.trailingAnchor.constraint(equalTo: jumpGlass.contentView.trailingAnchor),
            jumpButton.widthAnchor.constraint(equalToConstant: Self.shellHeight),
            jumpButton.heightAnchor.constraint(equalToConstant: Self.shellHeight),
        ])
    }

    /// Whether the title bar holds the button to the person's previous
    /// message: once the conversation has rows, or more to read before them.
    private var offersMine: Bool {
        transcriptView != nil && (shownLog?.entries.isEmpty == false || hasEarlier)
    }

    /// Whether that button has somewhere to go from where the reader is.
    private var mineHasSomewhere: Bool {
        hasEarlier || transcriptView?.hasUserMessageAbove == true
    }

    /// Shows the jump to the end once the reader is a little way up, and
    /// enables the button to their message where it has somewhere to go.
    private func updateScrollButtons() {
        let jump = transcriptView?.showsJumpToEnd == true
        if jumpCapsule.isHidden == jump {
            UIView.animate(withDuration: 0.2, delay: 0, options: [.beginFromCurrentState, .allowUserInteraction]) {
                self.jumpCapsule.isHidden = !jump
                self.jumpCapsule.alpha = jump ? 1 : 0
            }
        }
        let enabled = mineHasSomewhere
        if mineItem.isEnabled != enabled { mineItem.isEnabled = enabled }
        if offersMine != (barMine != nil) || (barMine === mineSpinnerItem) != seekingMine { updateMenu() }
    }

    @objc private func jumpTapped() {
        // A later tap stands over a read still looking for their message.
        seekingMine = false
        transcriptView?.scrollToEnd(animated: true)
        updateScrollButtons()
    }

    /// Their nearest message above what shows comes to the top. With none in
    /// what was read, earlier stretches are read first, a few at most; then
    /// the top of what was read shows, where the conversation begins or the
    /// row that reads on says why it stopped.
    @objc private func mineTapped() {
        guard !seekingMine, let transcriptView else { return }
        if transcriptView.scrollToUserMessageAbove() { return }
        guard hasEarlier else { return }
        seekingMine = true
        updateScrollButtons()
        seekMine(reads: 1)
    }

    private func seekMine(reads: Int) {
        loadEarlier { [weak self] read in
            guard let self, self.seekingMine, let transcriptView = self.transcriptView else { return }
            if !transcriptView.scrollToUserMessageAbove() {
                if read, self.hasEarlier, reads < Self.mineReads {
                    self.seekMine(reads: reads + 1)
                    return
                }
                transcriptView.scrollToTop()
            }
            self.seekingMine = false
            self.updateScrollButtons()
        }
    }

    // MARK: - Find

    private func buildFindRow() {
        let icon = UIImageView(image: UIImage(systemName: "magnifyingglass"))
        icon.tintColor = .secondaryLabel
        icon.preferredSymbolConfiguration = UIImage.SymbolConfiguration(textStyle: .body)
        icon.setContentHuggingPriority(.required, for: .horizontal)
        findField.placeholder = MuxviewL10n.string("agent_find_placeholder")
        findField.font = .preferredFont(forTextStyle: .body)
        findField.adjustsFontForContentSizeCategory = true
        findField.returnKeyType = .search
        findField.autocorrectionType = .no
        findField.autocapitalizationType = .none
        findField.clearButtonMode = .whileEditing
        findField.accessibilityIdentifier = "agent-find-field"
        findField.addTarget(self, action: #selector(findChanged), for: .editingChanged)
        findField.addTarget(self, action: #selector(findReturn), for: .editingDidEndOnExit)
        findCount.font = .preferredFont(forTextStyle: .footnote)
        findCount.adjustsFontForContentSizeCategory = true
        findCount.textColor = .secondaryLabel
        findCount.setContentHuggingPriority(.required, for: .horizontal)
        findCount.setContentCompressionResistancePriority(.required, for: .horizontal)
        findCount.accessibilityIdentifier = "agent-find-count"
        let inner = UIStackView(arrangedSubviews: [icon, findField, findCount])
        inner.axis = .horizontal
        inner.spacing = 8
        inner.alignment = .center
        inner.translatesAutoresizingMaskIntoConstraints = false
        findShell.contentView.addSubview(inner)
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: findShell.layer)
        NSLayoutConstraint.activate([
            inner.leadingAnchor.constraint(equalTo: findShell.contentView.leadingAnchor, constant: 14),
            inner.trailingAnchor.constraint(equalTo: findShell.contentView.trailingAnchor, constant: -14),
            inner.topAnchor.constraint(equalTo: findShell.contentView.topAnchor),
            inner.bottomAnchor.constraint(equalTo: findShell.contentView.bottomAnchor),
            findShell.heightAnchor.constraint(equalToConstant: Self.shellHeight),
        ])
        // Older matches are up the conversation, newer ones down.
        for (button, symbol, label, delta) in [
            (findPrevious, "chevron.up", "agent_find_previous", -1),
            (findNext, "chevron.down", "agent_find_next", 1),
        ] {
            var look = Self.glassConfiguration()
            look.image = UIImage(systemName: symbol)
            look.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 16, weight: .semibold)
            look.baseForegroundColor = .label
            look.cornerStyle = .capsule
            look.contentInsets = .zero
            button.configuration = look
            button.accessibilityLabel = MuxviewL10n.string(label)
            button.accessibilityIdentifier = delta < 0 ? "agent-find-previous" : "agent-find-next"
            button.addAction(UIAction { [weak self] _ in self?.stepFind(delta) }, for: .touchUpInside)
            button.widthAnchor.constraint(equalToConstant: Self.shellHeight).isActive = true
            button.heightAnchor.constraint(equalToConstant: Self.shellHeight).isActive = true
        }
        var done = Self.glassConfiguration()
        done.title = MuxviewL10n.string("agent_done")
        done.cornerStyle = .capsule
        done.baseForegroundColor = .label
        let doneButton = UIButton(configuration: done, primaryAction: UIAction { [weak self] _ in self?.endFind() })
        doneButton.accessibilityIdentifier = "agent-find-done"
        doneButton.heightAnchor.constraint(equalToConstant: Self.shellHeight).isActive = true
        doneButton.setContentHuggingPriority(.required, for: .horizontal)
        // A long query shortens the field, never the buttons.
        doneButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        findShell.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        findField.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        findRow.axis = .horizontal
        findRow.spacing = 8
        findRow.alignment = .center
        for item in [findShell, findPrevious, findNext, doneButton] { findRow.addArrangedSubview(item) }
        findRow.isHidden = true
        findRow.accessibilityIdentifier = "agent-find-bar"
        updateFindCount()
    }

    override var keyCommands: [UIKeyCommand]? {
        guard transcriptView != nil else { return nil }
        let find = UIKeyCommand(
            title: MuxviewL10n.string("agent_find"), action: #selector(startFind), input: "f", modifierFlags: .command
        )
        guard finding else { return [find] }
        return [
            find,
            UIKeyCommand(input: "g", modifierFlags: .command, action: #selector(findNextKey)),
            UIKeyCommand(input: "g", modifierFlags: [.command, .shift], action: #selector(findPreviousKey)),
            UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(endFind)),
        ]
    }

    @objc private func startFind() {
        openFind(focus: true)
    }

    private func openFind(focus: Bool) {
        guard transcriptView != nil else { return }
        if !finding {
            finding = true
            if field.isFirstResponder { field.resignFirstResponder() }
            updateBottom()
        }
        if focus {
            findField.becomeFirstResponder()
            findField.selectAll(nil)
        }
        if !(findField.text ?? "").isEmpty { runFind() }
    }

    @objc private func endFind() {
        guard finding else { return }
        finding = false
        findDebounce?.invalidate()
        findField.resignFirstResponder()
        transcriptView?.endFind()
        updateBottom()
    }

    @objc private func findChanged() {
        findDebounce?.invalidate()
        // A long session is searched once the typing pauses.
        findDebounce = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: false) { [weak self] _ in
            Task { @MainActor in self?.runFind() }
        }
    }

    /// Return goes on up the conversation, to older matches.
    @objc private func findReturn() {
        findDebounce?.invalidate()
        if transcriptView?.findPosition == nil { runFind() } else { stepFind(-1) }
        findField.becomeFirstResponder()
    }

    @objc private func findNextKey() { stepFind(1) }
    @objc private func findPreviousKey() { stepFind(-1) }

    private func runFind() {
        let count = transcriptView?.find(findField.text ?? "") ?? 0
        updateFindCount()
        let query = (findField.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        // Only the log's end was read: the match may be further back.
        if count == 0, !query.isEmpty, hasEarlier { findEarlier(stepping: false) }
    }

    private func stepFind(_ delta: Int) {
        // Up from the oldest match read so far: read further back first.
        if delta < 0, transcriptView?.findPosition?.index == 1, hasEarlier {
            findEarlier(stepping: true)
            return
        }
        transcriptView?.findStep(delta)
        updateFindCount()
    }

    /// Reads earlier stretches of the log until one holds a match, then
    /// shows it: the newest of them for a new search, the one before the
    /// current match when `stepping` up.
    private func findEarlier(stepping: Bool) {
        guard !findingEarlier else { return }
        findingEarlier = true
        findCount.text = MuxviewL10n.string("agent_find_earlier")
        findCount.isHidden = false
        let before = transcriptView?.findMatchCount ?? 0
        let query = findField.text ?? ""
        loadEarlier(matching: query) { [weak self] read in
            guard let self else { return }
            self.findingEarlier = false
            // Closed, or another search typed meanwhile.
            guard self.finding, (self.findField.text ?? "") == query else { return }
            let count = self.transcriptView?.findMatchCount ?? 0
            if count > before {
                if stepping {
                    self.transcriptView?.findStep(-1)
                    self.updateFindCount()
                } else {
                    self.runFind()
                }
            } else if read, self.hasEarlier {
                self.findEarlier(stepping: stepping)
            } else if stepping {
                // The log begins here: round to the newest match, as Find does.
                self.transcriptView?.findStep(-1)
                self.updateFindCount()
            } else {
                self.updateFindCount()
            }
        }
    }

    private func updateFindCount() {
        let query = (findField.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if let position = transcriptView?.findPosition {
            findCount.text = MuxviewL10n.format("agent_find_count", position.index, position.count)
        } else {
            findCount.text = query.isEmpty ? nil : MuxviewL10n.string("agent_find_none")
        }
        findCount.isHidden = findCount.text == nil
        let canStep = (transcriptView?.findPosition?.count ?? 0) > 1
        // Up from the oldest match goes on into what is not read yet.
        findPrevious.isEnabled = canStep || (transcriptView?.findPosition != nil && hasEarlier)
        findNext.isEnabled = canStep
    }

    // MARK: - State on screen

    private func updateTitle() {
        title = session?.displayTitle ?? agent?.sessionTitle ?? context.kind.displayName
        updateSubtitle()
        tellPage()
    }

    /// What the session runs: its model as the agent names it, the effort,
    /// Claude Code's Ultracode beside it, Codex's Plan mode before its
    /// permissions (the line is cut at its end), the mode.
    private func updateSubtitle() {
        let parts = [
            runs?.model,
            runs?.effort.map { MuxviewL10n.format("agent_effort_value", AgentSettingsCopy.effortTitle($0)) },
            runs?.ultracode == true ? MuxviewL10n.string("agent_ultracode") : nil,
            runs?.plan == true ? MuxviewL10n.string("agent_mode_plan") : nil,
            runs?.mode.map(AgentSettingsCopy.modeTitle),
        ].compactMap { $0 }
        let subtitle = parts.isEmpty ? nil : parts.joined(separator: " · ")
        if agent != nil {
            runningTitle.show(title: title ?? "", subtitle: subtitle)
            if navigationItem.titleView !== runningTitle { navigationItem.titleView = runningTitle }
            if #available(iOS 26.0, *) { navigationItem.subtitle = nil }
        } else if #available(iOS 26.0, *) {
            navigationItem.titleView = nil
            navigationItem.subtitle = subtitle
        } else {
            navigationItem.titleView = subtitle.map { subtitle in
                let view = AgentTitleView()
                view.show(title: title ?? "", subtitle: subtitle)
                return view
            }
        }
    }

    /// The title while the agent runs: a tap on it shows what its terminal
    /// shows around the input box (a status line, the footer, notices). One
    /// view, changed in place: a new one for each change took a tap under
    /// way with it, and the place its open menu points at.
    private lazy var runningTitle: AgentTitleView = {
        let view = AgentTitleView(opens: true)
        view.onTap = { [weak self, weak view] in
            guard let self, let view else { return }
            self.showTerminalStatus(from: view)
        }
        return view
    }()

    /// Opens over the title what the agent's terminal shows around its input
    /// box, or its last lines while a dialog or a menu hides the box.
    private func showTerminalStatus(from view: UIView) {
        guard presentedViewController == nil, let remote = context.remote, let opened = agent else { return }
        let kind = context.kind
        let status = AgentTerminalStatusViewController { [weak self] in
            // One that ended meanwhile is asked too: its answer says so.
            let agent = self?.agent ?? opened
            return try await BlockingWork.run(priority: .userInitiated) {
                AgentScreens.statusLines(kind: kind, screen: try remote.screen(agent))
            }
        }
        status.modalPresentationStyle = .popover
        if let popover = status.popoverPresentationController {
            popover.sourceView = view
            popover.sourceRect = view.bounds
            popover.permittedArrowDirections = .up
            popover.delegate = status
        }
        present(status, animated: true)
    }

    /// Whether the menu was last built with the start options, which show
    /// while Continue does. The menu is rebuilt only when that changes, not
    /// on every poll, so an open menu stays open.
    private var menuOffersStart = false

    /// The ⋯ button, made once. Its menu is built each time it opens, so a
    /// poll that changes the agent's state does not close a menu that is open
    /// (a new button in the bar did).
    private lazy var moreItem: UIBarButtonItem = {
        let item = UIBarButtonItem(image: AgentBarIcons.more, menu: UIMenu(children: [
            UIDeferredMenuElement.uncached { [weak self] completion in completion(self?.menuActions() ?? []) },
        ]))
        item.accessibilityIdentifier = "agent-session-more"
        return item
    }()

    /// The switch's spinner, in the button that started it.
    private lazy var switchingItem: UIBarButtonItem = {
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.hidesWhenStopped = false
        spinner.startAnimating()
        spinner.accessibilityLabel = MuxviewL10n.string("agent_switching")
        spinner.accessibilityIdentifier = "agent-switching"
        return UIBarButtonItem(customView: spinner)
    }()

    /// Stands in for the button to the person's previous message while a tap
    /// on it reads further back.
    private lazy var mineSpinnerItem: UIBarButtonItem = {
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.hidesWhenStopped = false
        spinner.startAnimating()
        spinner.accessibilityLabel = MuxviewL10n.string("agent_jump_to_your_message")
        spinner.accessibilityIdentifier = "agent-seeking-your-message"
        return UIBarButtonItem(customView: spinner)
    }()

    /// What the title bar shows for that button now: it, its spinner, or nothing.
    private var barMine: UIBarButtonItem? {
        navigationItem.rightBarButtonItems?.first { $0 === mineItem || $0 === mineSpinnerItem }
    }

    /// Shows the ⋯ button, or the spinner while a switch runs, and beside it
    /// the button to the person's previous message; nothing when there is
    /// nothing to offer. The items are set only when they change, so an open
    /// menu stays open.
    private func updateMenu() {
        menuOffersStart = offersStartOptions
        let offers = agent != nil || session != nil || transcriptView != nil || menuOffersStart
        var items: [UIBarButtonItem] = []
        if offers { items.append(switching ? switchingItem : moreItem) }
        // The first item is the trailing one: the button sits before More.
        if offersMine {
            mineItem.isEnabled = mineHasSomewhere
            items.append(seekingMine ? mineSpinnerItem : mineItem)
        }
        let shown = navigationItem.rightBarButtonItems ?? []
        if shown.count != items.count || zip(shown, items).contains(where: { $0 !== $1 }) {
            navigationItem.rightBarButtonItems = items
        }
    }

    /// The ⋯ menu as things are now.
    private func menuActions() -> [UIMenuElement] {
        var actions: [UIMenuElement] = []
        // Rex has no command that shows its terminal elsewhere.
        if agent?.canOpenTerminal == true, context.canOpenTerminal {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_open_its_terminal"),
                image: UIImage(systemName: "terminal")
            ) { [weak self] _ in self?.openItsTerminal() })
        }
        if let session, context.canShowFiles {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_show_log"),
                image: UIImage(systemName: "doc.text.magnifyingglass")
            ) { [weak self] _ in self?.context.showInFiles(path: session.path) })
        }
        if transcriptView != nil {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_find"),
                image: UIImage(systemName: "magnifyingglass")
            ) { [weak self] _ in self?.startFind() })
        }
        if let cwd = session?.cwd ?? agent?.cwd, context.canShowFiles {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_show_in_files"),
                subtitle: AgentDisplay.path(cwd),
                image: UIImage(systemName: "folder")
            ) { [weak self] _ in self?.context.showInFiles(path: cwd) })
        }
        if menuOffersStart {
            // How Continue starts the agent: kept for the server, shared with New Session.
            let options = context.startOptions
            let kind = context.kind
            let permissions = AgentStartMenus.permissions(options, kind: kind, image: UIImage(systemName: "hand.raised")) { [weak self] mode in
                self?.changeStartOptions { $0.mode = mode }
            }
            let model = AgentStartMenus.model(options, context: context, image: UIImage(systemName: "cpu")) { [weak self] model in
                self?.changeStartOptions { $0.model = model }
            }
            let effort = AgentStartMenus.effort(options, context: context, image: UIImage(systemName: "gauge.with.dots.needle.67percent")) { [weak self] level in
                self?.changeStartOptions { $0.effort = level }
            }
            // Codex's and Grok Build's models come from the list each keeps; without one, its settings decide.
            var start: [UIMenuElement] = AgentStartOptions.models(for: kind, codex: context.codexModels).isEmpty
                ? [permissions, effort] : [permissions, model, effort]
            if kind == .claude {
                start.append(AgentStartMenus.ultracode(options) { [weak self] on in
                    self?.changeStartOptions { $0.ultracode = on }
                })
            }
            actions.append(UIMenu(options: .displayInline, children: start).showingDetailsWhole())
        } else if let agent {
            actions.append(liveControls(for: agent))
        }
        return actions
    }

    // MARK: - This session's mode, model, effort and Ultracode

    /// Permissions, Model and Effort of the running session, with Claude
    /// Code's Ultracode under Effort, and Codex's Plan mode. What it runs is
    /// read off its screen as the menu opens: the desk may have switched it
    /// since the last look.
    private func liveControls(for agent: HerdrAgent) -> UIMenuElement {
        UIDeferredMenuElement.uncached { [weak self] completion in
            guard let self, let conversation = self.conversation else { return completion([]) }
            Task { [weak self] in
                let read = try? await BlockingWork.run(priority: .userInitiated) { try conversation.readScreen(of: agent) }
                guard let self else { return completion([]) }
                if let read { self.note(read) }
                let now = self.agent ?? agent
                switch self.context.kind {
                case .claude: completion([self.liveMenu(for: now)])
                case .codex: completion([self.codexLiveMenu(for: now)])
                case .grok, .agy: completion([self.agentLiveMenu(for: now)])
                }
            }
        }
    }

    private func note(_ now: AgentConversation.Runs) {
        guard now != runs else { return }
        runs = now
        updateSubtitle()
    }

    /// What the agent still runs in the background, as its screen last showed
    /// it: a row each.
    private var backgroundRows: [TranscriptBackgroundView.Row]? {
        switch background {
        case nil: return nil
        case .codex(let shells, let commands)?:
            // Codex's line over its box: "1 background terminal running". Its
            // `/ps` names them; sent from here, its list is read off the screen.
            let count = MuxviewL10n.format("agent_background_shells", shells)
            guard let commands else { return [.text(count), .text(MuxviewL10n.string("agent_codex_background_hint"))] }
            return [.text(count + " · " + commands.joined(separator: ", "))]
        case .claude(let agents, let moreAgents, let workflows, let shells, let titles)?:
            var rows = agents.map { agent in
                TranscriptBackgroundView.Row.text(
                    [agent.name, agent.activity, agent.stats].filter { !$0.isEmpty }.joined(separator: " · ")
                )
            }
            // Claude Code's list shows a few of them and counts the rest.
            if moreAgents > 0 { rows.append(.text(MuxviewL10n.format("agent_background_more_agents", moreAgents))) }
            rows += workflows.map(TranscriptBackgroundView.Row.workflow)
            if shells > 0 {
                let count = MuxviewL10n.format("agent_background_shells", shells)
                rows.append(.text(titles.isEmpty ? count : count + " · " + titles.joined(separator: ", ")))
            }
            return rows
        }
    }

    private func liveMenu(for agent: HerdrAgent) -> UIMenu {
        // Claude Code opens its pickers during a turn too, and the turn goes
        // on; only at a question is there no box to open them from.
        let asks = agent.status == .blocked
        let later = MuxviewL10n.string("agent_switch_after_answer")
        let mode = runs?.mode
        let permissions = UIMenu(
            title: MuxviewL10n.string("agent_permissions"),
            image: UIImage(systemName: "hand.raised"),
            children: AgentStartOptions.modes.map { option in
                UIAction(
                    title: AgentSettingsCopy.modeTitle(option),
                    subtitle: asks ? later : AgentSettingsCopy.modeDetail(option),
                    attributes: asks ? .disabled : [],
                    state: option == mode ? .on : .off
                ) { [weak self] _ in self?.switchMode(to: option) }
            }
        ).showingDetailsWhole()
        permissions.subtitle = mode.map(AgentSettingsCopy.modeTitle)
        let modelNow = runs?.alias
        let model = UIMenu(
            title: MuxviewL10n.string("agent_model"),
            image: UIImage(systemName: "cpu"),
            children: AgentStartOptions.liveModels.map { option in
                UIAction(
                    title: AgentSettingsCopy.modelTitle(option),
                    subtitle: asks ? later : nil,
                    attributes: asks ? .disabled : [],
                    state: option == modelNow ? .on : .off
                ) { [weak self] _ in self?.switchModel(to: option) }
            }
        )
        model.subtitle = runs?.model
        let effortNow = runs?.effort
        let levels = AgentStartOptions.efforts.map { option in
            UIAction(
                title: AgentSettingsCopy.effortTitle(option),
                subtitle: asks ? later : nil,
                attributes: asks ? .disabled : [],
                state: option == effortNow ? .on : .off
            ) { [weak self] _ in self?.switchEffort(to: option) }
        }
        // A switch of its own beside the levels, as in Claude Code's
        // `/effort`: it holds at any of them.
        let ultracodeNow = runs?.ultracode ?? false
        let ultracode = UIAction(
            title: MuxviewL10n.string("agent_ultracode"),
            subtitle: asks ? later : MuxviewL10n.string("agent_ultracode_detail"),
            attributes: asks ? .disabled : [],
            state: ultracodeNow ? .on : .off
        ) { [weak self] _ in self?.switchUltracode(on: !ultracodeNow) }
        let effort = UIMenu(
            title: MuxviewL10n.string("agent_effort"),
            image: UIImage(systemName: "gauge.with.dots.needle.67percent"),
            children: levels + [UIMenu(options: .displayInline, children: [ultracode]).showingDetailsWhole()]
        )
        let now = [effortNow.map(AgentSettingsCopy.effortTitle), ultracodeNow ? MuxviewL10n.string("agent_ultracode") : nil]
            .compactMap { $0 }
        effort.subtitle = now.isEmpty ? nil : now.joined(separator: " · ")
        return UIMenu(options: .displayInline, children: [permissions, model, effort])
    }

    // MARK: - A running Codex: its own pickers

    private func codexLiveMenu(for agent: HerdrAgent) -> UIMenu {
        let idle = agent.status.acceptsPrompt
        let blocked = agent.status == .blocked
        let waiting = MuxviewL10n.string("agent_codex_switch_idle_only")
        let preset = runs?.mode
        let permissions = UIMenu(
            title: MuxviewL10n.string("agent_permissions"),
            image: UIImage(systemName: "hand.raised"),
            children: AgentStartOptions.codexModes.map { option in
                UIAction(
                    title: AgentSettingsCopy.modeTitle(option),
                    subtitle: idle ? AgentSettingsCopy.modeDetail(option) : waiting,
                    attributes: idle ? [] : .disabled,
                    state: option == preset ? .on : .off
                ) { [weak self] _ in self?.switchCodexPermissions(to: option) }
            }
        ).showingDetailsWhole()
        permissions.subtitle = preset.map(AgentSettingsCopy.modeTitle)
        let now = [runs?.model, runs?.effort.map(AgentSettingsCopy.effortTitle)].compactMap { $0 }.joined(separator: " · ")
        let modelEffort = UIAction(
            title: MuxviewL10n.string("agent_codex_model_effort"),
            subtitle: idle ? (now.isEmpty ? nil : now) : waiting,
            image: UIImage(systemName: "cpu"),
            attributes: idle ? [] : .disabled
        ) { [weak self] _ in self?.openCodexModelPicker() }
        let planOn = runs?.plan ?? false
        let plan = UIAction(
            title: MuxviewL10n.string("agent_mode_plan"),
            image: UIImage(systemName: "list.bullet.clipboard"),
            attributes: blocked ? .disabled : [],
            state: planOn ? .on : .off
        ) { [weak self] _ in self?.setCodexPlan(!planOn) }
        return UIMenu(options: .displayInline, children: [permissions, modelEffort, plan])
    }

    /// Picks `preset` in Codex's `/permissions`, as at the desk. Full Access
    /// asks first; that question shows in Codex's words.
    private func switchCodexPermissions(to preset: String) {
        guard let label = AgentStartOptions.codexPresetLabel(preset) else { return }
        drive(choice: label, { remote, agent -> (title: String, step: CodexPickStep) in
            let picker = try remote.openCodexPicker(agent, command: "/permissions")
            guard let row = picker.index(of: label) else {
                try? remote.closeCodexPicker(agent)
                throw HerdrError(code: AgentRemote.choiceMissing, message: MuxviewL10n.format("agent_codex_switch_no_choice", label))
            }
            if picker.rows[row].isCurrent {
                try remote.closeCodexPicker(agent)
                return (picker.title, .done)
            }
            return (picker.title, try remote.pickCodexRow(agent, in: picker, row: row))
        }) { [weak self] picked in
            self?.followCodex(picked.step, shown: [picked.title])
        }
    }

    /// Codex's `/model`: its steps (the models, a model's reasoning levels,
    /// "More reasoning…") show one after another in Codex's words.
    private func openCodexModelPicker() {
        drive({ remote, agent in try remote.openCodexPicker(agent, command: "/model") }) { [weak self] picker in
            self?.presentCodexStep(picker, shown: [picker.title])
        }
    }

    /// Goes on from a pick: another step of Codex's shows as a sheet. One
    /// that comes back to one shown before (Cancel in the Full Access
    /// question) is closed, and nothing changes, as at the desk.
    private func followCodex(_ step: CodexPickStep, shown: [String]) {
        guard case .picker(let picker) = step else { return }
        if shown.contains(picker.title) {
            closeCodexPicker()
        } else {
            presentCodexStep(picker, shown: shown + [picker.title])
        }
    }

    /// One step of a Codex picker as a sheet: its title and rows in Codex's
    /// words, marks and all. Cancel closes the picker in Codex too.
    private func presentCodexStep(_ picker: CodexScreens.Picker, shown: [String]) {
        let sheet = UIAlertController(title: nil, message: picker.title, preferredStyle: .actionSheet)
        for (index, row) in picker.rows.enumerated() {
            let marks = [row.isCurrent ? "(current)" : nil, row.isDefault ? "(default)" : nil].compactMap { $0 }
            let title = ([row.label] + marks).joined(separator: " ")
            sheet.addAction(UIAlertAction(title: title, style: .default) { [weak self] _ in
                self?.pickCodex(row: index, in: picker, shown: shown)
            })
        }
        // Tapping outside a pad's popover takes this one too.
        sheet.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel) { [weak self] _ in
            self?.closeCodexPicker()
        })
        sheet.view.accessibilityIdentifier = "agent-codex-step"
        if let popover = sheet.popoverPresentationController {
            popover.sourceView = view
            popover.sourceRect = CGRect(x: view.bounds.maxX - 40, y: view.safeAreaInsets.top, width: 1, height: 1)
            popover.permittedArrowDirections = .up
        }
        pickerOpen = true
        bringUp(sheet, hidden: { [weak self] in self?.closeCodexPicker() })
    }

    private func pickCodex(row: Int, in picker: CodexScreens.Picker, shown: [String]) {
        let label = picker.rows.indices.contains(row) ? picker.rows[row].label : nil
        drive(choice: label, goesOn: true, { remote, agent in try remote.pickCodexRow(agent, in: picker, row: row) }) { [weak self] step in
            self?.followCodex(step, shown: shown)
        }
    }

    /// Esc in Codex until its box is back.
    private func closeCodexPicker() {
        drive(goesOn: true, { remote, agent in try? remote.closeCodexPicker(agent) })
    }

    /// Shift+Tab, as at the desk: Codex cycles Default and Plan.
    private func setCodexPlan(_ on: Bool) {
        drive({ remote, agent in try remote.setCodexPlan(agent, on: on) })
    }

    // MARK: - A running Grok Build or Antigravity CLI: its own keys and pickers

    private func agentLiveMenu(for agent: HerdrAgent) -> UIMenu {
        let kind = context.kind
        let idle = agent.status.acceptsPrompt
        // Grok Build's box, and its mode on it, stay while it works; the
        // Antigravity CLI's footer then shows its progress instead.
        let modeOpen = kind == .grok ? agent.status != .blocked : idle
        let waiting = MuxviewL10n.format("agent_live_switch_idle_only", kind.displayName)
        let mode = runs?.mode
        let permissions = UIMenu(
            title: MuxviewL10n.string("agent_permissions"),
            image: UIImage(systemName: "hand.raised"),
            children: kind.liveModes.map { option in
                UIAction(
                    title: AgentSettingsCopy.modeTitle(option),
                    subtitle: modeOpen ? AgentSettingsCopy.modeDetail(option, kind: kind) : waiting,
                    attributes: modeOpen ? [] : .disabled,
                    state: option == mode ? .on : .off
                ) { [weak self] _ in self?.switchLiveMode(to: option) }
            }
        ).showingDetailsWhole()
        permissions.subtitle = mode.map(AgentSettingsCopy.modeTitle)
        let effortNow = runs?.effort.map(AgentSettingsCopy.effortTitle)
        let now = [runs?.model, effortNow].compactMap { $0 }.joined(separator: " · ")
        let model = UIAction(
            title: MuxviewL10n.string("agent_codex_model_effort"),
            subtitle: idle ? (now.isEmpty ? nil : now) : waiting,
            image: UIImage(systemName: "cpu"),
            attributes: idle ? [] : .disabled
        ) { [weak self] _ in self?.openLivePicker(.model) }
        let effort = UIAction(
            title: MuxviewL10n.string("agent_effort"),
            subtitle: idle ? effortNow : waiting,
            image: UIImage(systemName: "gauge.with.dots.needle.67percent"),
            attributes: idle ? [] : .disabled
        ) { [weak self] _ in self?.openLivePicker(.effort) }
        return UIMenu(options: .displayInline, children: [permissions, model, effort])
    }

    /// Runs `go` once the person agreed that the agent saves the switch in
    /// `file`, as it does when switched at the desk. Asked once a screen
    /// and file; nothing to ask without a file.
    private func confirmSaves(in file: String?, with keys: String, _ go: @escaping () -> Void) {
        let kind = context.kind
        guard let file, !liveSavesAgreed.contains(file) else { return go() }
        let alert = UIAlertController(
            title: MuxviewL10n.format("agent_switch_saves_title", kind.displayName),
            message: MuxviewL10n.format("agent_switch_saves_message", kind.displayName, file, context.hostName, keys),
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_switch_saves_continue"), style: .default) { [weak self] _ in
            self?.liveSavesAgreed.insert(file)
            go()
        })
        alert.view.accessibilityIdentifier = "agent-switch-saves"
        guard presentedViewController == nil, view.window != nil else { return }
        present(alert, animated: true)
    }

    /// Shift+Tab until the screen shows `mode`, as at the desk.
    private func switchLiveMode(to mode: String) {
        guard agent != nil else { return }
        confirmSaves(in: context.kind.liveModeSaves(from: runs?.mode, to: mode), with: "Shift+Tab") { [weak self] in
            self?.drive(choice: AgentSettingsCopy.modeTitle(mode), { remote, agent in try remote.setLiveMode(agent, to: mode) })
        }
    }

    /// The agent's `/model` or `/effort`: its steps show one after another
    /// in its words, picked as at the desk.
    private func openLivePicker(_ choice: AgentLiveChoice) {
        guard agent != nil else { return }
        confirmSaves(in: context.kind.liveSwitchSaves(.model), with: choice == .effort ? "/effort" : "/model") { [weak self] in
            self?.drive({ remote, agent in try remote.openLivePicker(agent, for: choice) }) { [weak self] step in
                self?.presentLiveStep(step)
            }
        }
    }

    /// One step of the agent's picker as a sheet: its rows in its words,
    /// its mark on the current one. Cancel closes the picker there too.
    private func presentLiveStep(_ step: AgentLiveStep) {
        let title: String
        switch step.choice {
        case .model: title = MuxviewL10n.string("agent_model")
        case .window: title = MuxviewL10n.string("agent_context_window")
        case .effort: title = MuxviewL10n.string("agent_effort")
        }
        let sheet = UIAlertController(title: nil, message: title, preferredStyle: .actionSheet)
        for (index, row) in step.rows.enumerated() {
            let label = index == step.current ? row + " " + step.mark : row
            sheet.addAction(UIAlertAction(title: label, style: .default) { [weak self] _ in
                self?.pickLive(row: index, in: step)
            })
        }
        // Tapping outside a pad's popover takes this one too.
        sheet.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel) { [weak self] _ in
            self?.closeLivePicker()
        })
        sheet.view.accessibilityIdentifier = "agent-live-step"
        if let popover = sheet.popoverPresentationController {
            popover.sourceView = view
            popover.sourceRect = CGRect(x: view.bounds.maxX - 40, y: view.safeAreaInsets.top, width: 1, height: 1)
            popover.permittedArrowDirections = .up
        }
        pickerOpen = true
        bringUp(sheet, hidden: { [weak self] in self?.closeLivePicker() })
    }

    private func pickLive(row: Int, in step: AgentLiveStep) {
        let label = step.rows.indices.contains(row) ? step.rows[row] : nil
        drive(choice: label, goesOn: true, { remote, agent in try remote.pickLiveRow(agent, in: step, row: row) }) { [weak self] outcome in
            if case .step(let next) = outcome { self?.presentLiveStep(next) }
        }
    }

    /// Esc until the agent's box is back, with Grok Build's command taken
    /// out of it.
    private func closeLivePicker() {
        drive(goesOn: true, { remote, agent in try? remote.closeLivePicker(agent) })
    }

    // MARK: - Switching

    /// Runs a step of a switch on the agent, with its own keys and pickers,
    /// as at the desk; `choice` names the pick in the words for a failure.
    /// The spinner goes once a look has read what the session runs now. While
    /// one of the agent's pickers, left open by `next`, waits for a pick here,
    /// looks leave its screen alone: a picker is not a question to show.
    /// A pick made while a message is on its way waits for that; a step that
    /// `goesOn` from a pick, such as closing that picker, goes ahead.
    private func drive<T: Sendable>(
        choice: String? = nil, goesOn: Bool = false,
        _ step: @escaping @Sendable (AgentRemote, HerdrAgent) throws -> T,
        next: @escaping (T) -> Void = { _ in }
    ) {
        guard let agent, let remote = context.remote else { return }
        if busy, !goesOn {
            switching = true
            updateMenu()
            Task { [weak self] in
                while self?.busy == true { try? await Task.sleep(nanoseconds: 50_000_000) }
                guard let self else { return }
                self.switching = false
                self.updateMenu()
                self.drive(choice: choice, step, next: next)
            }
            return
        }
        switchTurn += 1
        let turn = switchTurn
        pickerOpen = false
        switching = true
        busy = true
        conversation?.setSwitching(true)
        updateMenu()
        updateBottom()
        Task { [weak self] in
            let result: Result<T, Error>
            do {
                result = .success(try await BlockingWork.run(priority: .userInitiated) { try step(remote, agent) })
            } catch {
                result = .failure(error)
            }
            guard let self else { return }
            self.busy = false
            self.updateBottom()
            switch result {
            case .success(let given): next(given)
            case .failure(let error): self.report(self.switchFailure(error, choice: choice))
            }
            // `next` went on with another step.
            guard turn == self.switchTurn else { return }
            let settle = { [weak self] in
                guard let self, turn == self.switchTurn else { return }
                self.switching = false
                self.updateMenu()
            }
            if self.pickerOpen { return settle() }
            self.conversation?.setSwitching(false)
            self.poll(then: settle)
        }
    }

    /// Shift+Tab until Claude Code's footer shows `mode`, as at the desk.
    /// Asked even when the menu ticks it: its footer is what counts.
    private func switchMode(to mode: String) {
        drive({ remote, agent in try remote.switchPermissionMode(agent, to: mode) }) { [weak self] reached in
            if !reached, mode == AgentStartOptions.bypassMode { self?.offerBypassRestart() }
        }
    }

    private func switchModel(to alias: String) {
        drive(choice: alias, { remote, agent in try remote.switchModel(agent, to: alias) }) { [weak self] in self?.followClaude($0) }
    }

    private func switchEffort(to level: String) {
        drive(choice: level, { remote, agent in try remote.switchEffort(agent, to: level) }) { [weak self] in self?.followClaude($0) }
    }

    /// The switch beside the levels in Claude Code's `/effort`; the level
    /// stays as it is.
    private func switchUltracode(on: Bool) {
        drive(choice: MuxviewL10n.string("agent_ultracode"), { remote, agent in try remote.switchUltracode(agent, on: on) }) { [weak self] in
            self?.followClaude($0, ultracode: on)
        }
    }

    /// After a pick in Claude Code's `/model` or `/effort`; it may ask first.
    /// `ultracode`: what the pick turned Ultracode to, if it was that.
    private func followClaude(_ outcome: ClaudeSwitchOutcome, ultracode: Bool? = nil) {
        switch outcome {
        case .done(let effort): picked(effort: effort, ultracode: ultracode)
        case .question(let question, let effort): ask(question, effort: effort, ultracode: ultracode)
        }
    }

    /// The pick shows here at once: Claude Code doesn't log one made during a
    /// turn until a later answer runs at it.
    private func picked(effort: String?, ultracode: Bool?) {
        conversation?.picked(effort: effort)
        if let ultracode { conversation?.picked(ultracode: ultracode) }
    }

    /// Claude Code's own question before a switch, with its own answers; the
    /// first goes ahead, at `effort`.
    private func ask(_ question: ClaudeScreens.Question, effort: String?, ultracode: Bool?) {
        let alert = UIAlertController(title: question.title, message: question.message, preferredStyle: .alert)
        for (index, choice) in question.choices.enumerated() {
            // The last answer is Claude Code's "No, go back".
            let last = index == question.choices.count - 1
            alert.addAction(UIAlertAction(title: choice.label, style: last ? .cancel : .default) { [weak self] _ in
                self?.drive(goesOn: true, { remote, agent in try remote.answer(agent, key: choice.key) }) { [weak self] _ in
                    if index == 0 { self?.picked(effort: effort, ultracode: ultracode) }
                }
            })
        }
        alert.view.accessibilityIdentifier = "agent-switch-question"
        // With the page out of sight, or under a sheet, looks go on, and the
        // question shows as a card.
        guard view.window != nil, presentedViewController == nil || presentedViewController is AgentTerminalStatusViewController
        else { return }
        pickerOpen = true
        tell(alert)
    }

    /// Claude Code takes Bypass permissions only at start: it can be ended
    /// and started again on the same conversation, as at the desk.
    private func offerBypassRestart() {
        guard let sessionId else {
            let alert = UIAlertController(title: nil, message: MuxviewL10n.string("agent_bypass_needs_start"), preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
            tell(alert)
            return
        }
        guard let options = conversation?.bypassOptions() else { return }
        let command = (["claude"] + HerdrCLI.agentArguments(kind: .claude, resume: sessionId, options: options))
            .map(Self.typed).joined(separator: " ")
        let alert = UIAlertController(
            title: MuxviewL10n.string("agent_bypass_restart_title"),
            message: MuxviewL10n.format("agent_bypass_restart_body", context.hostName, command),
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_restart"), style: .destructive) { [weak self] _ in
            self?.restart(sessionId: sessionId, options: options)
        })
        alert.view.accessibilityIdentifier = "agent-bypass-restart"
        tell(alert)
    }

    /// A word of a command as a person types it: in quotes where the shell
    /// would take it apart, such as Ultracode's `{"ultracode":true}`.
    private static func typed(_ word: String) -> String {
        let plain = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_./:=@%+,"))
        if !word.isEmpty, word.unicodeScalars.allSatisfy(plain.contains) { return word }
        return "'" + word.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    private func restart(sessionId: String, options: AgentStartOptions) {
        let label = String((session?.displayTitle ?? context.kind.displayName).prefix(24))
        drive({ remote, agent in try remote.restart(agent, sessionId: sessionId, options: options, label: label) }) { [weak self] started in
            self?.agent = started
        }
    }

    private var offersStartOptions: Bool {
        canContinue && AgentStartOptions.applies(to: context.kind)
    }

    private func changeStartOptions(_ edit: (inout AgentStartOptions) -> Void) {
        var options = context.startOptions
        edit(&options)
        context.startOptions = options
        updateContinueNote()
        updateMenu()
    }

    /// Where Continue reopens the session, and with what XFiles adds to the command.
    private func updateContinueNote() {
        let note = context.remote?.herdr == nil
            ? MuxviewL10n.format("agent_continue_note_rex", context.hostName)
            : MuxviewL10n.format("agent_continue_note", context.hostName)
        continueNote.text = AgentSettingsCopy.startSummary(context.startOptions, context: context)
            .map { note + "\n" + $0 } ?? note
    }

    private var canContinue: Bool {
        guard agent == nil, let session, session.cwd != nil else { return false }
        return context.remote?.liveAllowed == true && context.home.binaryInstalled && !context.herdrMissing
    }

    /// XFiles closed this session's tab after it sat idle past the prompt
    /// cache. The field stays, as if the tab had: a message resumes the
    /// session in a new one and goes to it.
    private var resumesOnSend: Bool {
        guard canContinue, let session else { return false }
        return context.closedIdle(session: session.id)
    }

    private func updateBottom() {
        // The bar changes height (a dialog, the keys); a reader at the end stays at the end.
        defer {
            if transcriptView?.isAtEnd == true {
                view.layoutIfNeeded()
                transcriptView?.keepAtEnd()
            }
        }
        let status = agent?.status
        // Claude Code's side-question panel takes its box's place, as a dialog
        // does; its card takes the field's place the same way.
        let side = agent == nil ? nil : sideQuestion
        let blocked = status == .blocked || side != nil
        let cardText = side?.text ?? dialogText
        dialogCard.isHidden = !blocked || cardText.isEmpty
        questionPanel.isHidden = !blocked
        // The panel's own footer says what its keys do.
        dialogNote.superview?.isHidden = side != nil
        if blocked {
            // The field steps aside for the question; so does its keyboard,
            // which would cover the choices.
            if field.isFirstResponder { field.resignFirstResponder() }
            let native = side == nil ? dialogLayout : nil
            showsNativeDialog(native != nil)
            var changed = false
            if let native {
                changed = nativeDialog.show(native, summary: cardText, enabled: !busy && !answerQueued)
                if changed { dialogLabel.text = cardText }
            } else if dialogLabel.text != cardText {
                dialogLabel.text = cardText
                changed = true
            }
            if changed {
                questionSettlesUntil = nil
                dialogScroll.contentOffset = .zero
                // The card has just appeared; where its question sits is known
                // once it is laid out.
                questionPending = true
                view.setNeedsLayout()
            }
            rebuildKeys()
        }
        // With no log yet the screen is mirrored; the question card already
        // shows the part of it that matters, so the mirror steps aside.
        if transcriptView == nil, !screenText.isEmpty {
            mirror.isHidden = !dialogCard.isHidden
        }

        updateActivity()
        announce(status)
        sendFirstMessageIfReady()

        let resumes = resumesOnSend
        composerRow.isHidden = (agent == nil && !resumes) || blocked || finding
        completion.live(agent)
        completion.view.isHidden = !completion.shows || composerRow.isHidden
        findRow.isHidden = !finding
        fieldPlaceholder.isHidden = !field.text.isEmpty
        let hasText = !field.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let stops = !hasText && status == .working
        // A filled circle in the shell, as Messages draws it; a message on its
        // way spins in it.
        var send = UIButton.Configuration.filled()
        send.cornerStyle = .capsule
        send.baseBackgroundColor = VisualTokens.accent
        send.baseForegroundColor = .white
        send.contentInsets = .zero
        send.image = UIImage(systemName: stops ? "stop.fill" : "arrow.up")
        send.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: stops ? 12 : 15, weight: .bold)
        send.showsActivityIndicator = sendingMessage || (stops && stopping)
        sendButton.configuration = send
        sendButton.accessibilityLabel = MuxviewL10n.string(stops ? "agent_stop" : "agent_send")
        // A file still uploading has no path in the message yet.
        sendButton.isEnabled = !busy && !attachments.uploading && (hasText || (stops && !answerQueued))
        attachments.isEnabled = !busy

        continueButton.isHidden = !canContinue || resumes || finding
        continueNote.isHidden = !canContinue || resumes || finding
        if offersStartOptions != menuOffersStart { updateMenu() }
        continueButton.isEnabled = !busy
        continueButton.configuration?.showsActivityIndicator = busy && agent == nil

        floatingBar.isHidden = bottomStack.arrangedSubviews.allSatisfy(\.isHidden)
        view.setNeedsLayout()
        updateScreenHeader()
    }

    // MARK: - Activity

    /// When this screen started the agent, for a turn whose log is not there yet.
    private let openedAt = Date()

    /// While the agent works, the transcript ends in a line saying so and for
    /// how long, as Claude Code's own does; a mirrored screen has it below.
    private func updateActivity() {
        let working = agent?.status == .working
        let text = working ? activityText() : nil
        transcriptView?.agentWorking = working
        transcriptView?.setActivity(text)
        transcriptView?.setBackground(backgroundRows)
        screenActivity.text = text
        // A new conversation with no log yet shows the agent at work where its
        // first message will be, over the screen's own note.
        let awaiting = newConversationAt != nil && mirror.isHidden
        screenActivity.isHidden = !working || transcriptView != nil || (mirror.isHidden && !awaiting)
        if awaiting, transcriptView == nil { placeholder.isHidden = working }
        if working, activityTimer == nil {
            activityTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.tickActivity() }
            }
        } else if !working {
            activityTimer?.invalidate()
            activityTimer = nil
        }
    }

    private func tickActivity() {
        guard agent?.status == .working else { return }
        let text = activityText()
        transcriptView?.setActivity(text)
        screenActivity.text = text
    }

    private static let elapsedFormatter: DateComponentsFormatter = {
        let formatter = DateComponentsFormatter()
        formatter.unitsStyle = .abbreviated
        formatter.allowedUnits = [.hour, .minute, .second]
        formatter.maximumUnitCount = 2
        return formatter
    }()

    /// "Working · 1m 12s", timed from the latest message in the log. The
    /// server's clock may run a little ahead of this one.
    private func activityText() -> TranscriptActivityView.Text {
        let spinner = TranscriptActivityView.Spinner.of(context.kind)
        // Claude Code's own line, as the terminal shows it, ticking on from
        // when it was read; read again every poll while it works.
        if let shown = screenWorking, Date().timeIntervalSince(shown.at) < 15 {
            let later = Int(Date().timeIntervalSince(shown.at))
            return .init(
                label: shown.activity.verb, detail: shown.activity.parenthetical(after: later),
                separator: " ", notes: shown.activity.notes, progress: shown.activity.progress,
                // Every step the terminal draws over its line, as long as it
                // draws it: a call that has come back stays there until
                // something follows it, as at the desk.
                steps: shown.activity.steps,
                spinner: spinner
            )
        }
        let label = MuxviewL10n.string("agent_working")
        // A message sent from here a moment ago may not be in the log yet:
        // the turn it starts is timed from it, not from the one before.
        let logged = shownLog?.promptAt ?? (startedWith != nil ? openedAt : nil)
        let start = [logged, lastSentAt].compactMap { $0 }.max()
        guard let start else { return .init(label: label, detail: nil, spinner: spinner) }
        let elapsed = Date().timeIntervalSince(start)
        guard elapsed > -60, elapsed < 24 * 3600 else { return .init(label: label, detail: nil, spinner: spinner) }
        return .init(label: label, detail: Self.elapsedFormatter.string(from: max(0, elapsed)), spinner: spinner)
    }

    /// The state is shown by what the screen offers (the activity line, a
    /// question, the composer); VoiceOver hears each change too.
    private func announce(_ status: HerdrAgentStatus?) {
        guard status != announcedStatus else { return }
        let previous = announcedStatus
        announcedStatus = status
        guard previous != nil, let status, UIAccessibility.isVoiceOverRunning else { return }
        UIAccessibility.post(notification: .announcement, argument: AgentRowStyle.statusText(status).text)
    }

    /// The label shows whenever the page mirrors the terminal. The way to the
    /// whole conversation shows only where Herdr's hook would give it.
    private func updateScreenHeader() {
        screenHeader.isHidden = transcriptView != nil || mirror.isHidden
        linkButton.isHidden = !offersHook
        linkButton.isEnabled = !installingLink
        linkButton.configuration?.showsActivityIndicator = installingLink
    }

    /// The card in the system's own controls, or as the terminal draws it.
    private func showsNativeDialog(_ native: Bool) {
        guard nativeDialog.isHidden == native else { return }
        nativeDialog.isHidden = !native
        dialogTextBox.isHidden = native
        dialogCard.backgroundColor = native
            ? AgentDialogView.cardColor
            : UIColor(red: 0.11, green: 0.11, blue: 0.118, alpha: 1)
        dialogScroll.indicatorStyle = native ? .default : .white
        dialogNote.text = MuxviewL10n.format(native ? "agent_dialog_note_native" : "agent_dialog_note", context.kind.speakerName)
        if dialogScroll.isDescendant(of: view) {
            dialogTerminalCap.isActive = !native
            dialogNativeCap.isActive = native
        }
    }

    private func rebuildKeys() {
        var keys: [(String, String)]
        var actions: [String: String] = [:]
        if let side = agent == nil ? nil : sideQuestion {
            // The panel's keys, as its footer offers them.
            let copied = copiedAt.map { Date().timeIntervalSince($0) < 1.5 } == true
            keys = side.keys.map { key in
                actions[key.key] = key.action
                return (key.key == ClaudeScreens.SideQuestion.copyKey && copied ? "✓" : key.label, key.key)
            }
        } else {
            keys = AgentScreens.dialogKeys(kind: context.kind, in: dialogText).map { ($0.label, $0.key) }
            if dialogLayout != nil {
                // The native card's buttons pick the choices; Esc and Enter stay.
                keys = keys.filter { Int($0.1) == nil }
            }
        }
        nativeDialog.setEnabled(!busy && !answerQueued)
        let wanted = keys.map(\.0)
        let buttons = keysRow.arrangedSubviews.flatMap { ($0 as? UIStackView)?.arrangedSubviews ?? [] }
        let shown = buttons.compactMap { ($0 as? UIButton)?.configuration?.title }
        guard wanted != shown else {
            buttons.forEach { ($0 as? UIButton)?.isEnabled = !busy && !answerQueued }
            return
        }
        keysRow.arrangedSubviews.forEach { $0.removeFromSuperview() }
        // Past six keys the choices get a row of their own, so each stays a
        // thumb wide (Claude Code's questions offer up to six).
        let rows = keys.count > 6
            ? [Array(keys.dropLast(2)), Array(keys.suffix(2))]
            : [keys]
        for _ in rows {
            let line = UIStackView()
            line.axis = .horizontal
            line.spacing = 8
            line.distribution = .fillEqually
            keysRow.addArrangedSubview(line)
        }
        for (index, (label, key)) in keys.enumerated() {
            var config = UIButton.Configuration.gray()
            config.title = label
            config.cornerStyle = .medium
            config.baseForegroundColor = .label
            let button = UIButton(configuration: config, primaryAction: UIAction { [weak self] _ in
                if key == ClaudeScreens.SideQuestion.copyKey {
                    self?.copySideAnswer()
                } else if let self {
                    self.send(keys: AgentScreens.keysPressed(for: key, kind: self.context.kind, in: self.dialogText))
                }
            })
            button.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
            button.accessibilityIdentifier = "agent-key-\(key)"
            // Claude Code's own words for the panel's keys ("fork", "clear history").
            button.accessibilityLabel = key == "enter" ? "Return" : actions[key].map { "\(label), \($0)" } ?? label
            button.isEnabled = !busy && !answerQueued
            let line = rows.count > 1 && index >= rows[0].count ? 1 : 0
            (keysRow.arrangedSubviews[line] as? UIStackView)?.addArrangedSubview(button)
        }
    }

    /// Claude Code's `c` copies the answer to the clipboard of the computer
    /// it runs on; from here it goes to this phone's. Offered only for an
    /// answer the panel shows whole.
    private func copySideAnswer() {
        guard let answer = sideQuestion?.answer, !answer.isEmpty else { return }
        UIPasteboard.general.string = answer
        copiedAt = Date()
        rebuildKeys()
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) { [weak self] in self?.rebuildKeys() }
    }

    /// The log as last read, then what was sent from here and is not in it
    /// yet. Before the log is there, the sent messages alone.
    private func render(prepended: Int = 0) {
        guard readsLog else { return }
        if let logTranscript {
            show(withCommandOutputs(visible(logTranscript)), prepended: prepended)
        } else if !outbox.isEmpty || transcriptView != nil || !commandOutputs.isEmpty {
            let agent = SessionTranscript.Agent(context.kind)
            show(withCommandOutputs(SessionTranscript(agent: agent, title: nil, entries: [])))
        }
    }

    /// The log with what Codex's slash commands printed where they were
    /// sent: the command as the person's message, its output as a note, as
    /// Claude Code's own commands show.
    private func withCommandOutputs(_ read: SessionTranscript) -> SessionTranscript {
        guard !commandOutputs.isEmpty else { return read }
        var entries = read.entries
        for output in commandOutputs.reversed() {
            let at = min(max(0, output.after), entries.count)
            entries.insert(contentsOf: [
                SessionTranscript.Entry(kind: .user, text: output.command),
                SessionTranscript.Entry(kind: .note, text: output.text),
            ], at: at)
        }
        return SessionTranscript(
            agent: read.agent, title: read.title, entries: entries, promptAt: read.promptAt, openCalls: read.openCalls
        )
    }

    /// What the agent has not taken yet: typed at the desk, then sent from
    /// here.
    private var outgoing: [TranscriptView.Outgoing] {
        let queued = deskQueue.map {
            TranscriptView.Outgoing(text: $0, status: MuxviewL10n.string("agent_message_queued"))
        }
        return queued + outbox.messages.map { message in
            let status: String
            switch message.state {
            case .waiting, .sending: status = MuxviewL10n.string("agent_message_sending")
            case .sent: status = MuxviewL10n.string("agent_message_sent")
            case .queued: status = MuxviewL10n.string("agent_message_queued")
            }
            return TranscriptView.Outgoing(text: message.text, status: status)
        }
    }

    /// The log as Claude Code's own screen shows it: a message it took back
    /// stays out until the log moves on.
    private func visible(_ read: SessionTranscript) -> SessionTranscript {
        guard let takenBack, read.entries.count == takenBack.index + 1, read.entries.last?.text == takenBack.text else {
            return read
        }
        return SessionTranscript(
            agent: read.agent, title: read.title, entries: Array(read.entries.dropLast()),
            promptAt: read.promptAt, openCalls: read.openCalls
        )
    }

    private func show(_ transcript: SessionTranscript, prepended: Int = 0) {
        shownLog = transcript
        placeholder.isHidden = true
        mirror.isHidden = true
        screenHeader.isHidden = true
        screenActivity.isHidden = true
        if let transcriptView {
            transcriptView.update(transcript: transcript, outgoing: outgoing, prepended: prepended)
        } else {
            let made = TranscriptView(transcript: transcript)
            made.agentWorking = agent?.status == .working
            made.update(transcript: transcript, outgoing: outgoing)
            made.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(made)
            NSLayoutConstraint.activate([
                made.topAnchor.constraint(equalTo: content.topAnchor),
                made.bottomAnchor.constraint(equalTo: content.bottomAnchor),
                made.leadingAnchor.constraint(equalTo: content.leadingAnchor),
                made.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            ])
            transcriptView = made
            fadeUnderDots()
            // Find needs the transcript.
            updateMenu()
            made.bottomClearance = bottomClearance
            made.onWantsEarlier = { [weak self] in self?.loadEarlier() }
            made.onPlaceChanged = { [weak self] in self?.updateScrollButtons() }
            // The title bar and the floating controls blur what scrolls under them.
            setContentScrollView(made.scrollView, for: [.top, .bottom])
            if #available(iOS 26.0, *) {
                // Soft by name: left automatic, iOS 27 drew no effect under
                // floating controls of our own, and text ran sharp behind the glass.
                made.scrollView.topEdgeEffect.style = .soft
                made.scrollView.bottomEdgeEffect.style = .soft
                let interaction = UIScrollEdgeElementContainerInteraction()
                interaction.scrollView = made.scrollView
                interaction.edge = .bottom
                floatingBar.addInteraction(interaction)
            }
        }
        if !didScrollToEnd {
            didScrollToEnd = true
            // A session opens on its latest turn, like a chat.
            view.layoutIfNeeded()
            transcriptView?.scrollToEnd(animated: false)
        }
        // Set once the end is in view, so opening does not read further back.
        transcriptView?.earlier = earlierState
        if let query = findOnOpen, transcriptView != nil {
            findOnOpen = nil
            findField.text = query
            // The words are on screen with Find's bar; no keyboard over them.
            openFind(focus: false)
        }
    }

    /// Whether the log goes back further than what was read, for the row
    /// above the conversation.
    private var earlierState: TranscriptView.EarlierState = .none {
        didSet {
            transcriptView?.earlier = earlierState
            updateScrollButtons()
        }
    }

    /// Reads the stretch of the log before what is shown; for Find
    /// (`matching`), back to the newest earlier line that holds the text, or
    /// nothing when none does. `done` says whether anything was read.
    private func loadEarlier(matching query: String? = nil, done: ((Bool) -> Void)? = nil) {
        if loadingEarlier {
            // One read at a time; this one's result answers both.
            if let done { earlierWaiters.append(done) }
            return
        }
        guard hasEarlier, let conversation else {
            done?(false)
            return
        }
        loadingEarlier = true
        earlierState = .loading
        // The look that reads it answers; the rows came in with that look.
        earlierAnswer = { [weak self] earlier in
            guard let self else { return }
            self.loadingEarlier = false
            if earlier.error != nil {
                self.earlierState = .failed
            } else {
                // The log begins here, or (for Find) nothing before holds the text.
                self.earlierState = self.hasEarlier ? .available : .none
            }
            done?(earlier.found)
            let waiters = self.earlierWaiters
            self.earlierWaiters = []
            for waiter in waiters { waiter(earlier.found) }
        }
        conversation.wantEarlier(matching: query)
        poll()
    }

    // MARK: - Follow

    /// One look at the conversation (`AgentConversation.look()`), and the
    /// screen brought up to it; `done` comes after. A look asked while one is
    /// out comes right after it.
    private func poll(then done: (() -> Void)? = nil) {
        if let done { lookWaiters.append(done) }
        guard let conversation, !polling else {
            pollAgain = polling
            return
        }
        polling = true
        let waiters = lookWaiters
        lookWaiters = []
        let lookedAt = Date()
        Task { [weak self] in
            let result: Result<AgentConversation.Look, Error>
            do {
                result = .success(try await BlockingWork.run(priority: .userInitiated) { try conversation.look() })
            } catch {
                result = .failure(error)
            }
            guard let self else { return }
            self.polling = false
            switch result {
            case .success(let look): self.show(look, lookedAt: lookedAt)
            case .failure(let error): self.showLookFailure(error)
            }
            for waiter in waiters { waiter() }
            if self.pollAgain {
                self.pollAgain = false
                self.poll()
            }
        }
    }

    /// The conversation as one look found it.
    private func show(_ look: AgentConversation.Look, lookedAt: Date) {
        // Taken before the answer landed: one more look, at once.
        if let landed = answerLandedAt, lookedAt <= landed { pollAgain = true }
        if let moved = look.movedTo {
            // The sessions to go back to are on screen over this one, which
            // answers their pick; the next look moves.
            guard let live = agent, !showsResumable else { return }
            switch moved {
            // The conversation a /new began, or the one that took a message after a /new at the desk.
            case .session(let id): show(conversation: id, in: live)
            // Codex's new thread, whose log comes with its first message.
            case .terminal: showNewCodexConversation(in: live, since: Date())
            }
            return
        }
        // A /new is being followed: the conversation before it is not looked
        // at, and the screen moves once the new one is found.
        if look.following { return }
        if let found = look.found { discoveredSessionId = found }
        if let session = look.session, self.session != session {
            let menuChanges = self.session == nil || self.session?.cwd != session.cwd
            self.session = session
            updateTitle()
            // Show in Files and the folder need the session's details.
            if menuChanges { updateMenu() }
        }
        hasEarlier = look.hasEarlier
        if !loadingEarlier {
            // A failed read keeps its "tap to try again" until tapped.
            if !look.hasEarlier {
                earlierState = .none
            } else if earlierState != .failed {
                earlierState = .available
            }
        }
        let shownBefore = (outbox, takenBack, commandOutputs, deskQueue)
        take(look.outgoing)
        deskQueue = look.queued
        if look.logChanged { logTranscript = look.transcript }
        note(look.runs)
        // Earlier text came in: what points into the conversation moves down
        // with it. The core moved the messages on their way, the line taken
        // back and what commands printed.
        var prepended = 0
        if let earlier = look.earlier, earlier.found, earlier.entries > 0 {
            prepended = earlier.entries
        }
        switch look.live {
        // Held as last shown: Herdr left its pane out of the list once.
        case nil: break
        case .agent(let live): showAgent(live, lookedAt: lookedAt)
        case .notInstalled:
            context.herdrMissing = true
            showNoAgent(lookedAt: lookedAt)
        // Herdr couldn't be asked, or keeps no sessions running here: what shows stays.
        case .unreachable, .off: break
        case .notRunning, .running:
            context.herdrMissing = false
            showNoAgent(lookedAt: lookedAt)
        }
        // A turn sent from here ended with its answer: leaving after one is a
        // calm moment for the rating prompt.
        if look.turnsFinished > turnsFinished { context.host.turnFinished() }
        turnsFinished = look.turnsFinished
        if look.logChanged || prepended > 0 || shownBefore.0 != outbox || shownBefore.1 != takenBack
            || shownBefore.2 != commandOutputs || shownBefore.3 != deskQueue {
            render(prepended: prepended)
        }
        if transcriptView == nil {
            if !screenText.isEmpty, agent != nil {
                // No log to read: show what the agent's terminal shows.
                showScreen()
                mirror.isHidden = false
                placeholder.isHidden = true
            } else if look.hasSession || look.logChanged, logTranscript == nil, mirror.isHidden {
                placeholder.text = MuxviewL10n.string("agent_no_log")
            }
        }
        if let text = look.takeBack { takeBack(text) }
        if let earlier = look.earlier, let answer = earlierAnswer {
            earlierAnswer = nil
            answer(earlier)
        }
        updateBottom()
        tellPage()
    }

    /// A look that failed: the log couldn't be read. Its reason shows while
    /// there is nothing else to show.
    private func showLookFailure(_ error: Error) {
        if let answer = earlierAnswer {
            earlierAnswer = nil
            answer(AgentConversation.Earlier(found: false, error: error.localizedDescription, entries: 0))
        }
        if transcriptView == nil, mirror.isHidden {
            placeholder.text = error.localizedDescription
        }
    }

    /// The agent as one look found it.
    private func showAgent(_ live: AgentConversation.Agent, lookedAt: Date) {
        let found = live.agent.with(status: live.status)
        context.herdrMissing = false
        let changed = found != agent
        agent = found
        switch live.dialog {
        case .asked(let text, _, let layout)?:
            dialogText = text
            dialogLayout = layout
            sideQuestion = nil
        case .side(let panel)?:
            dialogText = ""
            dialogLayout = nil
            sideQuestion = panel
        case nil:
            dialogText = ""
            dialogLayout = nil
            sideQuestion = nil
        }
        if let landed = answerLandedAt, lookedAt > landed {
            answerLandedAt = nil
            answerQueued = false
        }
        if let working = live.working {
            screenWorking = (working, Date())
        } else if found.status != .working {
            screenWorking = nil
        }
        // A new conversation's screen (Codex's welcome) shows until its log comes.
        screenText = live.screen ?? ""
        background = live.background
        offersHook = live.offerHook
        if changed {
            updateTitle()
            updateMenu()
        }
    }

    /// No agent runs the conversation now.
    private func showNoAgent(lookedAt: Date) {
        let changed = agent != nil
        agent = nil
        dialogText = ""
        dialogLayout = nil
        sideQuestion = nil
        screenText = ""
        screenWorking = nil
        background = nil
        offersHook = false
        if let landed = answerLandedAt, lookedAt > landed {
            answerLandedAt = nil
            answerQueued = false
        }
        if changed {
            updateTitle()
            updateMenu()
        }
    }

    /// The messages on their way, the line taken back and what commands
    /// printed, as the conversation holds them after a send.
    private func syncOutgoing() {
        guard let conversation else { return }
        take(conversation.outgoing())
    }

    private func take(_ outgoing: AgentConversation.Outgoing) {
        outbox = outgoing.outbox
        takenBack = outgoing.takenBack
        commandOutputs = outgoing.commandOutputs
    }

    /// The agent's screen in the mirror, unless the reader has hold of it: a
    /// finger on it, or text selected to copy, which new text would drop. A
    /// later poll catches up once they let go. The reader's place stays.
    private func showScreen() {
        guard mirror.text != screenText,
              !mirror.isTracking, !mirror.isDecelerating,
              !(mirror.isFirstResponder && mirror.selectedRange.length > 0)
        else { return }
        let offset = mirror.contentOffset.y
        mirror.text = screenText
        mirror.layoutIfNeeded()
        let inset = mirror.adjustedContentInset
        let lowest = max(-inset.top, mirror.contentSize.height - mirror.bounds.height + inset.bottom)
        mirror.contentOffset.y = min(max(offset, -inset.top), lowest)
    }

    // MARK: - Actions

    func textViewDidChange(_ textView: UITextView) {
        fitField()
        if let draftKey { context.setDraft(textView.text, session: draftKey) }
        followCompletion()
        updateBottom()
    }

    func textViewDidChangeSelection(_ textView: UITextView) {
        guard textView === field else { return }
        followCompletion()
    }

    func textViewDidBeginEditing(_ textView: UITextView) {
        guard textView === field else { return }
        followCompletion(focused: true)
    }

    func textViewDidEndEditing(_ textView: UITextView) {
        guard textView === field else { return }
        followCompletion(focused: false)
    }

    /// The completion list follows the word the caret is in, while the box has the focus.
    private func followCompletion(focused: Bool? = nil) {
        completion.follow(
            text: field.text ?? "", selection: field.selectedRange,
            composing: field.markedTextRange != nil, focused: focused ?? field.isFirstResponder,
            keyPressedAt: field.keyPressedAt
        )
    }

    private func showCompletion() {
        let hidden = !completion.shows || composerRow.isHidden
        if completion.view.isHidden != hidden { completion.view.isHidden = hidden }
        floatingBar.isHidden = bottomStack.arrangedSubviews.allSatisfy(\.isHidden)
        view.setNeedsLayout()
    }

    /// A row or the suggestion was taken: the box reads as the list left it, and a command picked with Return goes.
    private func takeCompletion(_ text: String, cursor: Int, sends: Bool) {
        field.text = text
        field.selectedRange = NSRange(location: cursor, length: 0)
        textViewDidChange(field)
        if sends { sendTapped() }
    }

    /// Grows with the text up to five lines, then holds that height and scrolls.
    private func fitField() {
        guard field.bounds.width > 0 else { return }
        let fits = ceil(field.sizeThatFits(CGSize(width: field.bounds.width, height: .greatestFiniteMagnitude)).height)
        // At least the shell's one line, at most five lines.
        let height = max(Self.shellHeight, min(fits, Self.fieldMaxHeight))
        if fieldHeight.constant != height { fieldHeight.constant = height }
        // Text that fits starts at its first line, not where a longer one was scrolled to.
        if fits <= Self.fieldMaxHeight, field.contentOffset != .zero { field.contentOffset = .zero }
    }

    /// A message that was not sent goes back in the field, ahead of anything
    /// typed since.
    private func putBack(_ text: String) {
        field.text = field.text.isEmpty ? text : text + "\n" + field.text
        fitField()
        if let draftKey { context.setDraft(field.text, session: draftKey) }
        followCompletion()
    }

    /// Herdr starts an agent, then hands it the message: a start that waited
    /// for the first answer would keep the New Session sheet up through it.
    private func sendFirstMessageIfReady() {
        guard let text = firstMessage, let agent, agent.status.acceptsPrompt,
              let remote = context.remote, !busy
        else { return }
        if let asked = AgentResume.asked(text, kind: context.kind) {
            // Its list opens over this screen, once that is there and drawn.
            DispatchQueue.main.async { [weak self] in
                guard let self, self.firstMessage != nil, self.viewIfLoaded?.window != nil, !self.busy else { return }
                self.firstMessage = nil
                if let id = self.firstMessageId { self.conversation?.unsent(id) }
                self.firstMessageId = nil
                self.syncOutgoing()
                self.render()
                self.goBack(asked, typed: text)
            }
            return
        }
        firstMessage = nil
        busy = true
        sendingMessage = true
        let sentAt = Date()
        let codexCommand = context.kind == .codex && CodexCommandOutput.isCommand(text)
        let commandAt = logTranscript?.entries.count ?? 0
        let id = firstMessageId
        if let id { conversation?.sending(id) }
        syncOutgoing()
        render()
        updateBottom()
        Task { [weak self] in
            var failure: Error?
            var before: [String]?
            do {
                before = try await BlockingWork.run(priority: .userInitiated) { () -> [String]? in
                    let before = codexCommand ? (try? remote.codexConversation(agent)) ?? nil : nil
                    try remote.prompt(agent, text: text)
                    return before
                }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.busy = false
            self.sendingMessage = false
            if let failure {
                if (failure as? HerdrError)?.code == HerdrError.agentBlocked {
                    // A question came up first; the message waits for its answer.
                    self.firstMessage = text
                    if let id { self.conversation?.hold(id) }
                } else {
                    // Not sent: it goes back in the field, to send again.
                    if let id { self.conversation?.unsent(id) }
                    self.firstMessageId = nil
                    self.putBack(text)
                    self.report(self.sendFailure(failure))
                }
            } else {
                self.lastSentAt = sentAt
                self.conversation?.noteSent(text)
                // Gone from the outbox while it was sent: the log has it already.
                if let id {
                    self.firstMessageId = nil
                    self.conversation?.sent(id)
                }
                self.followIfNewConversation(text, agent: agent, sentAt: sentAt)
                if codexCommand { self.readCommandOutput(text, agent: agent, before: before, at: commandAt, sent: id) }
            }
            self.syncOutgoing()
            self.render()
            self.updateBottom()
            self.poll()
        }
    }

    /// Stop, with the key the agent takes for it (`AgentRemote.stop`). The
    /// button spins, and takes no second tap, until a look after the key
    /// landed shows what came of it.
    private func stopTurn() {
        guard let agent, let remote = context.remote, !busy, !answerQueued else { return }
        answerQueued = true
        stopping = true
        updateBottom()
        Task { [weak self] in
            var failure: Error?
            do {
                try await BlockingWork.run(priority: .userInitiated) { try remote.stop(agent) }
            } catch {
                failure = error
            }
            guard let self else { return }
            if let failure {
                self.answerQueued = false
                self.report(failure)
            } else {
                self.answerLanded()
            }
            self.updateBottom()
            self.poll()
        }
    }

    /// An answer reached the agent: the next look that starts from now on
    /// takes its keys back.
    private func answerLanded() {
        let landed = Date()
        answerLandedAt = landed
        // Looks that keep failing don't hold the question dimmed for good.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self] in
            guard let self, self.answerLandedAt == landed else { return }
            self.answerLandedAt = nil
            self.answerQueued = false
            self.updateBottom()
        }
    }

    /// Reads what a slash command sent to Codex printed, and shows it in
    /// the conversation where the command went (see `CodexCommandOutput`):
    /// the command as the person's message from then on, its output under
    /// it. Another message sent meanwhile stops the read.
    private func readCommandOutput(_ text: String, agent: HerdrAgent, before: [String]?, at index: Int, sent id: Int?) {
        guard let conversation else { return }
        let command = text.trimmingCharacters(in: .whitespacesAndNewlines)
        Task { [weak self] in
            let read = (try? await BlockingWork.run(priority: .userInitiated) {
                conversation.readCommandOutput(agent, command: command, before: before, outboxId: id, at: index)
            }) ?? false
            guard let self, read else { return }
            let follows = self.transcriptView?.isAtEnd ?? true
            self.syncOutgoing()
            self.render()
            if follows { self.transcriptView?.scrollToEnd(animated: true) }
            // The commands `/ps` named come with the next look.
            self.poll()
        }
    }

    /// Claude Code puts a message stopped before its answer back in its own
    /// box; it comes back to the field here, so it can be fixed and sent
    /// again. The box is emptied before the next message goes.
    private func takeBack(_ text: String) {
        guard field.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        field.text = text
        fitField()
        if let draftKey { context.setDraft(text, session: draftKey) }
        followCompletion()
        // A message still waiting in Claude Code's queue came back with it,
        // and is no longer on its way; the log's line for it stays out.
        conversation?.tookBack(text)
        syncOutgoing()
        render()
    }

    @objc private func sendTapped() {
        let text = field.text.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty {
            if agent?.status == .working {
                // Once the agent is back at its prompt, what Claude Code put
                // back in its own box comes back to the field, as at the desk.
                conversation?.stopped()
                stopTurn()
            }
            return
        }
        if let asked = AgentResume.asked(text, kind: context.kind) {
            goBack(asked)
            return
        }
        if agent == nil, resumesOnSend, !busy {
            resumeAndSend(text)
            return
        }
        guard let agent, let remote = context.remote, !busy else { return }
        busy = true
        sendingMessage = true
        let sentAt = Date()
        // Codex prints what its own commands (/status, /ps, /diff) show on
        // its screen only: the conversation is read before and after.
        let codexCommand = context.kind == .codex && CodexCommandOutput.isCommand(text)
        let commandAt = logTranscript?.entries.count ?? 0
        // The message leaves the field at once and shows in the conversation,
        // marked as on its way, until the agent writes it into its log; the
        // keyboard stays up for the next one, and it goes back in the field
        // if it is not sent.
        // A message Claude Code took back stays out until this one is in the
        // log; a command whose output was being read gives way to it.
        let typed = field.text ?? ""
        let id = readsLog ? conversation?.add(text) : nil
        lastSentAt = Date()
        syncOutgoing()
        field.text = ""
        fitField()
        if let draftKey { context.setDraft("", session: draftKey) }
        // What Claude Code suggested is past once a message goes.
        completion.dropSuggestion()
        followCompletion()
        if id != nil {
            render()
            transcriptView?.scrollToEnd(animated: true)
        }
        updateBottom()
        Task { [weak self] in
            var failure: Error?
            var before: [String]?
            do {
                before = try await BlockingWork.run(priority: .userInitiated) { () -> [String]? in
                    let before = codexCommand ? (try? remote.codexConversation(agent)) ?? nil : nil
                    try remote.prompt(agent, text: text)
                    return before
                }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.busy = false
            self.sendingMessage = false
            if let failure {
                if let id { self.conversation?.unsent(id) }
                self.putBack(typed)
                // Blocked means a dialog came up first; the poll shows it.
                if (failure as? HerdrError)?.code != HerdrError.agentBlocked { self.report(self.sendFailure(failure)) }
            } else {
                self.conversation?.noteSent(text)
                // Answered in Claude Code's panel, beside any turn under way.
                if self.context.kind == .claude, ClaudeScreens.isSideQuestion(text) { self.conversation?.sideAsked() }
                if let id { self.conversation?.sent(id) }
                self.followIfNewConversation(text, agent: agent, sentAt: sentAt)
                if codexCommand { self.readCommandOutput(text, agent: agent, before: before, at: commandAt, sent: id) }
            }
            self.syncOutgoing()
            self.render()
            self.updateBottom()
            self.poll()
        }
    }

    // MARK: - /new

    /// `/new`, `/clear` and `/reset` start a new conversation in the same
    /// agent, as at the desk; the tab stays. The conversation looks for it
    /// (Claude Code's next log, the session Grok Build's or the Antigravity
    /// CLI's process runs now, Codex's new thread) and the next look moves
    /// this screen to it. The old one stays in the list.
    private func followIfNewConversation(_ text: String, agent: HerdrAgent, sentAt: Date) {
        guard let conversation else { return }
        Task { [weak self] in
            _ = try? await BlockingWork.run(priority: .userInitiated) {
                conversation.followIfNew(agent, text: text, sentAt: sentAt)
            }
            self?.poll()
        }
    }

    /// `/new`, `/clear` or `/fork` in Codex, or "clear context" under its
    /// plan: the same tab, a new conversation, which has no log until its
    /// first message (Codex writes it then). This screen is replaced by one
    /// that waits for that log; the old conversation stays in the list.
    private func showNewCodexConversation(in agent: HerdrAgent, since: Date) {
        guard let navigationController, navigationController.topViewController === self else { return }
        let next = AgentSessionViewController(
            context: context, session: nil, agent: agent.withoutSession(),
            clearedFrom: sessionId ?? agent.sessionId, newConversationAt: since
        )
        next.take(over: page, from: self)
        var stack = navigationController.viewControllers
        stack[stack.count - 1] = next
        let fade = CATransition()
        fade.type = .fade
        fade.duration = 0.25
        navigationController.view.layer.add(fade, forKey: nil)
        navigationController.setViewControllers(stack, animated: false)
    }

    /// The same tab, a new conversation: this screen is replaced by one for
    /// it, with nothing of the old one carried over.
    private func show(conversation id: String, in agent: HerdrAgent) {
        guard let navigationController, navigationController.topViewController === self else { return }
        // What was typed since goes along, unless an earlier session has a draft of its own.
        if let typed = field.text, !typed.isEmpty, context.draft(session: id).isEmpty {
            context.setDraft(typed, session: id)
            if let draftKey { context.setDraft("", session: draftKey) }
        }
        let next = AgentSessionViewController(
            context: context, session: nil, agent: agent.running(sessionId: id), clearedFrom: sessionId
        )
        context.closeOthers(showing: id, than: page, in: agent, from: self)
        next.take(over: page, from: self)
        var stack = navigationController.viewControllers
        stack[stack.count - 1] = next
        let fade = CATransition()
        fade.type = .fade
        fade.duration = 0.25
        navigationController.view.layer.add(fade, forKey: nil)
        navigationController.setViewControllers(stack, animated: false)
    }

    // MARK: - /resume

    private var showsResumable: Bool {
        (presentedViewController as? UINavigationController)?.viewControllers.first is AgentResumeViewController
    }

    /// Where a session gone back to shows: here, when the agent took it up in
    /// its own terminal, else on the session's own page.
    private enum WentBack {
        case here
        case apart(AgentSession?, HerdrAgent?)
    }

    /// `/resume` opens the folder's other sessions here instead of the CLI's
    /// own list in its terminal; a session named by its id is gone to at once.
    private func goBack(_ asked: AgentResume) {
        guard conversation != nil, !busy else { return }
        let typed = field.text ?? ""
        field.text = ""
        fitField()
        if let draftKey { context.setDraft("", session: draftKey) }
        followCompletion()
        updateBottom()
        goBack(asked, typed: typed)
    }

    private func goBack(_ asked: AgentResume, typed: String) {
        guard let conversation else { return }
        guard let id = asked.session else {
            AgentResumeViewController.present(
                conversation: conversation, words: asked.words, from: self,
                onLateFailure: { [weak self] in self?.report($0) },
                onPick: { [weak self] session in
                    guard let went = try await self?.goBack(to: session.id, known: session) else { return nil }
                    return { [weak self] in self?.arrive(went) }
                }
            )
            return
        }
        Task { [weak self] in
            do {
                let went = try await self?.goBack(to: id)
                guard let self else { return }
                switch went {
                // Nothing opens over what the person went on to.
                case .apart where self.viewIfLoaded?.window == nil, nil: self.putBack(typed)
                case let went?: self.arrive(went)
                }
            } catch {
                self?.putBack(typed)
                self?.report(error)
            }
            self?.updateBottom()
        }
    }

    private func arrive(_ went: WentBack) {
        switch went {
        case .here: poll()
        case .apart(let session, let running): context.open(session, agent: running, from: self)
        }
    }

    /// Goes back to session `id`. No message goes out meanwhile, nor after the
    /// agent took it up here until this screen moves there: it would be read
    /// in the other session.
    private func goBack(to id: String, known: AgentSession? = nil) async throws -> WentBack? {
        guard let conversation, let remote = context.remote, !busy else { return nil }
        let agent = self.agent
        let home = context.home
        busy = true
        sendingMessage = true
        updateBottom()
        var moves = false
        defer {
            if !moves {
                busy = false
                sendingMessage = false
                updateBottom()
            }
        }
        do {
            let went = try await BlockingWork.run(priority: .userInitiated) { () -> WentBack in
                guard case .apart(let running) = try conversation.resume(agent, id: id) else { return .here }
                return .apart(try known ?? remote.sessions(home: home, ids: [id]).first, running)
            }
            if case .here = went { moves = true }
            return went
        } catch {
            throw resumeFailure(error)
        }
    }

    /// The words for a session that was not gone back to.
    private func resumeFailure(_ failure: Error) -> Error {
        guard let herdr = failure as? HerdrError else { return failure }
        switch herdr.code {
        case HerdrError.notResumed:
            return HerdrError(code: herdr.code, message: MuxviewL10n.format("agent_resume_failed", context.kind.displayName))
        case HerdrError.noSession:
            return HerdrError(code: herdr.code, message: MuxviewL10n.string("agent_search_none"))
        default:
            return switchFailure(failure)
        }
    }

    /// A message typed into a session whose idle tab XFiles closed: Herdr
    /// reopens the session with the start options, then the message goes.
    private func resumeAndSend(_ text: String) {
        let typed = field.text ?? ""
        firstMessage = text
        firstMessageId = readsLog ? conversation?.addWaiting(text) : nil
        syncOutgoing()
        field.text = ""
        fitField()
        if let draftKey { context.setDraft("", session: draftKey) }
        completion.dropSuggestion()
        followCompletion()
        render()
        transcriptView?.scrollToEnd(animated: true)
        startContinuing { [weak self] started in
            guard let self, !started else { return }
            // Not reopened: the message goes back in the field.
            if let id = self.firstMessageId { self.conversation?.unsent(id) }
            self.syncOutgoing()
            self.firstMessageId = nil
            self.firstMessage = nil
            self.putBack(typed)
            self.render()
        }
    }

    private func send(keys: [String]) {
        guard agent != nil, context.remote != nil, !busy, !answerQueued else { return }
        // Moves (↑ ↓) may pile up while one is on its way, so "down, return"
        // tapped quickly both arrive. An answer closes the batch: a second
        // tap must not land on whatever the agent asks next.
        pendingKeys.append(contentsOf: keys)
        if keys.contains(where: { !Self.movingKeys.contains($0) }) {
            answerQueued = true
            updateBottom()
        }
        // Under Codex's plan, "Yes, clear context and implement" starts a new conversation.
        let startsFresh = context.kind == .codex && keys.count == 1
            && CodexNewSession.startsFresh(dialog: dialogText, key: keys[0])
        let sentAt = Date()
        guard !sendingKeys else { return }
        sendingKeys = true
        Task { [weak self] in
            var failure: Error?
            let answered = self?.agent
            repeat {
                while failure == nil, let self, !self.pendingKeys.isEmpty, let agent = self.agent, let remote = self.context.remote {
                    let batch = self.pendingKeys
                    self.pendingKeys = []
                    do {
                        try await BlockingWork.run(priority: .userInitiated) { try remote.sendKeys(agent, keys: batch) }
                    } catch {
                        failure = error
                    }
                }
                // The agent redraws a moment after the key lands; a key tapped
                // in that moment still goes out.
                try? await Task.sleep(nanoseconds: 400_000_000)
            } while failure == nil && self?.pendingKeys.isEmpty == false && self?.agent != nil
            guard let self else { return }
            self.pendingKeys = []
            self.sendingKeys = false
            if failure == nil, self.answerQueued {
                self.answerLanded()
            } else {
                self.answerQueued = false
            }
            if let failure { self.report(failure) }
            if failure == nil, startsFresh, let answered {
                // The new screen's conversation follows the terminal until
                // Codex writes the new thread's log.
                self.conversation?.followFreshThread(answered, sentAt: sentAt)
                self.showNewCodexConversation(in: answered, since: sentAt)
                return
            }
            self.updateBottom()
            self.poll()
        }
    }

    @objc private func continueTapped() {
        guard let session, session.cwd != nil, let remote = context.remote, !busy else { return }
        busy = true
        updateBottom()
        // The log's time as the server has it now, not when the list was read.
        let files = context.files
        let home = context.home
        let kind = context.kind
        let wanted = session.id.lowercased()
        Task { [weak self] in
            // A pane may run it already, one Herdr names for the session before
            // it (a /new typed at the desk): that one, not a second Claude Code.
            if kind == .claude, let running = (try? await BlockingWork.run(priority: .userInitiated) { () -> HerdrAgent? in
                guard case .running(let agents) = try remote.liveState() else { return nil }
                return remote.followClears(home: home, in: agents, force: true)
                    .first { $0.kind == kind && $0.sessionId?.lowercased() == wanted }
            }) ?? nil {
                guard let self else { return }
                self.busy = false
                self.agent = running
                self.updateTitle()
                self.updateMenu()
                self.updateBottom()
                self.poll()
                return
            }
            var lastWrite = session.mtime
            if let fresh = (try? await files.modifiedAt(session.path)) ?? nil {
                lastWrite = max(lastWrite, fresh)
            }
            guard let self else { return }
            if Date().timeIntervalSince(lastWrite) < Self.recentWrite {
                self.busy = false
                self.updateBottom()
                self.askBeforeContinuing(lastWrite: lastWrite)
            } else {
                self.startContinuing()
            }
        }
    }

    /// Herdr does not run this session, but its log was written a moment ago:
    /// it may still be open in another terminal, and a second agent would
    /// write into the same session.
    private func askBeforeContinuing(lastWrite: Date) {
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .full
        // A server clock a little ahead must not read "in 2 minutes".
        let now = Date()
        let ago = formatter.localizedString(for: min(lastWrite, now.addingTimeInterval(-1)), relativeTo: now)
        let alert = UIAlertController(
            title: MuxviewL10n.string("agent_continue_recent_title"),
            message: MuxviewL10n.format("agent_continue_recent_body", ago, context.kind.displayName),
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_continue_here"), style: .default) { [weak self] _ in
            self?.startContinuing()
        })
        alert.view.accessibilityIdentifier = "agent-continue-recent"
        present(alert, animated: true)
    }

    private func startContinuing(then done: ((Bool) -> Void)? = nil) {
        guard let session, let cwd = session.cwd, let remote = context.remote else {
            done?(false)
            return
        }
        busy = true
        updateBottom()
        let kind = context.kind
        let label = String((session.displayTitle ?? kind.displayName).prefix(24))
        let options = context.startOptions
        Task { [weak self] in
            var started: HerdrAgent?
            var failure: Error?
            do {
                started = try await BlockingWork.run(priority: .userInitiated) {
                    try remote.start(kind: kind, cwd: cwd, label: label, resume: session.id, options: options)
                }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.busy = false
            if let started {
                self.agent = started
                if let remote = self.context.remote {
                    // Until Herdr names the session in the new pane, the pane is it.
                    let memory = AgentHostMemory.of(remote.host)
                    memory.noteStarted(started.id)
                    memory.opened(self.context.kind, sessionId: session.id, agent: started)
                }
                self.context.forgetClosedIdle(session: session.id)
                self.updateMenu()
                // A tab was just opened: a good moment to close the idle ones.
                let context = self.context
                Task { await context.closeIdleTabs(keep: [started.id, session.id], force: true) }
            }
            if let failure { self.report(failure) }
            done?(started != nil)
            self.updateBottom()
            self.poll()
        }
    }

    /// The whole conversation needs Herdr's hook, which changes the agent's own
    /// settings on the server. Nothing is written before the person has read
    /// what changes and said yes.
    @objc private func linkTapped() {
        guard !installingLink else { return }
        let kind = context.kind
        let alert = UIAlertController(
            title: MuxviewL10n.format("agent_link_ask_title", kind.displayName),
            message: MuxviewL10n.format(kind == .codex ? "agent_link_ask_codex" : "agent_link_ask_claude", context.hostName),
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_install"), style: .default) { [weak self] _ in
            self?.installLink()
        })
        alert.view.accessibilityIdentifier = "agent-link-ask"
        present(alert, animated: true)
    }

    private func installLink() {
        guard !installingLink, let remote = context.remote else { return }
        installingLink = true
        updateScreenHeader()
        let kind = context.kind
        Task { [weak self] in
            var failure: Error?
            do {
                try await BlockingWork.run(priority: .userInitiated) { try AgentHostMemory.of(remote.host).installIntegration(kind) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.installingLink = false
            if let failure {
                self.report(failure)
            } else {
                self.offersHook = false
                let done = UIAlertController(title: nil, message: MuxviewL10n.string("agent_link_done"), preferredStyle: .alert)
                done.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
                done.view.accessibilityIdentifier = "agent-link-done"
                self.present(done, animated: true)
            }
            self.updateScreenHeader()
        }
    }

    private func openItsTerminal() {
        guard let agent, let remote = context.remote else { return }
        // The terminal opens at once, on the Herdr session the agent runs in;
        // Herdr moves its view to the agent's pane when the focus lands, which
        // is usually before the terminal attaches.
        Task.detached(priority: .userInitiated) { try? remote.focus(agent) }
        context.openTerminal(herdrSession: agent.terminalSession, from: self)
    }

    /// A new question opens where it asks. Read from its start, an edit's
    /// diff filled the card and its question and choices were out of sight.
    private func showQuestion() {
        guard questionPending, !dialogCard.isHidden else { return }
        // A side question's card reads from its question down.
        guard sideQuestion == nil else {
            questionPending = false
            return
        }
        dialogScroll.layoutIfNeeded()
        if !nativeDialog.isHidden {
            // The native card opens where its question starts, choices under
            // it. Its labels wrap over a pass or two, and a single offset
            // taken before they settle opened a long edit at its diff.
            guard dialogScroll.bounds.height > 0, nativeDialog.bounds.width > 0 else { return }
            let now = Date()
            if questionSettlesUntil == nil { questionSettlesUntil = now.addingTimeInterval(1.5) }
            if let until = questionSettlesUntil, now > until {
                questionPending = false
                questionSettlesUntil = nil
                return
            }
            let hidden = dialogScroll.contentSize.height - dialogScroll.bounds.height
            guard hidden > 1, let question = nativeDialog.questionView else { return }
            let top = question.convert(CGPoint.zero, to: dialogScroll).y
            dialogScroll.contentOffset.y = min(hidden, max(0, (top - 10).rounded(.down)))
            return
        }
        guard dialogScroll.bounds.height > 0, dialogLabel.bounds.width > 0 else { return }
        questionPending = false
        guard let line = AgentScreenText.questionLine(in: dialogText), line > 0, let font = dialogLabel.font else { return }
        let hidden = dialogScroll.contentSize.height - dialogScroll.bounds.height
        guard hidden > 1 else { return }
        let above = dialogText.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
            .prefix(line).joined(separator: "\n")
        let height = (above as NSString).boundingRect(
            with: CGSize(width: dialogLabel.bounds.width, height: .greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin], attributes: [.font: font], context: nil
        ).height
        // The label's 12 pt inset stays above the question as a margin.
        dialogScroll.contentOffset.y = min(hidden, max(0, height.rounded(.down)))
    }

    /// Scrolled by hand: the card stays where it is put.
    @objc private func dialogScrolled(_ pan: UIPanGestureRecognizer) {
        guard pan.state == .began, !nativeDialog.isHidden else { return }
        questionPending = false
        questionSettlesUntil = nil
    }

    /// The words for a switch that did not go through, in the person's
    /// language: the agent code words its failures in English. `choice` is
    /// what was asked for, for a menu that did not offer it.
    private func switchFailure(_ failure: Error, choice: String? = nil) -> Error {
        guard let herdr = failure as? HerdrError else { return failure }
        let name = context.kind.displayName
        let words: String? = switch (context.kind, herdr.code) {
        case (_, AgentRemote.restartFailed): MuxviewL10n.string("agent_restart_failed")
        case (.claude, AgentRemote.menuMissing): MuxviewL10n.string("agent_switch_no_menu")
        case (.claude, AgentRemote.choiceMissing): MuxviewL10n.format("agent_switch_no_choice", choice ?? "")
        case (.claude, AgentRemote.agentBusy): MuxviewL10n.string("agent_switch_when_idle")
        case (.claude, HerdrError.agentBlocked): MuxviewL10n.string("agent_switch_blocked")
        case (.claude, HerdrError.inputNotEmpty): MuxviewL10n.string("agent_switch_box_not_empty")
        case (.codex, AgentRemote.menuMissing): MuxviewL10n.string("agent_codex_switch_no_menu")
        case (.codex, AgentRemote.choiceMissing): MuxviewL10n.format("agent_codex_switch_no_choice", choice ?? "")
        case (.codex, HerdrError.agentBlocked): MuxviewL10n.string("agent_codex_switch_when_idle")
        case (.codex, HerdrError.inputNotEmpty): MuxviewL10n.string("agent_codex_switch_box_not_empty")
        case (.grok, AgentRemote.menuMissing), (.agy, AgentRemote.menuMissing):
            MuxviewL10n.format("agent_live_switch_no_menu", name)
        case (.grok, AgentRemote.choiceMissing), (.agy, AgentRemote.choiceMissing):
            MuxviewL10n.format("agent_live_switch_no_choice", name, choice ?? "")
        case (.grok, HerdrError.agentBlocked), (.agy, HerdrError.agentBlocked):
            MuxviewL10n.format("agent_live_switch_when_idle", name)
        case (.grok, HerdrError.inputNotEmpty), (.agy, HerdrError.inputNotEmpty):
            MuxviewL10n.format("agent_live_switch_box_not_empty", name)
        default: nil
        }
        guard let words else { return failure }
        return HerdrError(code: herdr.code, message: words)
    }

    /// The words for a message that did not reach the agent.
    private func sendFailure(_ failure: Error) -> Error {
        guard let herdr = failure as? HerdrError, herdr.code == HerdrError.inputNotEmpty else { return failure }
        return HerdrError(code: herdr.code, message: MuxviewL10n.string("agent_input_not_empty"))
    }

    private func report(_ error: Error) {
        let alert = UIAlertController(title: nil, message: error.localizedDescription, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
        tell(alert)
    }

    /// Shows what a tap came to. With the page out of sight, or under a sheet,
    /// it waits until the person is back.
    private func tell(_ alert: UIAlertController) {
        untold = nil
        bringUp(alert, hidden: { [weak self] in self?.untold = alert })
    }

    /// Brings `alert` up; the terminal's lines over the title make room for
    /// it. `hidden` runs when it can't come up: the page is out of sight, or
    /// under a sheet.
    private func bringUp(_ alert: UIAlertController, hidden: @escaping () -> Void) {
        guard view.window != nil else { return hidden() }
        guard let over = presentedViewController else { return present(alert, animated: true) }
        guard let lines = over as? AgentTerminalStatusViewController else { return hidden() }
        let again = { [weak self] in
            guard let self else { return }
            self.bringUp(alert, hidden: hidden)
        }
        if lines.isBeingDismissed, let closing = lines.transitionCoordinator {
            closing.animate(alongsideTransition: nil) { _ in again() }
        } else {
            lines.dismiss(animated: false, completion: again)
        }
    }
}

extension AgentSessionViewController {
    /// A glass button on iOS 26; a grey one before it.
    static func glassConfiguration() -> UIButton.Configuration {
        if #available(iOS 26.0, *) { return .glass() }
        return .gray()
    }

    /// The tinted glass of a main action on iOS 26; filled before it.
    static func prominentConfiguration() -> UIButton.Configuration {
        var config: UIButton.Configuration
        if #available(iOS 26.0, *) {
            config = .prominentGlass()
        } else {
            config = .borderedProminent()
        }
        config.baseBackgroundColor = VisualTokens.accent
        return config
    }
}

/// The send button draws 32 pt in the field's capsule but takes a 44 pt
/// touch: the capsule's 6 pt margin around it counts too.
private final class AgentSendButton: UIButton {
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        bounds.insetBy(dx: -6, dy: -6).contains(point)
    }
}

/// Bar icons for the agent screens.
enum AgentBarIcons {
    /// The glass button is the circle on iOS 26; a circled ellipsis inside it
    /// would draw a second ring.
    static var more: UIImage? {
        if #available(iOS 26.0, *) { return UIImage(systemName: "ellipsis") }
        return UIImage(systemName: "ellipsis.circle")
    }
}

/// The title with a second line under it: on systems before iOS 26, whose
/// navigation bar has no subtitle of its own, and while the agent runs, when
/// a tap on it shows its terminal's status (a chevron says so).
private final class AgentTitleView: UIView {
    var onTap: (() -> Void)?
    private let opens: Bool
    private let top = UILabel()
    private let bottom = UILabel()
    private var title = ""

    init(opens: Bool = false) {
        self.opens = opens
        super.init(frame: .zero)
        top.adjustsFontForContentSizeCategory = true
        top.textAlignment = .center
        top.lineBreakMode = .byTruncatingMiddle
        bottom.font = .preferredFont(forTextStyle: .caption1)
        bottom.adjustsFontForContentSizeCategory = true
        bottom.textColor = .secondaryLabel
        bottom.textAlignment = .center
        bottom.lineBreakMode = .byTruncatingTail
        // A phone has room for about half of the longest line: a little
        // smaller shows one more part of it whole.
        bottom.adjustsFontSizeToFitWidth = true
        bottom.minimumScaleFactor = 0.9
        let stack = UIStackView(arrangedSubviews: [top, bottom])
        stack.axis = .vertical
        stack.alignment = .center
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: topAnchor),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
        isAccessibilityElement = true
        accessibilityTraits = opens ? [.header, .button] : .header
        if opens {
            accessibilityHint = MuxviewL10n.string("agent_terminal_status")
            accessibilityIdentifier = "agent-title"
            addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
        }
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in self.showTitle() }
    }

    func show(title: String, subtitle: String?) {
        self.title = title
        showTitle()
        bottom.text = subtitle
        bottom.isHidden = subtitle == nil
        accessibilityLabel = [title, subtitle].compactMap { $0 }.joined(separator: ", ")
    }

    private func showTitle() {
        // The bar keeps its titles from the largest text sizes, so the size
        // is this view's own: the chevron stands by the letters' middle.
        let headline = UIFont.preferredFont(forTextStyle: .headline, compatibleWith: traitCollection)
        let shown = NSMutableAttributedString(string: title, attributes: [.font: headline, .foregroundColor: UIColor.label])
        if opens, let chevron = UIImage(systemName: "chevron.down.circle.fill")?.withTintColor(.tertiaryLabel, renderingMode: .alwaysOriginal) {
            let symbol = NSTextAttachment(image: chevron)
            symbol.bounds = CGRect(x: 0, y: (headline.capHeight - 14) / 2, width: 14, height: 14)
            shown.append(NSAttributedString(string: " "))
            shown.append(NSAttributedString(attachment: symbol))
        }
        top.attributedText = shown
    }

    @objc private func tapped() { onTap?() }

    override func accessibilityActivate() -> Bool {
        guard let onTap else { return false }
        onTap()
        return true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
}

/// What the agent's terminal shows around its input box, as it shows it:
/// read when this opens and every 2 s while it is open. A spinner until the
/// first read is in; then the lines, that the terminal is blank, or why it
/// can't be read.
private final class AgentTerminalStatusViewController: UIViewController, UIPopoverPresentationControllerDelegate {
    private let load: () async throws -> [String]
    private let scroll = UIScrollView()
    private let label = UILabel()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private var timer: Timer?
    private var loading = false
    /// A read came through: a later one that fails leaves what it showed.
    private var hasRead = false
    /// Room around the text.
    private static let margins = UIEdgeInsets(top: 14, left: 16, bottom: 14, right: 16)

    init(load: @escaping () async throws -> [String]) {
        self.load = load
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        scroll.backgroundColor = .clear
        scroll.alwaysBounceVertical = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        label.numberOfLines = 0
        label.adjustsFontForContentSizeCategory = true
        label.textColor = .secondaryLabel
        label.accessibilityIdentifier = "agent-terminal-status"
        label.translatesAutoresizingMaskIntoConstraints = false
        spinner.translatesAutoresizingMaskIntoConstraints = false
        spinner.startAnimating()
        view.addSubview(scroll)
        scroll.addSubview(label)
        view.addSubview(spinner)
        let margins = Self.margins
        let text = scroll.contentLayoutGuide
        NSLayoutConstraint.activate([
            // The popover's arrow takes its room out of the safe area.
            scroll.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            label.topAnchor.constraint(equalTo: text.topAnchor, constant: margins.top),
            label.bottomAnchor.constraint(equalTo: text.bottomAnchor, constant: -margins.bottom),
            label.leadingAnchor.constraint(equalTo: text.leadingAnchor, constant: margins.left),
            label.trailingAnchor.constraint(equalTo: text.trailingAnchor, constant: -margins.right),
            text.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
            spinner.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: view.safeAreaLayoutGuide.centerYAnchor),
        ])
        preferredContentSize = CGSize(width: 340, height: 60)
        refresh()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        timer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.refresh() }
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        timer?.invalidate()
        timer = nil
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        fit()
    }

    private func refresh() {
        guard !loading else { return }
        loading = true
        Task { [weak self] in
            guard let load = self?.load else { return }
            let read: Result<[String], Error>
            do {
                read = .success(try await load())
            } catch {
                read = .failure(error)
            }
            guard let self else { return }
            self.loading = false
            self.show(read)
        }
    }

    private func show(_ read: Result<[String], Error>) {
        switch read {
        case .success(let lines):
            hasRead = true
            if lines.isEmpty { say(MuxviewL10n.string("agent_terminal_blank")) } else { showLines(lines) }
        case .failure(let error):
            guard !hasRead else { return }
            say(error.localizedDescription)
        }
        guard spinner.isAnimating else { return }
        spinner.stopAnimating()
        UIAccessibility.post(notification: .layoutChanged, argument: label)
    }

    /// The terminal's own lines, set as it sets them: from the left in a
    /// right-to-left language too.
    private func showLines(_ lines: [String]) {
        let style = NSMutableParagraphStyle()
        style.alignment = .left
        style.baseWritingDirection = .leftToRight
        label.attributedText = NSAttributedString(string: Self.drawnAsText(lines.joined(separator: "\n")), attributes: [
            .font: UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 12, weight: .regular)),
            .paragraphStyle: style,
        ])
        fit()
    }

    /// A sign such as the ⏸ of "manual mode on" stays the plain sign it is in
    /// a terminal; iOS would draw it as an emoji.
    private static func drawnAsText(_ text: String) -> String {
        text.reduce(into: "") { drawn, character in
            drawn.append(character)
            let scalars = character.unicodeScalars
            guard scalars.count == 1, let sign = scalars.first, !sign.isASCII,
                  sign.properties.isEmoji, !sign.properties.isEmojiPresentation
            else { return }
            drawn.unicodeScalars.append("\u{FE0E}")
        }
    }

    /// Words of this app's.
    private func say(_ words: String) {
        label.attributedText = NSAttributedString(string: words, attributes: [.font: UIFont.preferredFont(forTextStyle: .footnote)])
        fit()
    }

    /// As wide as the longest line, so a terminal's rows keep their columns
    /// where the window has the room; no narrower again while it is open, as
    /// the numbers in them change all the time. As tall as the text and the
    /// arrow's inset, up to most of the window: past that it scrolls, and
    /// there is still somewhere to tap to close it.
    private func fit() {
        guard let window = view.window, label.text?.isEmpty == false else { return }
        let margins = Self.margins
        let sides = margins.left + margins.right
        let room = window.bounds.width - 24
        let text = label.sizeThatFits(CGSize(width: room - sides, height: .greatestFiniteMagnitude))
        let whole = ceil(text.height) + margins.top + margins.bottom + view.safeAreaInsets.top + view.safeAreaInsets.bottom
        let size = CGSize(
            width: min(max(ceil(text.width) + sides, preferredContentSize.width), room),
            height: min(whole, (window.bounds.height * 0.7).rounded())
        )
        if abs(size.width - preferredContentSize.width) > 0.5 || abs(size.height - preferredContentSize.height) > 0.5 {
            preferredContentSize = size
        }
    }

    func adaptivePresentationStyle(for controller: UIPresentationController, traitCollection: UITraitCollection) -> UIModalPresentationStyle {
        .none
    }
}
#endif
