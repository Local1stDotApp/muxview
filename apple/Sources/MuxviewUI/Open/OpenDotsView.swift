#if canImport(UIKit)
import UIKit

/// The row of open pages as dots, in a page's header: circles for sessions,
/// squares for terminals, orange for one that waits, the accent for one at
/// work. A tap shows everything open.
@MainActor
public final class OpenDotsView: UIControl {
    public static let height: CGFloat = 20

    private struct Dot: Equatable {
        var square: Bool
        var tone: OpenPage.Tone
        var current: Bool
    }

    private var dots: [Dot] = []
    private var dark = false
    /// The dots shown at once, where they have room; a longer row shows the
    /// ones around the current.
    private static let most = 9

    public init() {
        super.init(frame: .zero)
        isAccessibilityElement = true
        accessibilityTraits = .button
        accessibilityIdentifier = "open-dots"
        isOpaque = false
        backgroundColor = .clear
        contentMode = .redraw
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (view: OpenDotsView, _: UITraitCollection) in
            view.setNeedsDisplay()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// `dark`: on a terminal's black.
    func update(pages: [OpenPage], current: OpenPage?, dark: Bool) {
        let waiting = pages.count { $0.tone == .waiting }
        var said = [MuxviewL10n.plural("agent_open_count", count: pages.count)]
        if waiting > 0 { said.append(MuxviewL10n.plural("agent_open_waiting", count: waiting)) }
        accessibilityLabel = MuxviewL10n.string("agent_open_show_all")
        accessibilityValue = said.joined(separator: ", ")
        let next = pages.map { Dot(square: !$0.isSession, tone: $0.tone, current: $0 === current) }
        guard next != dots || dark != self.dark else { return }
        dots = next
        self.dark = dark
        invalidateIntrinsicContentSize()
        setNeedsDisplay()
    }

    private static let side: CGFloat = 7
    private static let currentSide: CGFloat = 9
    private static let gap: CGFloat = 8
    private static let pad: CGFloat = 14

    override public var intrinsicContentSize: CGSize {
        CGSize(width: max(44, Self.width(min(dots.count, Self.most)) + Self.pad * 2), height: Self.height)
    }

    private static func width(_ count: Int) -> CGFloat { CGFloat(count) * (side + gap) - gap }

    /// The dots that fit, with the current one among them.
    private var shown: ArraySlice<Dot> {
        let room = max(1, min(Self.most, Int((bounds.width - Self.gap) / (Self.side + Self.gap))))
        guard dots.count > room else { return dots[...] }
        let index = dots.firstIndex(where: \.current) ?? 0
        let first = min(max(0, index - room / 2), dots.count - room)
        return dots[first..<(first + room)]
    }

    /// Taller to the finger than to the eye.
    override public func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        bounds.insetBy(dx: -4, dy: -12).contains(point)
    }

    override public var isHighlighted: Bool { didSet { alpha = isHighlighted ? 0.5 : 1 } }

    override public func draw(_ rect: CGRect) {
        let dots = shown
        guard !dots.isEmpty else { return }
        let width = Self.width(dots.count)
        let rtl = effectiveUserInterfaceLayoutDirection == .rightToLeft
        var x = (bounds.width - width) / 2 + Self.side / 2
        for dot in rtl ? Array(dots.reversed()) : Array(dots) {
            let side = dot.current ? Self.currentSide : Self.side
            let frame = CGRect(x: x - side / 2, y: bounds.midY - side / 2, width: side, height: side)
            color(dot).setFill()
            Self.shape(frame, square: dot.square).fill()
            if dot.current {
                // A ring marks the one on screen, whatever colour it has.
                color(dot).withAlphaComponent(0.45).setStroke()
                let ring = Self.shape(frame.insetBy(dx: -2.5, dy: -2.5), square: dot.square)
                ring.lineWidth = 1.2
                ring.stroke()
            }
            x += Self.side + Self.gap
        }
    }

    private static func shape(_ frame: CGRect, square: Bool) -> UIBezierPath {
        square ? UIBezierPath(roundedRect: frame, cornerRadius: frame.width * 0.24) : UIBezierPath(ovalIn: frame)
    }

    private func color(_ dot: Dot) -> UIColor {
        let light = dark ? UITraitCollection(userInterfaceStyle: .dark) : traitCollection
        switch dot.tone {
        case .waiting: return OpenColors.waiting
        case .working: return VisualTokens.accent.resolvedColor(with: light)
        case .idle:
            if dot.current { return dark ? .white : UIColor.label.resolvedColor(with: light) }
            return UIColor(red: 0.62, green: 0.60, blue: 0.56, alpha: 1)
        }
    }
}

/// The colours of what is open, beside the shared ones.
enum OpenColors {
    /// #F2711C: something waits for the person.
    static let waiting = UIColor(red: 0.949, green: 0.443, blue: 0.110, alpha: 1)

    static func dot(_ tone: OpenPage.Tone) -> UIColor? {
        switch tone {
        case .waiting: return waiting
        case .working: return VisualTokens.accent
        case .idle: return nil
        }
    }
}
#endif
