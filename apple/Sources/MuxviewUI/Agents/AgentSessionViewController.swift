#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One session: the conversation from its log, and, while Herdr runs it, a
/// way to answer and to send the next message.
@MainActor
final class AgentSessionViewController: UIViewController, UITextViewDelegate {
    private let context: AgentContext
    private var session: AgentSession?
    private var agent: HerdrAgent?
    /// The pane this screen was opened on, for an agent Herdr cannot tie to a
    /// session; with its Herdr session, because pane ids repeat across sessions.
    private let openedAgentId: String?
    /// When the screen opened, to look for a new Codex log no older than that.
    private let openedUptime = ProcessInfo.processInfo.systemUptime
    /// The log of a Codex started from here, once found in its sessions folder.
    private var discoveredSessionId: String?
    /// A Codex here moved on to a new conversation at this time (`/new`, or
    /// "clear context" under a plan): its log comes with its first message,
    /// and is a thread begun no earlier than this.
    private let newConversationAt: Date?
    /// The conversation a `/new` handed this screen (Claude Code), kept
    /// while Herdr still names the one before it for the pane.
    private let followedSessionId: String?
    /// What a resting Codex's screen showed on the last look: how many
    /// commands it runs in the background, and whether it waits at a picker
    /// Herdr reads as idle (shown as its question).
    private var codexBackground = 0
    /// The commands Codex's `/ps` last listed, shown while their count holds.
    private var codexBackgroundCommands: [String] = []
    private var codexAsking = false
    /// Grok Build shows its trust question while Herdr calls it idle.
    private var restingAsks = false
    /// What slash commands sent from here printed, read off Codex's screen
    /// (Codex keeps none of it in its log): where each goes in the log (the
    /// number of entries it had when the command went), the command, and
    /// its output. Codex's own screen keeps them only until it restarts too.
    private var commandOutputs: [(after: Int, command: String, text: String)] = []
    /// Stops reading a command's output once another message goes.
    private var commandRead: AgentStopFlag?
    /// The footer the look before read; one is noted when two looks agree,
    /// as Codex redraws it in steps after a Plan mode change.
    private var lookedCodexFooter: CodexScreens.Footer?
    /// When the logs were last searched for a message that did not reach
    /// this conversation's log (see `codexMessageToFind`).
    private var searchedForMessageAt: Date?

    /// The log from its end: what the agent appends, and earlier stretches
    /// as the reader scrolls up. A weak network carries only what is shown.
    private let reader = AgentLogReader()
    /// An earlier stretch of the log is being read.
    private var loadingEarlier = false
    /// Told when the stretch being read is in (Find asked while a scroll read).
    private var earlierWaiters: [(Bool) -> Void] = []
    /// Find reads earlier stretches until it has a match.
    private var findingEarlier = false
    /// Text to find once the conversation shows: the session was opened from a search.
    private var findOnOpen: String?
    /// The reader's version of the transcript on screen; a reading that
    /// arrives after a newer one (a poll overtaken by an earlier stretch) is dropped.
    private var shownVersion = 0
    private var pollCount = 0
    private var transcriptView: TranscriptView?
    private var dialogText = ""
    /// Claude Code's side-question panel (`/btw`) as last read off its
    /// screen. Its log never holds it; like the panel in place of the box,
    /// the card stands in for the message field until Esc closes it.
    private var sideQuestion: ClaudeScreens.SideQuestion?
    /// When a side question went from here: its panel is looked for even
    /// while Herdr calls the agent idle.
    private var sideAskedAt: Date?
    /// The side question's copy key shows ✓ for a moment once it has copied.
    private var copiedAt: Date?
    /// Claude Code's working line as last read off its screen, and when.
    private var screenWorking: (activity: ClaudeScreens.Activity, at: Date)?
    /// The conversation ends in a call with no result yet: what the
    /// terminal draws under it shows with the working line.
    private var endsInCall = false
    /// The log as last shown: the steps Claude Code's screen draws as under
    /// way are told from calls that have come back by it.
    private var shownLog: SessionTranscript?
    private var screenText = ""
    private var polling = false
    private var busy = false
    /// Keys tapped under a question, sent in order.
    private var pendingKeys: [String] = []
    private var sendingKeys = false
    /// An answering key (anything but a move) is on its way.
    private var answerQueued = false
    /// When the answer reached the terminal: the question stays dimmed until a
    /// look taken since shows what the agent does next, so it never reads as
    /// unanswered for the moment in between.
    private var answerLandedAt: Date?
    private static let movingKeys: Set<String> = ["up", "down", "shift+left", "shift+right"]
    /// Polls in a row that did not list this session's agent.
    private var missedPolls = 0
    private var pollTimer: Timer?
    private var didScrollToEnd = false

    private let content = UIView()
    private let placeholder = UILabel()
    private let mirror = UITextView()
    /// Floats over the conversation's end, iOS 26 style: no bar behind it.
    /// The conversation runs under it to the screen's bottom edge, its end
    /// held clear by an inset, and blurs where it passes underneath.
    private let floatingBar = UIView()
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
    /// When Herdr began to call a blocked agent unknown.
    private var blockedUnknownSince: Date?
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
    /// The model, effort and turn start, from the log.
    private var run: SessionTranscript.Run?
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
    /// The first message's place in the outbox.
    private var firstMessageId: Int?
    /// Turns sent from here, and how many ended with the agent's answer:
    /// leaving after one is a calm moment for the rating prompt.
    private var turns = AgentTurnWatch()
    /// The screen is going for good (popped, replaced, or the agent app
    /// closed), not just covered; and the navigation it was in.
    private var leaving = false
    private weak var leftFrom: UINavigationController?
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
    /// The last message sent from here, exactly as typed.
    private var lastSent: String?
    private let clearedFrom: String?
    /// A `/new` went to the agent; the screen moves to the conversation it
    /// starts once that is found, and the old one is not polled meanwhile.
    private var followingClear = false
    /// Stop was tapped: once the agent is back at its prompt, what Claude
    /// Code put back in its own box comes back to the field, as at the desk.
    private var takeBackAfterStop = false
    /// The message Claude Code took back, as its log line reads, and where
    /// the line sits. The log keeps it until the next message replaces it;
    /// it is left out meanwhile, as Claude Code's own screen leaves it out.
    /// `replacedBy` is the outbox message sent after it: once the log has
    /// that one, the taken-back line is gone from the log as well.
    private var takenBack: (index: Int, text: String, replacedBy: Int?)?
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

