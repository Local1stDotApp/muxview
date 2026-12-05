#if canImport(UIKit)
import UIKit

/// An alert with a failure's own words, over whatever is on top.
@MainActor
enum AgentAlert {
    static func show(_ error: Error, from presenter: UIViewController) {
        show(message: error.localizedDescription, from: presenter)
    }

    static func show(message: String, from presenter: UIViewController) {
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
        var top = presenter
        while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
        top.present(alert, animated: true)
    }
}

/// A spinner for a row whose tap started network work.
@MainActor
enum AgentRowSpinner {
    static func view() -> UIActivityIndicatorView {
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.startAnimating()
        return spinner
    }
}
#endif
