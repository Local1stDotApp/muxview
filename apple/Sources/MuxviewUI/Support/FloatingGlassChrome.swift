#if canImport(UIKit)
import UIKit

/// Glass for the screens' floating controls: Liquid Glass on iOS 26 and
/// later, the system's chrome material before. A copy of the parts of XFiles'
/// `FloatingGlassChrome` the agent screens use, so they float the same way
/// inside XFiles: keep the two in step.
@MainActor
enum FloatingGlassChrome {
    /// iOS 26+: content passing under the title bar or a bottom toolbar fades
    /// softly into it. Left `.automatic`, iOS 27.2 draws a hard band with a
    /// hairline under the title once a list scrolls, the fixed title bar the
    /// floating design removes, and nothing under a toolbar.
    static func softenEdges(of scroll: UIScrollView) {
        if #available(iOS 26.0, *) {
            scroll.topEdgeEffect.style = .soft
            scroll.bottomEdgeEffect.style = .soft
        }
    }

    /// A clipped visual-effect view for a capsule or circle of chrome.
    static func makeEffectView(
        cornerRadius: CGFloat,
        interactive: Bool = true
    ) -> UIVisualEffectView {
        let effectView = UIVisualEffectView(effect: makeEffect(interactive: interactive))
        effectView.translatesAutoresizingMaskIntoConstraints = false
        if #available(iOS 26.0, *) {
            // Glass takes its shape from cornerConfiguration. With only layer.cornerRadius, a menu
            // morphing back into this glass left it square for ~1s before the layer radius returned.
            effectView.cornerConfiguration = .corners(radius: .fixed(cornerRadius))
        } else {
            effectView.layer.cornerRadius = cornerRadius
        }
        effectView.clipsToBounds = true
        // Let scroll content show through; the parent adds any soft shadow.
        effectView.backgroundColor = .clear
        return effectView
    }

    /// Liquid Glass on iOS 26+, material blur before.
    static func makeEffect(interactive: Bool = true) -> UIVisualEffect {
        if #available(iOS 26.0, *) {
            let glass = UIGlassEffect(style: .regular)
            glass.isInteractive = interactive
            return glass
        }
        return UIBlurEffect(style: .systemChromeMaterial)
    }

    /// A soft outer shadow for the material before iOS 26. Liquid Glass has depth of its own.
    static func applyLegacyShadowIfNeeded(to layer: CALayer) {
        if #available(iOS 26.0, *) {
            layer.shadowOpacity = 0
            return
        }
        layer.shadowColor = UIColor.black.cgColor
        layer.shadowOpacity = 0.12
        layer.shadowOffset = CGSize(width: 0, height: 2)
        layer.shadowRadius = 8
        layer.masksToBounds = false
    }

    /// Which physical side the system's vertical bar runs down (an iPhone
    /// Duo), or `nil` where it uses none. Reported even while the bar's strip
    /// is gone, e.g. with the status bar hidden.
    static func verticalBarOnRight(in view: UIView) -> Bool? {
        // `verticalBarEdge` came with the iOS 27.1 SDK (Xcode 27.1, Swift 6.4.1):
        // built with an older Xcode, the app can't see the bar and acts as if
        // there were none.
        #if compiler(>=6.4.1)
        guard #available(iOS 27.1, *) else { return nil }
        let edge = view.traitCollection.verticalBarEdge
        guard edge != .unspecified else { return nil }
        // The bar follows the hardware: its inset, when there is one, names the side.
        let insets = view.safeAreaInsets
        if insets.left != insets.right { return insets.right > insets.left }
        let rtl = view.effectiveUserInterfaceLayoutDirection == .rightToLeft
        return (edge == .trailing) != rtl
        #else
        return nil
        #endif
    }
}
#endif
