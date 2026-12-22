#if canImport(UIKit)
import UIKit

public extension UIView {
    /// The safe area, less the corner where a window on iPad has its close,
    /// minimise and resize buttons: a bar drawn in the top corner starts beside
    /// them, as a navigation bar does by itself.
    var areaBesideWindowControls: UILayoutGuide {
        guard #available(iOS 26.0, *), UIDevice.current.userInterfaceIdiom == .pad else { return safeAreaLayoutGuide }
        return layoutGuide(for: .safeArea(cornerAdaptation: .horizontal))
    }
}
#endif
