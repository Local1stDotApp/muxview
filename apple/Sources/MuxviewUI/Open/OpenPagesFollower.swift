#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Keeps the marks of the open sessions that are out of sight: a hidden
/// conversation reads nothing itself, so its server is asked once for all of
/// them which agents work and which wait, as the session list does.
@MainActor
public final class OpenPagesFollower {
    /// The pages out of sight now.
    private let hidden: () -> [OpenPage]
    private var timer: Timer?
    private var asking: Set<String> = []
    private var rounds = 0

    public init(hidden: @escaping () -> [OpenPage]) {
        self.hidden = hidden
    }

    public func start() {
        guard timer == nil else { return }
        look()
        timer = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.look() }
        }
    }

    public func stop() {
        timer?.invalidate()
        timer = nil
    }

    private func look() {
        rounds += 1
        // An agent that rests may be asking by its own picker, which only its
        // screen says; read every other time, as the list does.
        let readsScreens = rounds % 2 == 1
        var servers: [String: (remote: AgentRemote, pages: [(OpenPage, AgentContext, HerdrAgent)])] = [:]
        for page in hidden() {
            guard let (context, agent) = page.follows?(), let remote = context.remote, remote.liveAllowed else { continue }
            servers[remote.host.id, default: (remote, [])].pages.append((page, context, agent))
        }
        for (id, server) in servers where !asking.contains(id) {
            asking.insert(id)
            let remote = server.remote
            let ids = Set(server.pages.map(\.2.id))
            Task { [weak self] in
                let answer = try? await BlockingWork.run(priority: .utility) { () -> ([HerdrAgent], Set<String>?)? in
                    guard case .running(let agents) = try remote.liveState() else { return ([], []) }
                    guard readsScreens else { return (agents, nil) }
                    let resting = agents.filter { ids.contains($0.id) && $0.status.acceptsPrompt }
                    let screens = resting.isEmpty ? [:] : try remote.restingScreens(of: resting)
                    return (agents, Set(screens.filter(\.value.asking).keys))
                }
                guard let self else { return }
                self.asking.remove(id)
                guard let (agents, pickers) = answer ?? nil else { return }
                if let pickers { self.pickers[id] = pickers }
                let still = self.hidden()
                for (page, _, agent) in server.pages where still.contains(where: { $0 === page }) {
                    page.onLiveAgent?(agents.first { $0.id == agent.id }, self.pickers[id]?.contains(agent.id) == true)
                }
            }
        }
    }

    /// Agents at a picker of their own, by server, as last read.
    private var pickers: [String: Set<String>] = [:]
}
#endif