    /// A switch of the running session's mode, model or effort is under way.
    private var switching = false
    /// What a switch from here set, shown until the log has an answer at it:
    /// the log names a model and effort only on answers.
    private var switchedModel: String?
    private var switchedEffort: String?
    /// The log's entry count when they were set.
    private var switchedAt: Int?
    /// What Claude Code's screen showed when last read: the log names a
    /// mode once a turn, and an effort only on answers.
    private var footer: ClaudeLiveSettings?
    /// A read of Claude Code's screen is under way.
    private var readingFooter = false
    /// The log's run when the screen was read. A newer mode in the log
    /// replaces the footer's, a newer answer its effort; a command typed
    /// since (`/model`) changes neither.
    private var footerRun: SessionTranscript.Run?
    /// Codex's footer when last read (its model, effort and Plan mode), and
    /// the log's run then: a newer answer's model or effort replaces it.
    private var codexFooter: CodexScreens.Footer?
    private var codexFooterRun: SessionTranscript.Run?
    private var readingCodexFooter = false
    /// The footer was read once since the screen opened.
    private var codexFooterAsked = false
    /// What a running Grok Build's or Antigravity CLI's screen showed when
    /// last read: its mode, model and effort. Their logs name none.
    private var liveLook: AgentLiveLook?
    private var readingLiveLook = false
    private var liveLookAsked = false
    /// The files the person agreed on this screen that the agent may save a
    /// switch in (`AgentKind.liveSwitchSaves`): asked once a screen.
    private var liveSavesAgreed: Set<String> = []
    /// A preset picked in Codex's `/permissions` from here, until a newer
    /// turn in the log names its own; and the log's run then.
    private var switchedPreset: String?
    private var switchedPresetRun: SessionTranscript.Run?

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
    /// Herdr's session hook on the server, read the first time a bare screen
    /// shows; nil before that, or when the server does not say.
    private var integration: HerdrIntegrationState?
    private var integrationChecked = false
    private var checkingIntegration = false
    private var installingLink = false
    /// How long before this screen opened a Codex started here may have
    /// begun its thread: the start waits until it is ready.
    private static let startSlack: TimeInterval = 120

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
        super.init(nibName: nil, bundle: nil)
        if let prompt, sessionId != nil {
            firstMessageId = outbox.add(prompt, state: .waiting, after: nil)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var sessionId: String? {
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
        if context.kind == .codex || context.kind == .grok {
            // Model names as the agent's list has them, and its models for Continue.
            Task { [weak self] in
                guard let self, await self.context.refreshCodexModels() else { return }
                self.updateSubtitle()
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
        pollTimer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.poll() }
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        activityTimer?.invalidate()
        activityTimer = nil
        pollTimer?.invalidate()
        pollTimer = nil
        leaving = isMovingFromParent || isBeingDismissed || navigationController?.isBeingDismissed == true
        leftFrom = navigationController
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        askForReviewOnLeaving()
    }

    /// A turn sent from here ended with its answer, and the person left the
    /// conversation: a calm moment for the system's rating prompt, if one is
    /// due. Not while the agent waits at a question, and not when another
    /// conversation took this one's place.
    private func askForReviewOnLeaving() {
        guard leaving, turns.finished > 0, agent?.status != .blocked, dialogText.isEmpty else { return }
        let nav = leftFrom
        context.host.sessionLeft(from: nav) { [weak nav] in
            // Back in the agent app's lists, not in another conversation.
            !(nav?.topViewController is AgentSessionViewController)
        }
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
        transcriptView != nil && (shownLog?.entries.isEmpty == false || reader.hasEarlier)
    }

    /// Whether that button has somewhere to go from where the reader is.
    private var mineHasSomewhere: Bool {
        reader.hasEarlier || transcriptView?.hasUserMessageAbove == true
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
        guard reader.hasEarlier else { return }
        seekingMine = true
        updateScrollButtons()
        seekMine(reads: 1)
    }

    private func seekMine(reads: Int) {
        loadEarlier { [weak self] read in
            guard let self, self.seekingMine, let transcriptView = self.transcriptView else { return }
            if !transcriptView.scrollToUserMessageAbove() {
                if read, self.reader.hasEarlier, reads < Self.mineReads {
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
        if count == 0, !query.isEmpty, reader.hasEarlier { findEarlier(stepping: false) }
    }

    private func stepFind(_ delta: Int) {
        // Up from the oldest match read so far: read further back first.
        if delta < 0, transcriptView?.findPosition?.index == 1, reader.hasEarlier {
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
            } else if read, self.reader.hasEarlier {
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
        findPrevious.isEnabled = canStep || (transcriptView?.findPosition != nil && reader.hasEarlier)
        findNext.isEnabled = canStep
    }

    // MARK: - State on screen

    private func updateTitle() {
        title = session?.displayTitle ?? agent?.sessionTitle ?? context.kind.displayName
        updateSubtitle()
    }

    /// The model and effort the latest answer ran at, as the log says, or
    /// as a switch from here set them since; and the permission mode.
    private func updateSubtitle() {
        var parts: [String] = []
        if context.kind == .codex {
            let fresh = codexFresh
            if let model = codexModelName { parts.append(model) }
            if let effort = fresh.map({ $0.effort }) ?? run?.effort {
                parts.append(MuxviewL10n.format("agent_effort_value", AgentSettingsCopy.effortTitle(effort)))
            }
            // Plan mode before the permissions: the line is cut at its end.
            if codexFooter?.plan == true { parts.append(MuxviewL10n.string("agent_mode_plan")) }
        } else if context.kind.switchesLive {
            // As the screen names them: "Grok 4.7", "Gemini 4 Neon".
            if let look = liveLook {
                parts.append(look.model)
                if let effort = look.effort {
                    parts.append(MuxviewL10n.format("agent_effort_value", AgentSettingsCopy.effortTitle(effort)))
                }
            }
        } else {
            if let model = switchedModel.map(AgentSettingsCopy.modelTitle) ?? run?.model.map(AgentModelName.display) {
                parts.append(model)
            }
            if let effort = switchedEffort ?? run?.effort {
                parts.append(MuxviewL10n.format("agent_effort_value", AgentSettingsCopy.effortTitle(effort)))
            }
        }
        if let mode = shownMode, AgentStartOptions.applies(to: context.kind) {
            parts.append(AgentSettingsCopy.modeTitle(mode))
        }
        let subtitle = parts.isEmpty ? nil : parts.joined(separator: " · ")
        if agent != nil {
            // While it runs, a tap on the title shows what its terminal shows
            // around the input box (a status line, the footer, notices).
            let view = AgentTitleView(title: title ?? "", subtitle: subtitle, opens: true)
            view.onTap = { [weak self, weak view] in
                guard let self, let view else { return }
                self.showTerminalStatus(from: view)
            }
            navigationItem.titleView = view
            if #available(iOS 26.0, *) { navigationItem.subtitle = nil }
        } else if #available(iOS 26.0, *) {
            navigationItem.titleView = nil
            navigationItem.subtitle = subtitle
        } else {
            navigationItem.titleView = subtitle.map { AgentTitleView(title: title ?? "", subtitle: $0) }
        }
    }

    /// The lines Claude Code or Codex shows around its input box, read off
    /// its screen now; nil when the box is not on screen (a dialog is up).
    private func terminalStatus() async -> [String]? {
        guard let remote = context.remote, let agent else { return nil }
        let kind = context.kind
        let screen = (try? await BlockingWork.run(priority: .userInitiated) { try remote.screen(agent) }) ?? ""
        return AgentScreens.statusLines(kind: kind, screen: screen)
    }

    private func showTerminalStatus(from view: UIView) {
        guard presentedViewController == nil else { return }
        let status = AgentTerminalStatusViewController { [weak self] in await self?.terminalStatus() }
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
            let start = AgentStartOptions.models(for: kind, codex: context.codexModels).isEmpty ? [permissions, effort] : [permissions, model, effort]
            actions.append(UIMenu(options: .displayInline, children: start))
        } else if let agent, context.kind == .claude {
            actions.append(liveControls(for: agent))
        } else if let agent, context.kind == .codex {
            actions.append(codexLiveControls(for: agent))
        } else if let agent, context.kind.switchesLive {
            actions.append(agentLiveControls(for: agent))
        }
        return actions
    }

    // MARK: - This session's mode, model and effort

    /// The mode shown: Claude Code's footer as last read, until a newer turn
    /// in the log names one.
    private var shownMode: String? {
        if context.kind.switchesLive { return liveLook?.mode }
        if context.kind == .codex {
            if let switchedPreset, switchedPresetRun?.permissionMode == run?.permissionMode { return switchedPreset }
            return run?.permissionMode
        }
        if let footer, footerRun?.permissionMode == run?.permissionMode { return footer.mode }
        return run?.permissionMode
    }

    /// Claude Code's effort as its screen last showed it, while no answer has come since.
    private var footerEffort: String? {
        guard let footer, footerRun?.effort == run?.effort, footerRun?.model == run?.model else { return nil }
        return footer.effort
    }

    /// The model alias (`opus`) the session runs: a switch from here, or the
    /// latest answer's model.
    private var shownModelAlias: String? {
        if let switchedModel { return switchedModel }
        guard let id = run?.model?.lowercased() else { return nil }
        return Self.liveModels.first { id.contains($0) }
    }

    private var shownEffort: String? {
        return switchedEffort ?? footerEffort ?? run?.effort
    }

    /// The models Claude Code's `/model` picker lists by name.
    private static let liveModels = ["opus", "sonnet", "haiku", "fable"]

    /// Permissions, Model and Effort for the running session, read when the
    /// menu opens: the footer's mode is on the screen, not in the log.
    private func liveControls(for agent: HerdrAgent) -> UIMenuElement {
        UIDeferredMenuElement.uncached { [weak self] completion in
            guard let self, let remote = self.context.remote else { return completion([]) }
            Task { [weak self] in
                let live = try? await BlockingWork.run(priority: .userInitiated) { try remote.liveSettings(agent) }
                guard let self else { return completion([]) }
                if let live = live ?? nil { self.noteFooter(live) }
                completion([self.liveMenu(for: self.agent ?? agent)])
            }
        }
    }

    private func noteFooter(_ live: ClaudeLiveSettings) {
        footer = live
        footerRun = run
        updateSubtitle()
        updateActivity()
    }

    /// Claude Code's background work, as its screen last showed it, with the
    /// log's words for the shell commands. The log alone cannot tell work
    /// that died with an earlier process from work that runs.
    private var backgroundLines: [String]? {
        if context.kind == .codex {
            // Codex's line over its box: "1 background terminal running". Its
            // `/ps` names them; sent from here, its list is read off the screen.
            guard agent != nil, codexBackground > 0 else { return nil }
            let count = MuxviewL10n.format("agent_background_shells", codexBackground)
            guard codexBackgroundCommands.count == codexBackground else {
                return [count, MuxviewL10n.string("agent_codex_background_hint")]
            }
            return [count + " · " + codexBackgroundCommands.joined(separator: ", ")]
        }
        guard agent != nil, context.kind == .claude,
              let work = footer?.background, work.count > 0
        else { return nil }
        var lines = work.agents.map { agent in
            [agent.name, agent.activity.isEmpty ? nil : agent.activity, agent.elapsed]
                .compactMap { $0 }.joined(separator: " · ")
        }
        if work.shells > 0 {
            let titles = (logTranscript?.background ?? []).filter { $0.kind == .shell && !$0.title.isEmpty }.map(\.title)
            let count = MuxviewL10n.format("agent_background_shells", work.shells)
            lines.append(titles.isEmpty ? count : count + " · " + titles.joined(separator: ", "))
        }
        return lines
    }

    /// Whether Claude Code's screen is read on the polls: the log says work
    /// went to the background, or the screen still showed some.
    private var watchesBackground: Bool {
        guard agent != nil, context.kind == .claude else { return false }
        return !(logTranscript?.background.isEmpty ?? true) || (footer?.background.count ?? 0) > 0
    }

    /// Reads Claude Code's screen again after a switch: a new model comes
    /// with its own default effort.
    /// `tries` 1 is a look on a poll, skipped while another read is out;
    /// more is a read after a switch, which waits for a menu to close.
    private func refreshFooter(tries: Int = 12) {
        guard let agent, let remote = context.remote, tries > 1 || !readingFooter else { return }
        readingFooter = true
        Task { [weak self] in
            let live = try? await BlockingWork.run(priority: .userInitiated) { try remote.liveSettings(agent, tries: tries) }
            self?.readingFooter = false
            guard let self, let live = live ?? nil else { return }
            self.noteFooter(live)
        }
    }

    private func noteFooterMode(_ mode: String) {
        noteFooter(ClaudeLiveSettings(mode: mode, effort: footerEffort))
    }

    private func liveMenu(for agent: HerdrAgent) -> UIMenu {
        let idle = agent.status.acceptsPrompt
        let blocked = agent.status == .blocked
        let mode = shownMode
        let permissions = UIMenu(
            title: MuxviewL10n.string("agent_permissions"),
            image: UIImage(systemName: "hand.raised"),
            children: AgentStartOptions.modes.map { option in
                UIAction(
                    title: AgentSettingsCopy.modeTitle(option),
                    subtitle: blocked ? MuxviewL10n.string("agent_switch_idle_only") : AgentSettingsCopy.modeDetail(option),
                    attributes: blocked ? .disabled : [],
                    state: option == mode ? .on : .off
                ) { [weak self] _ in self?.switchMode(to: option) }
            }
        )
        permissions.subtitle = mode.map(AgentSettingsCopy.modeTitle)
        let modelNow = shownModelAlias
        let model = UIMenu(
            title: MuxviewL10n.string("agent_model"),
            image: UIImage(systemName: "cpu"),
            children: Self.liveModels.map { option in
                UIAction(
                    title: AgentSettingsCopy.modelTitle(option),
                    subtitle: idle ? nil : MuxviewL10n.string("agent_switch_idle_only"),
                    attributes: idle ? [] : .disabled,
                    state: option == modelNow ? .on : .off
                ) { [weak self] _ in self?.switchModel(to: option) }
            }
        )
        model.subtitle = switchedModel.map(AgentSettingsCopy.modelTitle) ?? run?.model.map(AgentModelName.display)
        let effortNow = shownEffort
        let effort = UIMenu(
            title: MuxviewL10n.string("agent_effort"),
            image: UIImage(systemName: "gauge.with.dots.needle.67percent"),
            children: AgentStartOptions.efforts.map { option in
                UIAction(
                    title: AgentSettingsCopy.effortTitle(option),
                    subtitle: idle ? nil : MuxviewL10n.string("agent_switch_idle_only"),
                    attributes: idle ? [] : .disabled,
                    state: option == effortNow ? .on : .off
                ) { [weak self] _ in self?.switchEffort(to: option) }
            }
        )
        effort.subtitle = effortNow.map(AgentSettingsCopy.effortTitle)
        return UIMenu(options: .displayInline, children: [permissions, model, effort])
    }

    // MARK: - A running Codex: its own pickers

    /// The model as Codex's footer names it ("GPT-6-Luna"), also once the
    /// log's id (`gpt-6-luna`) is the same model; else the log's id.
    private var codexModelName: String? {
        if let fresh = codexFresh { return fresh.model }
        guard let id = run?.model else { return codexFooter?.model }
        if let footer = codexFooter, footer.model.caseInsensitiveCompare(id) == .orderedSame { return footer.model }
        // Before (or without) a look at the footer: the name Codex's list gives it.
        return CodexModelCatalog.displayName(id, in: context.codexModels)
    }

    /// Reads Codex's footer for the subtitle, once it runs and waits.
    private func refreshCodexFooter() {
        guard let agent, let remote = context.remote, !readingCodexFooter else { return }
        readingCodexFooter = true
        codexFooterAsked = true
        Task { [weak self] in
            let footer = try? await BlockingWork.run(priority: .utility) { try remote.codexFooter(agent) }
            self?.readingCodexFooter = false
            guard let self, let footer = footer ?? nil else { return }
            self.noteCodexFooter(footer)
        }
    }

    /// Codex's footer as last read, while no answer in the log has come since.
    private var codexFresh: CodexScreens.Footer? {
        guard let codexFooter, codexFooterRun?.model == run?.model, codexFooterRun?.effort == run?.effort else { return nil }
        return codexFooter
    }

    /// Permissions, Model and Effort, and Plan mode for a running Codex. Its
    /// footer (model, effort, Plan mode) is read when the menu opens.
    private func codexLiveControls(for agent: HerdrAgent) -> UIMenuElement {
        UIDeferredMenuElement.uncached { [weak self] completion in
            guard let self, let remote = self.context.remote else { return completion([]) }
            Task { [weak self] in
                let footer = try? await BlockingWork.run(priority: .userInitiated) { try remote.codexFooter(agent) }
                guard let self else { return completion([]) }
                if let footer = footer ?? nil { self.noteCodexFooter(footer) }
                completion([self.codexLiveMenu(for: self.agent ?? agent)])
            }
        }
    }

    private func noteCodexFooter(_ footer: CodexScreens.Footer) {
        codexFooter = footer
        codexFooterRun = run
        updateSubtitle()
    }

    private func codexLiveMenu(for agent: HerdrAgent) -> UIMenu {
        let idle = agent.status.acceptsPrompt
        let blocked = agent.status == .blocked
        let waiting = MuxviewL10n.string("agent_codex_switch_idle_only")
        let preset = shownMode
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
        )
        permissions.subtitle = preset.map(AgentSettingsCopy.modeTitle)
        let fresh = codexFresh
        let now = [codexModelName, (fresh.map { $0.effort } ?? run?.effort).map(AgentSettingsCopy.effortTitle)]
            .compactMap { $0 }.joined(separator: " · ")
        let modelEffort = UIAction(
            title: MuxviewL10n.string("agent_codex_model_effort"),
            subtitle: idle ? (now.isEmpty ? nil : now) : waiting,
            image: UIImage(systemName: "cpu"),
            attributes: idle ? [] : .disabled
        ) { [weak self] _ in self?.openCodexModelPicker() }
        let planOn = codexFooter?.plan ?? false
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
        guard let agent, let remote = context.remote, !busy, let label = AgentStartOptions.codexPresetLabel(preset) else { return }
        beginSwitch()
        Task { [weak self] in
            var result: (title: String, step: CodexPickStep)?
            var failure: Error?
            do {
                result = try await BlockingWork.run(priority: .userInitiated) {
                    let picker = try remote.openCodexPicker(agent, command: "/permissions")
                    guard let row = picker.index(of: label) else {
                        try? remote.closeCodexPicker(agent)
                        throw HerdrError(code: AgentRemote.choiceMissing, message: MuxviewL10n.format("agent_codex_switch_no_choice", label))
                    }
                    if picker.rows[row].isCurrent {
                        try remote.closeCodexPicker(agent)
                        return (picker.title, CodexPickStep.done(nil))
                    }
                    return (picker.title, try remote.pickCodexRow(agent, in: picker, row: row))
                }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure {
                self.report(self.switchFailure(failure, choice: label))
                self.poll()
                return
            }
            guard let result else { return }
            self.followCodex(result.step, shown: [result.title]) { [weak self] in
                guard let self else { return }
                self.switchedPreset = preset
                self.switchedPresetRun = self.run
            }
        }
    }

    /// Codex's `/model`: its steps (the models, a model's reasoning levels,
    /// "More reasoning…") show one after another in Codex's words.
    private func openCodexModelPicker() {
        guard let agent, let remote = context.remote, !busy else { return }
        beginSwitch()
        Task { [weak self] in
            var picker: CodexScreens.Picker?
            var failure: Error?
            do {
                picker = try await BlockingWork.run(priority: .userInitiated) { try remote.openCodexPicker(agent, command: "/model") }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure {
                self.report(self.switchFailure(failure))
                return
            }
            guard let picker else { return }
            // Back at the box, the footer says what the session runs.
            self.presentCodexStep(picker, shown: [picker.title]) {}
        }
    }

    /// Goes on from a pick: another step of Codex's shows as a sheet; back
    /// at the box, `applied` notes what was set. A step that comes back to
    /// one shown before (Cancel in the Full Access question) is closed, and
    /// nothing changes, as at the desk.
    private func followCodex(_ step: CodexPickStep, shown: [String], applied: @escaping () -> Void) {
        switch step {
        case .done(let footer):
            applied()
            if let footer { noteCodexFooter(footer) } else { updateSubtitle() }
            poll()
        case .picker(let picker):
            if shown.contains(picker.title) {
                closeCodexPicker()
            } else {
                presentCodexStep(picker, shown: shown + [picker.title], applied: applied)
            }
        }
    }

    /// One step of a Codex picker as a sheet: its title and rows in Codex's
    /// words, marks and all. Cancel closes the picker in Codex too.
    private func presentCodexStep(_ picker: CodexScreens.Picker, shown: [String], applied: @escaping () -> Void) {
        let sheet = UIAlertController(title: nil, message: picker.title, preferredStyle: .actionSheet)
        for (index, row) in picker.rows.enumerated() {
            let marks = [row.isCurrent ? "(current)" : nil, row.isDefault ? "(default)" : nil].compactMap { $0 }
            let title = ([row.label] + marks).joined(separator: " ")
            sheet.addAction(UIAlertAction(title: title, style: .default) { [weak self] _ in
                self?.pickCodex(row: index, in: picker, shown: shown, applied: applied)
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
        guard presentedViewController == nil, view.window != nil else {
            closeCodexPicker()
            return
        }
        present(sheet, animated: true)
    }

    private func pickCodex(row: Int, in picker: CodexScreens.Picker, shown: [String], applied: @escaping () -> Void) {
        guard let agent, let remote = context.remote else { return }
        beginSwitch()
        Task { [weak self] in
            var step: CodexPickStep?
            var failure: Error?
            do {
                step = try await BlockingWork.run(priority: .userInitiated) { try remote.pickCodexRow(agent, in: picker, row: row) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure {
                self.report(self.switchFailure(failure, choice: picker.rows.indices.contains(row) ? picker.rows[row].label : nil))
                self.poll()
                return
            }
            guard let step else { return }
            self.followCodex(step, shown: shown, applied: applied)
        }
    }

    /// Esc in Codex until its box is back.
    private func closeCodexPicker() {
        guard let agent, let remote = context.remote else { return }
        beginSwitch()
        Task { [weak self] in
            try? await BlockingWork.run(priority: .userInitiated) { try remote.closeCodexPicker(agent) }
            guard let self else { return }
            self.endSwitch()
            self.poll()
        }
    }

    /// Shift+Tab, as at the desk: Codex cycles Default and Plan.
    private func setCodexPlan(_ on: Bool) {
        guard let agent, let remote = context.remote, !busy else { return }
        beginSwitch()
        Task { [weak self] in
            var footer: CodexScreens.Footer?
            var failure: Error?
            do {
                footer = try await BlockingWork.run(priority: .userInitiated) { try remote.setCodexPlan(agent, on: on) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure { self.report(self.switchFailure(failure)) }
            if let footer { self.noteCodexFooter(footer) }
            self.poll()
        }
    }

    // MARK: - A running Grok Build or Antigravity CLI: its own keys and pickers

    /// Permissions, Model and Effort for a running Grok Build or Antigravity
    /// CLI. What it runs is read off its screen when the menu opens.
    private func agentLiveControls(for agent: HerdrAgent) -> UIMenuElement {
        UIDeferredMenuElement.uncached { [weak self] completion in
            guard let self, let remote = self.context.remote else { return completion([]) }
            Task { [weak self] in
                let look = try? await BlockingWork.run(priority: .userInitiated) { try remote.liveLook(agent) }
                guard let self else { return completion([]) }
                if let look = look ?? nil { self.noteLiveLook(look) }
                completion([self.agentLiveMenu(for: self.agent ?? agent)])
            }
        }
    }

    private func agentLiveMenu(for agent: HerdrAgent) -> UIMenu {
        let kind = context.kind
        let idle = agent.status.acceptsPrompt
        // Grok Build's box, and its mode on it, stay while it works; the
        // Antigravity CLI's footer then shows its progress instead.
        let modeOpen = kind == .grok ? agent.status != .blocked : idle
        let waiting = MuxviewL10n.format("agent_live_switch_idle_only", kind.displayName)
        let mode = liveLook?.mode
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
        )
        permissions.subtitle = mode.map(AgentSettingsCopy.modeTitle)
        let effortNow = liveLook?.effort.map(AgentSettingsCopy.effortTitle)
        let now = [liveLook?.model, effortNow].compactMap { $0 }.joined(separator: " · ")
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

    /// Reads what the screen says the agent runs; `tries` past 1 waits for
    /// a picker to close.
    private func refreshLiveLook(tries: Int = 1) {
        guard let agent, let remote = context.remote, tries > 1 || !readingLiveLook else { return }
        readingLiveLook = true
        liveLookAsked = true
        Task { [weak self] in
            let look = try? await BlockingWork.run(priority: .utility) { try remote.liveLook(agent, tries: tries) }
            self?.readingLiveLook = false
            guard let self, let look = look ?? nil else { return }
            self.noteLiveLook(look)
        }
    }

    private func noteLiveLook(_ look: AgentLiveLook) {
        guard look != liveLook else { return }
        liveLook = look
        updateSubtitle()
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
        guard agent != nil, context.remote != nil, !busy else { return }
        let file = context.kind.liveModeSaves(from: liveLook?.mode, to: mode)
        confirmSaves(in: file, with: "Shift+Tab") { [weak self] in
            guard let self, let agent = self.agent, let remote = self.context.remote, !self.busy else { return }
            self.beginSwitch()
            Task { [weak self] in
                var look: AgentLiveLook?
                var failure: Error?
                do {
                    look = try await BlockingWork.run(priority: .userInitiated) { try remote.setLiveMode(agent, to: mode) }
                } catch {
                    failure = error
                }
                guard let self else { return }
                self.endSwitch()
                if let failure {
                    self.report(self.switchFailure(failure, choice: AgentSettingsCopy.modeTitle(mode)))
                }
                if let look { self.noteLiveLook(look) } else { self.refreshLiveLook(tries: 6) }
                self.poll()
            }
        }
    }

    /// The agent's `/model` or `/effort`: its steps show one after another
    /// in its words, picked as at the desk.
    private func openLivePicker(_ choice: AgentLiveChoice) {
        guard agent != nil, context.remote != nil, !busy else { return }
        confirmSaves(in: context.kind.liveSwitchSaves(.model), with: choice == .effort ? "/effort" : "/model") { [weak self] in
            guard let self, let agent = self.agent, let remote = self.context.remote, !self.busy else { return }
            self.beginSwitch()
            Task { [weak self] in
                var step: AgentLiveStep?
                var failure: Error?
                do {
                    step = try await BlockingWork.run(priority: .userInitiated) { try remote.openLivePicker(agent, for: choice) }
                } catch {
                    failure = error
                }
                guard let self else { return }
                self.endSwitch()
                if let failure {
                    self.report(self.switchFailure(failure))
                    self.poll()
                    return
                }
                guard let step else { return }
                self.presentLiveStep(step)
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
        guard presentedViewController == nil, view.window != nil else {
            closeLivePicker()
            return
        }
        present(sheet, animated: true)
    }

    private func pickLive(row: Int, in step: AgentLiveStep) {
        guard let agent, let remote = context.remote else { return }
        beginSwitch()
        Task { [weak self] in
            var outcome: AgentLiveOutcome?
            var failure: Error?
            do {
                outcome = try await BlockingWork.run(priority: .userInitiated) { try remote.pickLiveRow(agent, in: step, row: row) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure {
                self.report(self.switchFailure(failure))
                self.poll()
                return
            }
            switch outcome {
            case .step(let next):
                self.presentLiveStep(next)
            case .done(let look):
                if let look { self.noteLiveLook(look) } else { self.refreshLiveLook(tries: 6) }
                self.poll()
            case nil:
                break
            }
        }
    }

    /// Esc until the agent's box is back, with Grok Build's command taken
    /// out of it.
    private func closeLivePicker() {
        guard let agent, let remote = context.remote else { return }
        beginSwitch()
        Task { [weak self] in
            try? await BlockingWork.run(priority: .userInitiated) { try remote.closeLivePicker(agent) }
            guard let self else { return }
            self.endSwitch()
            self.poll()
        }
    }

    private func beginSwitch() {
        switching = true
        busy = true
        updateMenu()
        updateBottom()
    }

    private func endSwitch() {
        switching = false
        busy = false
        updateMenu()
        updateBottom()
    }

    /// Shift+Tab until Claude Code's footer shows `mode`, as at the desk.
    private func switchMode(to mode: String) {
        // Asked even when the menu shows it: Claude Code's footer is what counts.
        guard let agent, let remote = context.remote, !busy else { return }
        beginSwitch()
        Task { [weak self] in
            var reached = false
            var failure: Error?
            do {
                reached = try await BlockingWork.run(priority: .userInitiated) { try remote.switchPermissionMode(agent, to: mode) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            if let failure {
                self.report(self.switchFailure(failure))
            } else if reached {
                self.noteFooterMode(mode)
            } else if mode == AgentStartOptions.bypassMode {
                self.offerBypassRestart()
            }
            self.poll()
        }
    }

    private func switchModel(to alias: String) {
        // Asked even when the menu ticks it: the log knows only the last
        // answer's model, and the picker's tick is what counts.
        guard let agent, let remote = context.remote, !busy else { return }
        runPicker(choice: alias, { try remote.switchModel(agent, to: alias) }) { [weak self] effort in
            guard let self else { return }
            self.switchedModel = alias
            // The picker sets the model's own default effort along with it.
            self.switchedEffort = effort
            self.footer = self.footer.map { ClaudeLiveSettings(mode: $0.mode, effort: nil) }
        }
    }

    private func switchEffort(to level: String) {
        guard let agent, let remote = context.remote, !busy else { return }
        runPicker(choice: level, { try remote.switchEffort(agent, to: level) }) { [weak self] effort in
            self?.switchedEffort = effort ?? level
        }
    }

    /// Runs a switch through one of Claude Code's pickers; `applied` notes
    /// what it set once it is done, after Claude Code's question if it asks one.
    private func runPicker(choice: String, _ work: @escaping @Sendable () throws -> ClaudeSwitchOutcome, applied: @escaping (String?) -> Void) {
        beginSwitch()
        Task { [weak self] in
            var outcome: ClaudeSwitchOutcome?
            var failure: Error?
            do {
                outcome = try await BlockingWork.run(priority: .userInitiated, work)
            } catch {
                failure = error
            }
            guard let self else { return }
            self.endSwitch()
            switch outcome {
            case .done(let effort)?:
                self.noteSwitch { applied(effort) }
            case .question(let question, let effort)?:
                self.ask(question) { applied(effort) }
            case nil:
                if let failure { self.report(self.switchFailure(failure, choice: choice)) }
            }
            self.poll()
        }
    }

    private func noteSwitch(_ applied: () -> Void) {
        applied()
        switchedAt = logTranscript?.entries.count ?? 0
        updateSubtitle()
        refreshFooter()
    }

    /// Claude Code's own question before a switch, with its own answers.
    private func ask(_ question: ClaudeScreens.Question, applied: @escaping () -> Void) {
        guard let agent, let remote = context.remote else { return }
        let alert = UIAlertController(title: question.title, message: question.message, preferredStyle: .alert)
        for (index, choice) in question.choices.enumerated() {
            // The last answer is Claude Code's "No, go back".
            let last = index == question.choices.count - 1
            alert.addAction(UIAlertAction(title: choice.label, style: last ? .cancel : .default) { [weak self] _ in
                self?.beginSwitch()
                Task { [weak self] in
                    var failure: Error?
                    do {
                        try await BlockingWork.run(priority: .userInitiated) { try remote.answer(agent, key: choice.key) }
                    } catch {
                        failure = error
                    }
                    guard let self else { return }
                    self.endSwitch()
                    if let failure {
                        self.report(failure)
                    } else if index == 0 {
                        self.noteSwitch(applied)
                    }
                    self.poll()
                }
            })
        }
        alert.view.accessibilityIdentifier = "agent-switch-question"
        present(alert, animated: true)
    }

    /// Claude Code takes Bypass permissions only at start: it can be ended
    /// and started again on the same conversation, as at the desk.
    private func offerBypassRestart() {
        guard let agent else { return }
        guard let sessionId else {
            let alert = UIAlertController(title: nil, message: MuxviewL10n.string("agent_bypass_needs_start"), preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
            present(alert, animated: true)
            return
        }
        // A resumed session keeps its last answer's model but not its effort:
        // the model goes on the command line only when it was switched from
        // here since; the effort is the one the menu shows.
        let options = AgentStartOptions(
            mode: AgentStartOptions.bypassMode,
            effort: shownEffort.flatMap { AgentStartOptions.efforts.contains($0) ? $0 : nil },
            model: switchedModel
        )
        let command = (["claude"] + HerdrCLI.agentArguments(kind: .claude, resume: sessionId, options: options))
            .joined(separator: " ")
        let alert = UIAlertController(
            title: MuxviewL10n.string("agent_bypass_restart_title"),
            message: MuxviewL10n.format("agent_bypass_restart_body", context.hostName, command),
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_restart"), style: .destructive) { [weak self] _ in
            self?.restart(agent, sessionId: sessionId, options: options)
        })
        alert.view.accessibilityIdentifier = "agent-bypass-restart"
        present(alert, animated: true)
    }

    private func restart(_ agent: HerdrAgent, sessionId: String, options: AgentStartOptions) {
        guard let remote = context.remote, !busy else { return }
        let label = String((session?.displayTitle ?? context.kind.displayName).prefix(24))
        beginSwitch()
        Task { [weak self] in
            var started: HerdrAgent?
            var failure: Error?
            do {
                started = try await BlockingWork.run(priority: .userInitiated) {
                    try remote.restart(agent, sessionId: sessionId, options: options, label: label)
                }
            } catch {
                failure = error
            }
            guard let self else { return }
            if let started {
                self.agent = started
                self.noteFooterMode(AgentStartOptions.bypassMode)
            }
            self.endSwitch()
            if let failure { self.report(self.switchFailure(failure)) }
            self.poll()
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
        send.showsActivityIndicator = sendingMessage
        sendButton.configuration = send
        sendButton.accessibilityLabel = MuxviewL10n.string(stops ? "agent_stop" : "agent_send")
        // A file still uploading has no path in the message yet.
        sendButton.isEnabled = !busy && !attachments.uploading && (hasText || stops)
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
        transcriptView?.setBackground(backgroundLines)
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
                separator: " ", notes: shown.activity.notes, progress: endsInCall ? shown.activity.progress : [],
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
        let logged = run?.promptAt ?? (startedWith != nil ? openedAt : nil)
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
    /// whole conversation shows only where Herdr's hook is missing, and the
    /// hook state is read the first time it could matter.
    private func updateScreenHeader() {
        let bare = transcriptView == nil && !mirror.isHidden
        screenHeader.isHidden = !bare
        // A Codex started here is being matched to its log, and read once
        // found; the hook is no answer to that, so it is not offered for the
        // first minute.
        let matching = context.kind == .codex && openedAgentId != nil
            && ProcessInfo.processInfo.systemUptime - openedUptime < 60
        // Grok Build and the Antigravity CLI are tied to their logs through
        // their processes (`AgentProcessSession`); no hook is offered for them,
        // nor in herdr-core or Rex, which have no hooks.
        let hooked = (context.kind == .claude || context.kind == .codex) && agent?.knownByProcess != true
        let offer = bare && agent != nil && !matching && hooked && (integration == .notInstalled || integration == .outdated)
        linkButton.isHidden = !offer
        linkButton.isEnabled = !installingLink
        linkButton.configuration?.showsActivityIndicator = installingLink
        if bare, agent != nil, hooked, !integrationChecked, !checkingIntegration {
            checkIntegration()
        }
    }

    private func checkIntegration() {
        guard let remote = context.remote else { return }
        checkingIntegration = true
        let kind = context.kind
        Task { [weak self] in
            let state = try? await BlockingWork.run(priority: .utility) { try remote.integrationState(kind) }
            guard let self else { return }
            self.checkingIntegration = false
            self.integrationChecked = true
            self.integration = state
            self.updateScreenHeader()
        }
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
            agent: read.agent, title: read.title, entries: entries, run: read.run, queued: read.queued,
            takenBackMessages: read.takenBackMessages, background: read.background, openCalls: read.openCalls
        )
    }

    private var outgoing: [TranscriptView.Outgoing] {
        outbox.messages.map { message in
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
        guard let takenBack else { return read }
        if let id = takenBack.replacedBy, outbox.state(of: id) == nil {
            // The message sent after it is in the log now, in its place.
            self.takenBack = nil
            return read
        }
        guard read.entries.count == takenBack.index + 1, read.entries.last?.text == takenBack.text else {
            // The log moved on.
            self.takenBack = nil
            return read
        }
        return SessionTranscript(
            agent: read.agent, title: read.title, entries: Array(read.entries.dropLast()),
            run: read.run, queued: read.queued, takenBackMessages: read.takenBackMessages,
            background: read.background, openCalls: read.openCalls
        )
    }

    private func show(_ transcript: SessionTranscript, prepended: Int = 0) {
        if case .tool = transcript.entries.last?.kind { endsInCall = true } else { endsInCall = false }
        shownLog = transcript
        placeholder.isHidden = true
        mirror.isHidden = true
        screenHeader.isHidden = true
        screenActivity.isHidden = true
        if let mark = switchedAt, transcript.entries.dropFirst(mark).contains(where: { $0.kind == .assistant }) {
            // An answer since the switch: the log names what it ran at.
            switchedAt = nil
            switchedModel = nil
            switchedEffort = nil
            updateSubtitle()
        }
        if transcript.run != run {
            run = transcript.run
            updateSubtitle()
        }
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
        guard reader.hasEarlier, let remote = context.remote else {
            done?(false)
            return
        }
        loadingEarlier = true
        earlierState = .loading
        let done: (Bool) -> Void = { [weak self] read in
            done?(read)
            guard let self else { return }
            let waiters = self.earlierWaiters
            self.earlierWaiters = []
            for waiter in waiters { waiter(read) }
        }
        let reader = self.reader
        Task { [weak self] in
            let result: Result<AgentLogReader.Earlier?, Error>
            do {
                result = .success(try await BlockingWork.run(priority: .userInitiated) {
                    let run: AgentLogReader.Runner = { try remote.runPacked($0, timeout: 120) }
                    if let query { return try reader.readEarlier(run: run, matching: query) }
                    return try reader.readEarlier(run: run)
                })
            } catch {
                result = .failure(error)
            }
            guard let self else { return }
            self.loadingEarlier = false
            switch result {
            case .success(let earlier?):
                self.earlierState = reader.hasEarlier ? .available : .none
                self.shownVersion = max(self.shownVersion, earlier.version)
                if let read = earlier.transcript {
                    // What points into the conversation moves down with it.
                    self.outbox.shift(userMessages: earlier.userMessages)
                    if let taken = self.takenBack { self.takenBack = (taken.index + earlier.entries, taken.text, taken.replacedBy) }
                    if let mark = self.switchedAt { self.switchedAt = mark + earlier.entries }
                    self.commandOutputs = self.commandOutputs.map { ($0.after + earlier.entries, $0.command, $0.text) }
                    self.logTranscript = read
                    self.render(prepended: earlier.entries)
                }
                done(true)
            case .success(nil):
                // The log begins here, or (for Find) nothing before holds the text.
                self.earlierState = reader.hasEarlier ? .available : .none
                done(false)
            case .failure:
                self.earlierState = .failed
                done(false)
            }
        }
    }

    // MARK: - Follow

    private func poll() {
        guard !polling, !followingClear, let remote = context.remote else { return }
        polling = true
        let lookedAt = Date()
        let home = context.home
        let kind = context.kind
        let wantedId = sessionId
        let openedId = openedAgentId
        let clearedFrom = self.clearedFrom
        let knownSession = session
        let reader = self.reader
        let hasHerdr = remote.liveAllowed
        let readsBox = takeBackAfterStop
        let awaitingNew = newConversationAt
        let startedHere = startedWith != nil || startedAt != nil
        let startedAt = self.startedAt
        let openedAt = self.openedAt
        pollCount += 1
        // The screen's first look follows a /new typed at the desk at once.
        let followNow = pollCount == 1
        // A resting Codex's screen: a picker Herdr reads as idle, work in the
        // background, its footer. Every other poll, every poll while a picker
        // shows, and as soon as a turn ends; not while a switch from here
        // drives one of its pickers.
        let looksAtCodex = kind == .codex && !switching && presentedViewController == nil
            && (pollCount % 2 == 0 || codexAsking || agent?.status == .working)
        // Grok Build's trust question at its start, which Herdr reads as idle.
        let looksAtResting = kind == .grok && !switching && presentedViewController == nil
            && (pollCount % 2 == 0 || restingAsks)
        let findMessage = codexMessageToFind()
        let findSentAt = lastSentAt ?? Date()
        if findMessage != nil { searchedForMessageAt = Date() }
        // Codex's desktop app writes a thread it opens again into a new file;
        // while the session runs, the list of its files is read again now and then.
        let lookAgain = kind == .codex && pollCount % 5 == 0
        // Claude Code's `/btw` panel is on its screen only. Herdr calls the
        // agent working while it is up, when the screen is read anyway; it
        // is looked for at rest too while one shows or was just asked.
        let watchesSide = kind == .claude
            && (sideQuestion != nil || sideAskedAt.map { Date().timeIntervalSince($0) < 30 } == true)
        let knownDiscovered = discoveredSessionId
        let openedUptime = self.openedUptime

        /// Reads what is new in the log; nil outcome when nothing was read.
        @Sendable func readLog(_ parts: [String]) async -> (outcome: AgentLogReader.Outcome?, error: String?, cancelled: Bool) {
            guard !parts.isEmpty else { return (nil, nil, false) }
            do {
                let outcome = try await BlockingWork.run(priority: .userInitiated) {
                    try reader.readMore(parts: parts, run: { try remote.runPacked($0) })
                }
                return (outcome, nil, false)
            } catch is CancellationError {
                return (nil, nil, true)
            } catch {
                return (nil, error.localizedDescription, false)
            }
        }
        // A session whose files are known is read while Herdr is asked about
        // it: on a slow network the two waits overlap instead of adding up.
        let knownParts = knownSession.flatMap { known in
            known.cwd != nil && known.displayTitle != nil && !lookAgain ? known.parts : nil
        } ?? []

        Task { [weak self] in
            async let early = readLog(knownParts)
            // 1. What Herdr says about this session.
            var liveKnown = false
            var herdrMissing = false
            var found: HerdrAgent?
            var dialog = ""
            var layout: AgentDialogLayout?
            var screen = ""
            var box: ClaudeInputBox??
            var look: CodexScreens.Look?
            var restingAsked: Bool?
            var working: ClaudeScreens.Activity?
            var side: ClaudeScreens.SideQuestion?
            var liveSeen: AgentLiveLook?
            var claimed: Set<String> = []
            if hasHerdr, let state = try? await BlockingWork.run(priority: .userInitiated, { try remote.liveState() }) {
                liveKnown = true
                herdrMissing = state == .notInstalled
                if case .running(let listed) = state {
                    // A /new typed at the desk leaves Herdr, without its hook, naming the
                    // session before: this session may be what such a pane runs now, or
                    // no longer what the pane Herdr names for it runs.
                    let agents = kind == .claude
                        ? (try? await BlockingWork.run(priority: .userInitiated) {
                            remote.followClears(home: home, in: listed, force: followNow)
                        }) ?? listed
                        : listed
                    claimed = Set(agents.compactMap { $0.sessionId?.lowercased() })
                    let mine = agents.filter { $0.kind == kind }
                    if let wantedId {
                        found = mine.first { $0.sessionId?.lowercased() == wantedId }
                    }
                    if found == nil, let openedId {
                        // Without the hook Herdr has no session id; the pane is the identity.
                        // After a /new it may still name the session before it.
                        found = mine.first {
                            $0.id == openedId && ($0.sessionId == nil || wantedId == nil || $0.sessionId?.lowercased() == clearedFrom)
                        }
                    }
                }
                if looksAtCodex, let resting = found, resting.status.acceptsPrompt {
                    look = try? await BlockingWork.run(priority: .userInitiated) { try remote.codexScreen(resting) }
                    if let asked = look?.dialog {
                        found = resting.with(status: .blocked)
                        dialog = asked
                    }
                }
                if looksAtResting, let resting = found, resting.status.acceptsPrompt {
                    let shown = (try? await BlockingWork.run(priority: .userInitiated) { try remote.screen(resting) }) ?? ""
                    let asked = AgentScreens.idleDialog(kind: kind, screen: shown)
                    restingAsked = asked != nil
                    liveSeen = AgentRemote.liveLook(kind: kind, screen: shown)
                    if let asked {
                        found = resting.with(status: .blocked)
                        dialog = asked
                    }
                }
                if let found {
                    if found.status == .working {
                        // The working line over the box ("✽ Processing… (2m 5s · ↓ 9.2k
                        // tokens)", Codex's "• Working (12s • esc to interrupt)") and
                        // the tip under it are on the screen only.
                        if kind == .claude {
                            // With its colours: they tell the steps under way over
                            // the working line from calls that have ended.
                            let coloured = (try? await BlockingWork.run(priority: .userInitiated) { try remote.ansiScreen(found) }) ?? ""
                            let shown = ClaudeInputBox.plainText(screen: coloured)
                            working = ClaudeScreens.activity(ansiScreen: coloured)
                            side = ClaudeScreens.sideQuestion(screen: shown)
                            liveSeen = AgentRemote.liveLook(kind: kind, screen: shown)
                        } else {
                            let shown = (try? await BlockingWork.run(priority: .userInitiated) { try remote.screen(found) }) ?? ""
                            working = AgentScreens.activity(kind: kind, screen: shown)
                            liveSeen = AgentRemote.liveLook(kind: kind, screen: shown)
                        }
                    } else if watchesSide, found.status.acceptsPrompt {
                        let shown = (try? await BlockingWork.run(priority: .userInitiated) { try remote.screen(found) }) ?? ""
                        side = ClaudeScreens.sideQuestion(screen: shown)
                    }
                    if found.status == .blocked, dialog.isEmpty {
                        let read = try? await BlockingWork.run(priority: .userInitiated) { try remote.dialogRead(found) }
                        dialog = read?.text ?? ""
                        layout = read?.layout
                    }
                    // A new conversation's screen is Codex's welcome; its log comes with the first message.
                    if wantedId == nil, knownSession == nil, awaitingNew == nil {
                        screen = (try? await BlockingWork.run(priority: .userInitiated) { try remote.screen(found) }) ?? ""
                    }
                    if readsBox, found.status.acceptsPrompt {
                        box = try? await BlockingWork.run(priority: .userInitiated) { try remote.inputBox(found) }
                    }
                }
                if side != nil, working == nil, let current = found, current.status == .working {
                    // Only the panel is up: the turn before it ended, and Claude
                    // Code waits there as it does at its prompt.
                    found = current.with(status: .idle)
                }
            }

            // A Codex started here takes no session id and, without Herdr's
            // hook, reports none: its log is the newest one in its folder
            // that no other agent runs. Herdr is then told, as the hook would.
            // After a /new Herdr still names the conversation before it, and
            // the new one is a thread begun since the /new.
            var discovered = knownDiscovered
            if kind == .codex, wantedId == nil, discovered == nil, knownSession == nil,
               let found, found.sessionId == nil || found.sessionId?.lowercased() == clearedFrom, let cwd = found.cwd {
                let minutes = Int(ProcessInfo.processInfo.systemUptime - openedUptime) / 60 + 2
                let others = claimed
                // Only a thread begun since: the /new, or for a Codex started here,
                // since a little before this screen opened (its start comes first).
                // The newest log in the folder may be another conversation.
                // Since Start was tapped, with a few seconds for the clocks: a thread
                // another session began in the same folder a minute before is not this one.
                let bornWithin = awaitingNew.map { Date().timeIntervalSince($0) }
                    ?? startedAt.map { Date().timeIntervalSince($0) + 10 }
                    ?? (startedHere ? Date().timeIntervalSince(openedAt) + Self.startSlack : nil)
                discovered = try? await BlockingWork.run(priority: .userInitiated) {
                    try remote.newCodexSession(home: home, cwd: cwd, withinMinutes: minutes, excluding: others, bornWithin: bornWithin)
                } ?? nil
                if let discovered {
                    // A pane that has a session moves on only with "clear".
                    let source = found.sessionId == nil ? nil : "clear"
                    _ = try? await BlockingWork.run(priority: .utility) {
                        try remote.report(found, kind: kind, sessionId: discovered, startSource: source)
                    }
                }
            }

            // A message sent from here that this conversation's log does not
            // have went to the conversation the pane runs now: after a /new at
            // the desk Herdr still names this one. That one is followed.
            var movedTo: String?
            if let findMessage, let found, let cwd = found.cwd, let current = wantedId {
                let others = claimed.union([current])
                movedTo = try? await BlockingWork.run(priority: .utility) {
                    try remote.codexSessionHolding(
                        home: home, text: findMessage, cwd: cwd, excluding: others, sentAt: findSentAt, withinMinutes: 10
                    )
                } ?? nil
                if let movedTo {
                    _ = try? await BlockingWork.run(priority: .utility) {
                        try remote.report(found, kind: kind, sessionId: movedTo, startSource: "clear")
                    }
                }
            }

            // 2. The log: find it once the agent has written it, then read what is new.
            // A log found before its first message has no folder or title
            // yet (a session started here); it is read again until it has.
            var session = knownSession
            let unfinished = session.map { $0.cwd == nil || $0.displayTitle == nil } ?? true
            // After a /new Herdr may still name the conversation before it: not this one.
            let named = found?.sessionId?.lowercased()
            let liveId = named == clearedFrom ? nil : named
            if let id = liveId ?? wantedId ?? discovered, unfinished || (found != nil && lookAgain),
               let fresh = try? await BlockingWork.run(priority: .userInitiated, { try remote.session(home: home, id: id) }) {
                if let known = session, fresh.parts == known.parts, !unfinished {
                    // Same files; the list's details stay.
                } else {
                    session = fresh
                }
            }
            let parts = session?.parts ?? []
            var read = await early
            if parts != knownParts {
                // The session's files were found or changed meanwhile.
                read = await readLog(parts)
            }
            if read.cancelled { return }
            let outcome = read.outcome
            let readError = read.error
            var transcript: SessionTranscript??
            var readVersion = 0
            if case .read(let read, let version) = outcome {
                transcript = .some(read)
                readVersion = version
            }
            let logMissing = parts.isEmpty || outcome == .missing
            let hasEarlier = reader.hasEarlier

            guard let self else { return }
            self.polling = false
            // Taken before the answer landed: one more look, at once.
            if let landed = self.answerLandedAt, lookedAt <= landed {
                DispatchQueue.main.async { [weak self] in self?.poll() }
            }
            if let movedTo, let found {
                self.show(conversation: movedTo, in: found)
                return
            }
            if let discovered { self.discoveredSessionId = discovered }
            if let session, self.session != session {
                let menuChanges = self.session == nil || self.session?.cwd != session.cwd
                self.session = session
                self.updateTitle()
                // Show in Files and the folder need the session's details.
                if menuChanges { self.updateMenu() }
            }
            if readVersion > 0, readVersion < self.shownVersion {
                // Overtaken by a reading that is already on screen.
                transcript = nil
            } else if readVersion > 0 {
                self.shownVersion = readVersion
            }
            if !self.loadingEarlier {
                // A failed read keeps its "tap to try again" until tapped.
                if !hasEarlier {
                    self.earlierState = .none
                } else if self.earlierState != .failed {
                    self.earlierState = .available
                }
            }
            if liveKnown {
                self.context.herdrMissing = herdrMissing
                // One answer without the agent (Herdr mid-update, a pane that has
                // not reported its session yet) must not take the composer and
                // the keyboard away; the second one in a row is believed.
                // Herdr reports a blocked agent as unknown for 3–4 s now and then
                // (seen ~20 s after a start): for up to 5 s the question stays on
                // screen instead of the composer.
                var flicker = false
                if found?.status == .unknown, self.agent?.status == .blocked {
                    let since = self.blockedUnknownSince ?? Date()
                    self.blockedUnknownSince = since
                    flicker = Date().timeIntervalSince(since) < 5
                } else {
                    self.blockedUnknownSince = nil
                }
                if found == nil, self.agent != nil, self.missedPolls == 0 {
                    self.missedPolls = 1
                } else if flicker {
                    // The question stays as it is.
                } else {
                    self.missedPolls = 0
                    let changed = found != self.agent
                    // A Claude Code that came up (opened, continued, restarted) may
                    // run in another mode than the log's last record: a resumed one
                    // logs its mode only with its next turn. Its footer says.
                    let newPane = found.map { $0.id != self.agent?.id } ?? false
                    self.agent = found
                    self.dialogText = dialog
                    self.dialogLayout = layout
                    if let landed = self.answerLandedAt, lookedAt > landed {
                        self.answerLandedAt = nil
                        self.answerQueued = false
                    }
                    self.sideQuestion = found == nil ? nil : side
                    if side != nil { self.sideAskedAt = nil }
                    if let working {
                        self.screenWorking = (working, Date())
                    } else if found?.status != .working {
                        self.screenWorking = nil
                    }
                    if changed {
                        self.updateTitle()
                        self.updateMenu()
                    }
                    if newPane, kind == .claude, found?.status != .blocked {
                        self.refreshFooter()
                    } else if kind == .codex, !self.codexFooterAsked, found?.status.acceptsPrompt == true {
                        // Opened on a running Codex: its footer names the model as Codex does.
                        self.refreshCodexFooter()
                    } else if changed, found?.status.acceptsPrompt == true, kind == .claude {
                        // A turn ended: Claude Code says what it left running ("2 shells still running").
                        self.refreshFooter(tries: 1)
                    }
                    if let liveSeen, !self.switching {
                        self.noteLiveLook(liveSeen)
                    } else if kind.switchesLive, found?.status.acceptsPrompt == true, changed || !self.liveLookAsked {
                        // Opened on it, or a turn ended: what its screen says it runs now.
                        self.refreshLiveLook()
                    }
                }
            }
            if let look {
                self.codexAsking = look.dialog != nil
                if let count = look.background {
                    // Another count: the list `/ps` gave no longer holds.
                    if count != self.codexBackgroundCommands.count { self.codexBackgroundCommands = [] }
                    self.codexBackground = count
                }
                if let footer = look.footer {
                    if footer == self.lookedCodexFooter, footer != self.codexFresh { self.noteCodexFooter(footer) }
                    self.lookedCodexFooter = footer
                }
            } else if kind == .codex, found == nil || found?.status == .working {
                self.codexAsking = false
            }
            if let restingAsked {
                self.restingAsks = restingAsked
            } else if found == nil || found?.status == .working {
                self.restingAsks = false
            }
            // What was sent from here and is in the log now leaves the outbox.
            // The agent idle over a message that is nowhere counts only on a
            // read that reached the log's end.
            let fresh: SessionTranscript? = transcript ?? nil
            if let fresh { self.logTranscript = fresh }
            let outboxBefore = self.outbox
            if self.sideQuestion != nil {
                // The panel shows the side question sent from here; the log never will.
                for message in self.outbox.messages where ClaudeScreens.isSideQuestion(message.text) {
                    self.outbox.remove(message.id)
                }
            }
            let idle = readError == nil && (self.agent.map { $0.status.acceptsPrompt } ?? true)
            let landed = self.outbox.reconcile(with: self.logTranscript, agentIdle: idle)
            if readError == nil, self.turns.look(status: self.agent?.status, transcript: self.logTranscript, landed: landed) {
                self.context.host.turnFinished()
            }
            if fresh != nil || self.outbox != outboxBefore { self.render() }
            if let transcript {
                if transcript == nil, self.transcriptView == nil {
                    self.placeholder.text = MuxviewL10n.string("agent_no_log")
                }
            } else if self.transcriptView == nil {
                if !screen.isEmpty {
                    // No log to read: show what the agent's terminal shows.
                    self.screenText = screen
                    self.showScreen()
                    self.mirror.isHidden = false
                    self.placeholder.isHidden = true
                } else if let readError {
                    self.placeholder.text = readError
                } else if logMissing, self.mirror.isHidden {
                    self.placeholder.text = MuxviewL10n.string("agent_no_log")
                }
            }
            if let box { self.takeBack(box) }
            if self.watchesBackground, self.pollCount % 2 == 0, self.agent?.status != .blocked {
                self.refreshFooter(tries: 1)
            }
            self.updateBottom()
        }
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
        firstMessage = nil
        busy = true
        sendingMessage = true
        let sentAt = Date()
        let codexCommand = context.kind == .codex && CodexCommandOutput.isCommand(text)
        let commandAt = logTranscript?.entries.count ?? 0
        let id = firstMessageId
        if let id { outbox.setState(.sending, of: id) }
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
            if failure == nil { self.lastSent = text }
            if let failure {
                if (failure as? HerdrError)?.code == HerdrError.agentBlocked {
                    // A question came up first; the message waits for its answer.
                    self.firstMessage = text
                    if let id { self.outbox.setState(.waiting, of: id) }
                } else {
                    // Not sent: it goes back in the field, to send again.
                    if let id { self.outbox.remove(id) }
                    self.firstMessageId = nil
                    self.putBack(text)
                    self.report(self.sendFailure(failure))
                }
            } else {
                // Gone from the outbox while it was sent: the log has it already.
                self.turns.sent(text, outboxId: id, inLog: id.map { self.outbox.state(of: $0) == nil } ?? false)
                if let id {
                    self.firstMessageId = nil
                    if self.outbox.state(of: id) == .sending { self.outbox.setState(.sent, of: id) }
                }
                self.followIfNewConversation(text, agent: agent, sentAt: sentAt)
                if codexCommand { self.readCommandOutput(text, agent: agent, before: before, at: commandAt, sent: id) }
            }
            self.render()
            self.updateBottom()
            self.poll()
        }
    }

    /// Reads what a slash command sent to Codex printed, and shows it in
    /// the conversation where the command went (see `CodexCommandOutput`).
    private func readCommandOutput(_ text: String, agent: HerdrAgent, before: [String]?, at index: Int, sent id: Int?) {
        guard let remote = context.remote else { return }
        let command = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let stop = AgentStopFlag()
        commandRead = stop
        Task { [weak self] in
            let output = try? await BlockingWork.run(priority: .userInitiated) {
                try remote.codexCommandOutput(agent, command: command, before: before, cancelled: { stop.isStopped })
            }
            guard let self, !stop.isStopped else { return }
            if self.commandRead === stop { self.commandRead = nil }
            guard let output else { return }
            // The command shows as the person's message from here on.
            if let id { self.outbox.remove(id) }
            self.commandOutputs.append((index, command, output))
            if command.split(separator: " ").first == "/ps" {
                self.codexBackgroundCommands = CodexCommandOutput.backgroundCommands(output) ?? []
                self.updateActivity()
            }
            let follows = self.transcriptView?.isAtEnd ?? true
            self.render()
            if follows { self.transcriptView?.scrollToEnd(animated: true) }
        }
    }

    /// Claude Code puts a message stopped before its answer back in its own
    /// box; it comes back to the field here, so it can be fixed and sent
    /// again. The box is emptied before the next message goes.
    private func takeBack(_ box: ClaudeInputBox?) {
        takeBackAfterStop = false
        guard let box, !box.isEmpty, field.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        let text: String
        if let lastSent, box.shows(lastSent) {
            text = lastSent
        } else if !box.hasStandIns {
            // Typed at the desk: as close as the screen shows it.
            text = box.text
        } else {
            return
        }
        field.text = text
        fitField()
        if let draftKey { context.setDraft(text, session: draftKey) }
        followCompletion()
        // A message still waiting in Claude Code's queue came back with it,
        // and is no longer on its way.
        for message in outbox.messages where message.state == .queued || message.state == .sent {
            if Self.sameText(message.text, text) { outbox.remove(message.id) }
        }
        if let read = logTranscript, let last = read.entries.last, last.kind == .user, Self.sameText(last.text, text) {
            takenBack = (read.entries.count - 1, last.text, nil)
        }
        render()
    }

    /// A message went out with no outbox to follow it: the next line in the
    /// log is that one, even if it reads the same as the one taken back.
    private func forgetTakenBack() {
        guard takenBack != nil else { return }
        takenBack = nil
        render()
    }

    /// A log line and what was typed, give or take spacing and the tags
    /// Claude Code wraps around some messages.
    private static func sameText(_ logged: String, _ typed: String) -> Bool {
        func squeezed(_ text: String) -> String {
            text.replacingOccurrences(of: #"<[^>\n]*>"#, with: "", options: .regularExpression)
                .unicodeScalars.filter { !CharacterSet.whitespacesAndNewlines.contains($0) }
                .map(String.init).joined()
        }
        return squeezed(logged) == squeezed(typed)
    }

    @objc private func sendTapped() {
        let text = field.text.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty {
            if agent?.status == .working {
                takeBackAfterStop = true
                turns.cancel()
                send(keys: ["esc"])
            }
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
        commandRead?.stop()
        commandRead = nil
        // Codex prints what its own commands (/status, /ps, /diff) show on
        // its screen only: the conversation is read before and after.
        let codexCommand = context.kind == .codex && CodexCommandOutput.isCommand(text)
        let commandAt = logTranscript?.entries.count ?? 0
        // The message leaves the field at once and shows in the conversation,
        // marked as on its way, until the agent writes it into its log; the
        // keyboard stays up for the next one, and it goes back in the field
        // if it is not sent.
        let typed = field.text ?? ""
        let id = readsLog ? outbox.add(text, state: .sending, after: logTranscript) : nil
        lastSentAt = Date()
        // It replaces a message Claude Code took back: that one stays out
        // until this one is in the log.
        if let id { takenBack?.replacedBy = id }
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
                if let id {
                    if self.takenBack?.replacedBy == id { self.takenBack?.replacedBy = nil }
                    self.outbox.remove(id)
                }
                self.putBack(typed)
                // Blocked means a dialog came up first; the poll shows it.
                if (failure as? HerdrError)?.code != HerdrError.agentBlocked { self.report(self.sendFailure(failure)) }
            } else {
                self.lastSent = text
                if self.context.kind == .claude, ClaudeScreens.isSideQuestion(text) {
                    // Answered in Claude Code's panel, beside any turn under way.
                    self.sideAskedAt = Date()
                } else {
                    self.turns.sent(text, outboxId: id, inLog: id.map { self.outbox.state(of: $0) == nil } ?? false)
                }
                if let id {
                    if self.outbox.state(of: id) == .sending { self.outbox.setState(.sent, of: id) }
                } else {
                    self.forgetTakenBack()
                }
                self.followIfNewConversation(text, agent: agent, sentAt: sentAt)
                if codexCommand { self.readCommandOutput(text, agent: agent, before: before, at: commandAt, sent: id) }
            }
            self.render()
            self.updateBottom()
            self.poll()
        }
    }

    // MARK: - /new

    /// `/new`, `/clear` and `/reset` start a new conversation in the same
    /// Claude Code, as at the desk; the tab stays. Once the new log is found
    /// (or Herdr's hook reports it), this screen gives way to that
    /// conversation. The old one stays in the list.
    private func followIfNewConversation(_ text: String, agent: HerdrAgent, sentAt: Date) {
        if context.kind == .codex {
            if CodexNewSession.starts(text) { showNewCodexConversation(in: agent, since: sentAt) }
            return
        }
        if AgentProcessSession.movesOn(context.kind) {
            if AgentProcessSession.startsNew(text, kind: context.kind) { followNewSessionOfProcess(in: agent) }
            return
        }
        guard context.kind == .claude, ClaudeNewSession.starts(text),
              let oldId = sessionId, let oldPath = session?.path, let remote = context.remote
        else { return }
        followingClear = true
        Task { [weak self] in
            var found: String?
            // Claude Code writes the new log at once; a slow link gets a few looks.
            for attempt in 0..<8 {
                if attempt > 0 { try? await Task.sleep(nanoseconds: 750_000_000) }
                guard self != nil else { return }
                found = (try? await BlockingWork.run(priority: .userInitiated) {
                    try remote.sessionAfterClear(agent, oldSessionId: oldId, oldLogPath: oldPath, sentAt: sentAt)
                }) ?? nil
                if found != nil { break }
            }
            guard let self else { return }
            self.followingClear = false
            guard let found else {
                self.poll()
                return
            }
            self.show(conversation: found, in: agent)
        }
    }

    /// Grok Build's `/new`, the Antigravity CLI's `/new` or `/clear`: the
    /// same tab, a new session, which the process names at once (see
    /// `AgentProcessSession`). Once it does, this screen gives way to that
    /// session; the old one stays in the list.
    private func followNewSessionOfProcess(in agent: HerdrAgent) {
        guard let oldId = sessionId ?? agent.sessionId, let remote = context.remote else { return }
        followingClear = true
        Task { [weak self] in
            var found: String?
            for attempt in 0..<10 {
                if attempt > 0 { try? await Task.sleep(nanoseconds: 750_000_000) }
                guard self != nil else { return }
                found = (try? await BlockingWork.run(priority: .userInitiated) {
                    try remote.sessionAfterNew(agent, oldSessionId: oldId)
                }) ?? nil
                if found != nil { break }
            }
            guard let self else { return }
            self.followingClear = false
            guard let found else {
                self.poll()
                return
            }
            self.show(conversation: found, in: agent)
        }
    }

    /// The message sent from here a while ago that this conversation's log
    /// still does not have, to look for in the others (Codex only, at most
    /// every few seconds).
    private func codexMessageToFind() -> String? {
        guard context.kind == .codex, agent != nil, session != nil, let lastSent, let lastSentAt else { return nil }
        let age = Date().timeIntervalSince(lastSentAt)
        guard age > 6, age < 120, Date().timeIntervalSince(searchedForMessageAt ?? .distantPast) > 5 else { return nil }
        let logged = logTranscript?.entries.suffix(30).contains { $0.kind == .user && Self.sameText($0.text, lastSent) } ?? false
        // A slash command never reaches the log; its output is read off the screen.
        return logged || CodexNewSession.starts(lastSent) || CodexCommandOutput.isCommand(lastSent) ? nil : lastSent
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
        let next = AgentSessionViewController(
            context: context, session: nil, agent: agent.running(sessionId: id), clearedFrom: sessionId
        )
        var stack = navigationController.viewControllers
        stack[stack.count - 1] = next
        let fade = CATransition()
        fade.type = .fade
        fade.duration = 0.25
        navigationController.view.layer.add(fade, forKey: nil)
        navigationController.setViewControllers(stack, animated: false)
    }

    /// A message typed into a session whose idle tab XFiles closed: Herdr
    /// reopens the session with the start options, then the message goes.
    private func resumeAndSend(_ text: String) {
        let typed = field.text ?? ""
        firstMessage = text
        firstMessageId = readsLog ? outbox.add(text, state: .waiting, after: logTranscript) : nil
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
            if let id = self.firstMessageId { self.outbox.remove(id) }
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
                let landed = Date()
                self.answerLandedAt = landed
                // Looks that keep failing don't hold the question dimmed for good.
                DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self] in
                    guard let self, self.answerLandedAt == landed else { return }
                    self.answerLandedAt = nil
                    self.answerQueued = false
                    self.updateBottom()
                }
            } else {
                self.answerQueued = false
            }
            if let failure { self.report(failure) }
            if failure == nil, startsFresh, let answered {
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
                // As for a pane a poll finds: its footer says the mode it runs in.
                if running.status != .blocked { self.refreshFooter() }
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
                try await BlockingWork.run(priority: .userInitiated) { try remote.installIntegration(kind) }
            } catch {
                failure = error
            }
            guard let self else { return }
            self.installingLink = false
            if let failure {
                self.report(failure)
            } else {
                self.integration = .current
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
        context.openTerminal(herdrSession: agent.terminalSession)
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
        case (.claude, HerdrError.agentBlocked): MuxviewL10n.string("agent_switch_when_idle")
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
        guard presentedViewController == nil, view.window != nil else { return }
        let alert = UIAlertController(title: nil, message: error.localizedDescription, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
        present(alert, animated: true)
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

    init(title: String, subtitle: String?, opens: Bool = false) {
        super.init(frame: .zero)
        let top = UILabel()
        let headline = UIFont.preferredFont(forTextStyle: .headline)
        let shown = NSMutableAttributedString(string: title, attributes: [.font: headline, .foregroundColor: UIColor.label])
        if opens, let chevron = UIImage(systemName: "chevron.down.circle.fill")?.withTintColor(.tertiaryLabel, renderingMode: .alwaysOriginal) {
            let symbol = NSTextAttachment(image: chevron)
            symbol.bounds = CGRect(x: 0, y: (headline.capHeight - 14) / 2, width: 14, height: 14)
            shown.append(NSAttributedString(string: " "))
            shown.append(NSAttributedString(attachment: symbol))
        }
        top.attributedText = shown
        top.adjustsFontForContentSizeCategory = true
        top.textAlignment = .center
        top.lineBreakMode = .byTruncatingMiddle
        let bottom = UILabel()
        bottom.text = subtitle
        bottom.isHidden = subtitle == nil
        bottom.font = .preferredFont(forTextStyle: .caption1)
        bottom.adjustsFontForContentSizeCategory = true
        bottom.textColor = .secondaryLabel
        bottom.textAlignment = .center
        bottom.lineBreakMode = .byTruncatingTail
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
        accessibilityLabel = [title, subtitle].compactMap { $0 }.joined(separator: ", ")
        if opens {
            accessibilityHint = MuxviewL10n.string("agent_terminal_status")
            accessibilityIdentifier = "agent-title"
            addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
        }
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
/// read when this opens and every 2 s while it is open.
private final class AgentTerminalStatusViewController: UIViewController, UIPopoverPresentationControllerDelegate {
    private let load: () async -> [String]?
    private let label = UILabel()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private var timer: Timer?
    private var loading = false

    init(load: @escaping () async -> [String]?) {
        self.load = load
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        label.numberOfLines = 0
        label.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 12, weight: .regular))
        label.adjustsFontForContentSizeCategory = true
        label.textColor = .secondaryLabel
        label.accessibilityIdentifier = "agent-terminal-status"
        label.translatesAutoresizingMaskIntoConstraints = false
        spinner.translatesAutoresizingMaskIntoConstraints = false
        spinner.startAnimating()
        view.addSubview(label)
        view.addSubview(spinner)
        NSLayoutConstraint.activate([
            label.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 14),
            label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
            label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
            spinner.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            spinner.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 14),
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

    private func refresh() {
        guard !loading else { return }
        loading = true
        Task { [weak self] in
            guard let self else { return }
            let lines = await self.load()
            self.loading = false
            self.spinner.stopAnimating()
            // A dialog up hides the box; what was read last stays.
            guard let lines else {
                if self.label.text == nil { self.label.text = "—" }
                return
            }
            self.label.text = lines.isEmpty ? "—" : lines.joined(separator: "\n")
            let width = min(self.view.window?.windowScene?.screen.bounds.width ?? 390, 560) - 24
            let fit = self.label.sizeThatFits(CGSize(width: width - 32, height: .greatestFiniteMagnitude))
            self.preferredContentSize = CGSize(width: width, height: fit.height + 28)
        }
    }

    func adaptivePresentationStyle(for controller: UIPresentationController, traitCollection: UITraitCollection) -> UIModalPresentationStyle {
        .none
    }
}

/// Set on the main actor, read by work in the background.
private final class AgentStopFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var stopped = false

    func stop() {
        lock.lock()
        stopped = true
        lock.unlock()
    }

    var isStopped: Bool {
        lock.lock()
        defer { lock.unlock() }
        return stopped
    }
}
#endif
