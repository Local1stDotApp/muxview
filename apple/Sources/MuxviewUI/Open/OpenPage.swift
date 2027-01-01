#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One thing the person has open: a conversation, or a screen of the app
/// around Muxview, such as its terminal. It stays open, and keeps its place,
/// until the person closes it; what shows it (a phone's row, an app's tabs)
/// comes and goes.
@MainActor
public final class OpenPage {
    /// What the page is, for its mark and the shape of its dot.
    public enum Mark: Equatable {
        case agent(AgentKind)
        case terminal
        /// An agent's list.
        case app(AgentKind)
        /// Another screen of the app around, by a system symbol.
        case symbol(String)
    }

    public enum Tone: Equatable, Sendable {
        /// The agent asks something.
        case waiting
        case working
        case idle
    }

    public let screen: UIViewController
    public let mark: Mark
    /// What the page shows, so that opening the same thing again finds it.
    public var key: String
    public var title: String { didSet { if title != oldValue { changed() } } }
    /// Its title in a list that has its server above it already.
    public var shortTitle: String?
    /// Where it is: the server, and the project.
    public var detail: String { didSet { if detail != oldValue { changed() } } }
    /// What it is doing, in words, for its card.
    public var status: String? { didSet { if status != oldValue { changed() } } }
    public var tone: Tone = .idle { didSet { if tone != oldValue { changed() } } }
    /// The same of a conversation's agent, `.blocked` whenever it asks
    /// something; nil while no agent runs it.
    public internal(set) var agentStatus: HerdrAgentStatus? { didSet { if agentStatus != oldValue { changed() } } }
    /// The server it is on, by name: the overview groups by it.
    public var server: String
    /// The same server, by the id its `AgentHost` has.
    public var serverId = ""
    /// The screen is dark whatever the system's style is, as a terminal's.
    public var isDark = false

    /// Whether a sideways drag that starts at this point moves along the row:
    /// on the page's bars, not on its content.
    public var takesSwipe: (_ point: CGPoint, _ view: UIView) -> Bool = { _, _ in false }
    /// The bar at the page's foot that takes the swipe, for the tip about it to sit above.
    public var bar: () -> UIView? = { nil }
    /// Where the newest thing on the page ends, down its screen: the last
    /// words over the message box, a terminal's prompt. Nil: the page is read from its top.
    public var contentEnd: () -> CGFloat? = { nil }
    /// Shows the row's dots in the page's header, or takes them away.
    public var showDots: (OpenDotsView?) -> Void = { _ in }
    /// Shows a way back in the page's header (a phone), or none (a tab).
    public var showBack: ((() -> Void)?) -> Void = { _ in }
    /// The keyboard goes to the page: it was reached by a key.
    public var takeFocus: () -> Void = {}
    /// The person went back to a list or the files.
    public var onLeft: (_ screens: UIViewController?) -> Void = { _ in }
    /// There is nothing left to come back to, such as a terminal whose shell
    /// ended: going back closes the page.
    public var isOver: () -> Bool = { false }
    /// The page is closed for good: whatever runs for it ends.
    public var onClosed: () -> Void = {}
    /// The agent as the server last reported it, while the page is out of sight.
    var onLiveAgent: ((HerdrAgent?, _ asking: Bool) -> Void)?
    /// What the page needs followed while it is out of sight.
    var follows: (() -> (context: AgentContext, agent: HerdrAgent)?)?

    /// The page it was opened from, which its way back shows while it is open.
    public weak var openedFrom: OpenPage?
    /// It was opened from the app's files: its way back shows them.
    public var openedFromFiles = false
    /// The list its way back shows.
    var list: OpenList?

    /// The page as it last looked, for its card in the overview.
    public internal(set) var picture: UIImage?
    /// How far down the picture its newest thing ends, 0 to 1: a card shows the part above.
    private(set) var pictureEnd: CGFloat = 0
    /// Told when what is said about the page changes.
    public var onChange: ((OpenPage) -> Void)?

    public init(screen: UIViewController, mark: Mark, key: String, title: String, detail: String = "", server: String = "") {
        self.screen = screen
        self.mark = mark
        self.key = key
        self.title = title
        self.detail = detail
        self.server = server
    }

    public var isSession: Bool {
        if case .agent = mark { return true }
        return false
    }

    public var isTerminal: Bool { mark == .terminal }

    /// The dot of a page whose agent waits for the person, and of one that works.
    public static var waitingColor: UIColor { OpenColors.waiting }
    public static var workingColor: UIColor { VisualTokens.accent }

    private func changed() { onChange?(self) }

    /// Keeps a picture of the screen as it is now. Only a screen in a window
    /// can be drawn.
    public func takePicture() {
        guard let view = screen.viewIfLoaded, view.window != nil, view.bounds.width > 1, view.bounds.height > 1 else { return }
        let format = UIGraphicsImageRendererFormat()
        // The cards are at most half as wide as a phone's screen, less on a wide one.
        format.scale = view.bounds.width > 600 ? 1 : 1.5
        format.opaque = true
        pictureEnd = contentEnd().map { min(1, max(0, $0 / view.bounds.height)) } ?? 0
        // Whole pixels: one only half covered, as half an iPad's screen ends on, comes out black.
        let whole = { (length: CGFloat) in (length * format.scale).rounded(.down) / format.scale }
        let size = CGSize(width: whole(view.bounds.width), height: whole(view.bounds.height))
        picture = UIGraphicsImageRenderer(size: size, format: format).image { _ in
            view.drawHierarchy(in: view.bounds, afterScreenUpdates: false)
        }
    }

    /// The page in words, for VoiceOver.
    public var spokenName: String {
        var words = [isTerminal ? MuxviewL10n.format("agent_open_terminal_on", title) : title]
        switch tone {
        case .waiting: words.append(MuxviewL10n.string("agent_waiting"))
        case .working: words.append(MuxviewL10n.string("agent_working"))
        case .idle: break
        }
        return words.joined(separator: ", ")
    }
}

/// Where the agent screens open a conversation: a phone's row of open pages,
/// or the tabs of the app around them.
@MainActor
public protocol OpenPages: AnyObject {
    /// Every page open now, in order.
    var pages: [OpenPage] { get }

    /// Shows `page`, opening it when it is not open yet. `presenter` is the
    /// screen the person was on.
    func show(_ page: OpenPage, from presenter: UIViewController?)

    /// Closes `page` for good; an agent goes on in its own terminal.
    func close(_ page: OpenPage)
}
#endif
