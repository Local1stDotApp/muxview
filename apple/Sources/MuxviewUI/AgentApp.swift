#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One agent's folder on one host, opened as an app: its sessions, projects
/// and setup. History comes from the agent's log files; what runs now comes
/// from Herdr.
@MainActor
public enum AgentApp {
    /// The agent's screens in their own navigation controller, ready to
    /// present full screen. The screens keep `host` while they are open.
    public static func viewController(home: AgentHome, host: any AgentAppHost) -> AgentAppNavigationController {
        MuxviewL10n.appName = host.appName
        let context = AgentContext(home: home, host: host)
        return AgentAppNavigationController(rootViewController: AgentHomeViewController(context: context))
    }
}

/// The agent app's container. Reports its dismissal however it happens, so
/// the app around it never keeps open an agent app that is no longer on screen.
@MainActor
public final class AgentAppNavigationController: UINavigationController {
    public var onDismiss: (() -> Void)?

    override public func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if isBeingDismissed {
            onDismiss?()
        }
    }
}
#endif
