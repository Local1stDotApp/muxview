#if canImport(UIKit)
import UIKit

/// Moves from one open page to the next with the finger: a sideways drag on a
/// page's bar takes the whole page along and brings in its neighbour, the way
/// Safari's address bar moves between tabs. A phone's row and an app's tabs
/// use the same one.
@MainActor
public final class OpenSlide: NSObject {
    /// The page `step` places along from the one given: 1 after it, -1 before it.
    public var neighbour: (OpenPage, Int) -> OpenPage? = { _, _ in nil }
    /// Puts a page's screen into `view`, over its bounds; takes it out again.
    public var place: (OpenPage) -> Void = { _ in }
    public var unplace: (OpenPage) -> Void = { _ in }
    /// The page on screen now.
    public var current: () -> OpenPage? = { nil }
    /// A move started, or brought in another neighbour.
    public var changed: () -> Void = {}
    /// The page is where the person let it go: it becomes the current one.
    public var arrives: (OpenPage) -> Void = { _ in }
    /// The move came to rest; the page that arrived, if one did.
    public var rested: (OpenPage?) -> Void = { _ in }

    /// The pages in view during a move.
    public var moving: [OpenPage] { [move?.from, move?.to].compactMap { $0 } }

    private weak var view: UIView?
    private var move: Move?
    private var settling: UIViewPropertyAnimator?
    private let feedback = UISelectionFeedbackGenerator()
    public let pan = UIPanGestureRecognizer()
    /// Room between two pages while they move.
    private static let gap: CGFloat = 12

    private struct Move {
        let from: OpenPage
        var to: OpenPage?
        /// 1: `to` comes in from the trailing side; -1: from the leading side.
        var direction: CGFloat = 0
    }

    override public init() {
        super.init()
        pan.addTarget(self, action: #selector(panned(_:)))
        pan.delegate = self
        pan.maximumNumberOfTouches = 1
    }

    /// Follows the finger on `view`, which holds the pages' screens. Not a
    /// part of `init`: a controller that made this from its own `view` would
    /// load it, and so make a second one, with the callbacks on the lost one.
    public func attach(to view: UIView) {
        self.view = view
        view.addGestureRecognizer(pan)
    }

    private var width: CGFloat { view?.bounds.width ?? 0 }
    private var towardsTrailing: CGFloat { view?.effectiveUserInterfaceLayoutDirection == .rightToLeft ? -1 : 1 }
    private var step: CGFloat { (width + Self.gap) * towardsTrailing }

    /// Moves to `page` as a flick would.
    public func go(to page: OpenPage, forward: Bool) {
        finish()
        guard let from = current(), from !== page else { return }
        move = Move(from: from, to: page, direction: forward ? 1 : -1)
        from.screen.view.endEditing(true)
        place(page)
        changed()
        shift(by: 0)
        settle(arriving: true, velocity: 0)
    }

    @objc private func panned(_ pan: UIPanGestureRecognizer) {
        let dx = pan.translation(in: view).x
        let velocity = pan.velocity(in: view).x
        switch pan.state {
        case .began:
            finish()
            guard let from = current() else { return }
            move = Move(from: from)
            from.screen.view.endEditing(true)
            feedback.prepare()
        case .changed:
            follow(dx)
        case .ended:
            guard let move else { return }
            // Past a third of the page, or a flick that way.
            let along = -dx * towardsTrailing * move.direction
            let speed = -velocity * towardsTrailing * move.direction
            settle(arriving: (along > width / 3 || speed > 450) && speed > -300, velocity: abs(velocity))
        case .cancelled, .failed:
            settle(arriving: false, velocity: 0)
        default:
            break
        }
    }

    /// The pages follow the finger; at the end of the row the page only gives a little.
    private func follow(_ dx: CGFloat) {
        guard var move else { return }
        let direction: CGFloat = dx * towardsTrailing < 0 ? 1 : -1
        if direction != move.direction {
            if let to = move.to { unplace(to) }
            move.direction = direction
            move.to = neighbour(move.from, Int(direction))
            self.move = move
            if let to = move.to { place(to) }
            changed()
        }
        shift(by: move.to == nil ? dx * 0.25 : dx)
    }

    private func shift(by dx: CGFloat) {
        guard let move else { return }
        move.from.screen.view.transform = CGAffineTransform(translationX: dx, y: 0)
        move.to?.screen.view.transform = CGAffineTransform(translationX: step * move.direction + dx, y: 0)
    }

    private func settle(arriving: Bool, velocity: CGFloat) {
        guard let move else { return }
        let lands = arriving && move.to != nil
        if lands, let to = move.to {
            arrives(to)
            feedback.selectionChanged()
        }
        let away = CGAffineTransform(translationX: step * move.direction * (lands ? -1 : 1), y: 0)
        let spring = UISpringTimingParameters(
            dampingRatio: 1, initialVelocity: CGVector(dx: min(12, velocity / max(1, width)), dy: 0)
        )
        let animator = UIViewPropertyAnimator(duration: 0.32, timingParameters: spring)
        animator.addAnimations {
            move.from.screen.view.transform = lands ? away : .identity
            move.to?.screen.view.transform = lands ? .identity : away
        }
        animator.addCompletion { [weak self] _ in self?.landed(move, lands: lands) }
        settling = animator
        animator.startAnimation()
    }

    private func landed(_ move: Move, lands: Bool) {
        settling = nil
        self.move = nil
        if let gone = lands ? move.from : move.to {
            gone.takePicture()
            unplace(gone)
        }
        if let view, let shown = (lands ? move.to : move.from)?.screen.viewIfLoaded {
            shown.transform = .identity
            shown.frame = view.bounds
        }
        rested(lands ? move.to : nil)
    }

    /// A move still settling ends where it was going; one still under the
    /// finger goes back.
    public func finish() {
        if let settling {
            settling.stopAnimation(false)
            settling.finishAnimation(at: .end)
        } else if let move {
            landed(move, lands: false)
        }
    }
}

extension OpenSlide: UIGestureRecognizerDelegate {
    public func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard let view, let page = current(), neighbour(page, 1) != nil || neighbour(page, -1) != nil else { return false }
        // The screen's very edge goes back.
        let x = touch.location(in: view).x
        guard (towardsTrailing > 0 ? x : width - x) > 20 else { return false }
        return page.takesSwipe(touch.location(in: view), view)
    }

    public func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        let velocity = pan.velocity(in: view)
        return abs(velocity.x) > abs(velocity.y) * 1.2
    }

    /// On the bar the pages move before iOS 26's swipe back anywhere on the
    /// content, and before a scroll under the finger.
    public func gestureRecognizer(
        _ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer
    ) -> Bool {
        other is UIPanGestureRecognizer
    }
}
#endif
