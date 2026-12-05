import Foundation
import MuxviewCore
import MuxviewUI

/// A host the person added: where it is, how to sign in, and the host key
/// they trusted.
struct SavedHost: Codable, Equatable, Sendable {
    var id = UUID().uuidString
    var name: String
    var address: String
    var port = 22
    var user: String
    var password: String
    /// The host key the person trusted, `SHA256:…`; empty until they do.
    var fingerprint = ""
    /// Whether Herdr keeps sessions running there; without it only history shows.
    var herdr = true

    var summary: String { "\(user)@\(address)" + (port == 22 ? "" : ":\(port)") }
}

/// The hosts, in the app's own defaults. An example keeps it simple: a real
/// app would keep the passwords in the Keychain.
final class HostStore {
    private let defaults: UserDefaults
    private static let key = "hosts.v1"

    /// UI tests start from no hosts, in defaults of their own.
    init(arguments: [String] = ProcessInfo.processInfo.arguments) {
        if arguments.contains("-ui-testing"), let testing = UserDefaults(suiteName: "ui-testing") {
            testing.removeObject(forKey: Self.key)
            defaults = testing
        } else {
            defaults = .standard
        }
    }

    func all() -> [SavedHost] {
        guard let data = defaults.data(forKey: Self.key) else { return [] }
        return (try? JSONDecoder().decode([SavedHost].self, from: data)) ?? []
    }

    func save(_ host: SavedHost) {
        let hosts = all().filter { $0.id != host.id } + [host]
        write(hosts.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending })
    }

    func remove(_ host: SavedHost) {
        write(all().filter { $0.id != host.id })
    }

    private func write(_ hosts: [SavedHost]) {
        defaults.set(try? JSONEncoder().encode(hosts), forKey: Self.key)
    }
}

/// What the screens share: the saved hosts, one SSH connection a host while
/// the app runs, and each agent's memory for the run.
@MainActor
final class ExampleModel {
    let store: HostStore
    private var connections: [String: (host: SavedHost, ssh: SSHHost)] = [:]
    private var memories: [String: InMemoryAgentMemory] = [:]

    init(store: HostStore) {
        self.store = store
    }

    /// The host's connection; a host whose settings changed gets a new one.
    func connection(_ host: SavedHost) -> SSHHost {
        if let kept = connections[host.id], kept.host == host { return kept.ssh }
        connections.removeValue(forKey: host.id)?.ssh.close()
        let ssh = SSHHost(host)
        connections[host.id] = (host, ssh)
        return ssh
    }

    func remove(_ host: SavedHost) {
        connections.removeValue(forKey: host.id)?.ssh.close()
        store.remove(host)
    }

    func memory(_ host: SavedHost, _ home: AgentHome) -> InMemoryAgentMemory {
        let key = host.id + "/" + home.kind.rawValue
        if let memory = memories[key] { return memory }
        let memory = InMemoryAgentMemory()
        memories[key] = memory
        return memory
    }
}
