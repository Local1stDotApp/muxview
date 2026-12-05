import Foundation
import MuxviewCore
import MuxviewUI

/// What this app puts around the agent screens: memory for the run, and the
/// agent's files over SSH. It has no file browser, viewer, terminal or Herdr
/// guide, so the screens leave those out and open the agent's text files on
/// a page of their own.
@MainActor
final class ExampleAppHost: AgentAppHost {
    let appName = "Muxview"
    let remote: AgentRemote?
    let memory: any AgentMemory
    let files: any AgentFiles
    private let onClose: () -> Void

    init(ssh: SSHHost, remote: AgentRemote, home: AgentHome, memory: any AgentMemory, onClose: @escaping () -> Void) {
        self.remote = remote
        self.memory = memory
        self.onClose = onClose
        files = ShellAgentFiles(ssh: ssh, home: home.path)
    }

    func close() {
        onClose()
    }
}

/// The agent's files, as shell commands on the host's connection. There is
/// no Recycle Bin: the screens ask before a delete, which is for good.
@MainActor
final class ShellAgentFiles: AgentFiles {
    private let ssh: SSHHost
    private let home: String

    init(ssh: SSHHost, home: String) {
        self.ssh = ssh
        self.home = home
    }

    func exists(_ path: String) async throws -> Bool {
        let file = shellQuote(path)
        return try await shell("test -e \(file) || test -L \(file)").status == 0
    }

    func modifiedAt(_ path: String) async throws -> Date? {
        let file = shellQuote(path)
        // GNU stat, then BSD stat for a Mac.
        let output = try await shell("stat -c %Y \(file) 2>/dev/null || stat -f %m \(file) 2>/dev/null")
        guard output.status == 0, let seconds = TimeInterval(output.text.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            return nil
        }
        return Date(timeIntervalSince1970: seconds)
    }

    func read(_ path: String, limit: Int) async throws -> Data? {
        let file = shellQuote(path)
        // 3: not there. 4: larger than the screens edit.
        let output = try await shell("[ -e \(file) ] || exit 3; size=$(wc -c < \(file)) || exit 1; [ $size -le \(limit) ] || exit 4; cat \(file)")
        switch output.status {
        case 3: return nil
        case 4: throw SSHFailure("\(Self.name(path)) is too large to edit here.")
        default:
            try output.check()
            return output.stdout
        }
    }

    func write(_ data: Data, folder: String, name: String, makeFolder: Bool) async throws {
        let target = shellQuote(folder.hasSuffix("/") ? folder + name : folder + "/" + name)
        var script = "[ -d \(shellQuote(folder)) ] || exit 3; "
        if makeFolder {
            // Made only inside the agent's folder, as the screens ask.
            guard folder == home || folder.hasPrefix(home + "/") else { throw SSHFailure("\(folder) is not there.") }
            script = "mkdir -p \(shellQuote(folder)) || exit 1; "
        }
        let output = try await shell(script + "cat > \(target)", stdin: data)
        if output.status == 3 { throw SSHFailure("\(folder) is not there.") }
        try output.check()
    }

    func rename(_ path: String, to name: String) async throws -> String {
        let parent = path.hasSuffix("/") ? String(path.dropLast()) : path
        let target = String(parent[..<(parent.lastIndex(of: "/") ?? parent.startIndex)]) + "/" + name
        // 3: something already has the new name; mv would replace it.
        let output = try await shell("[ -e \(shellQuote(target)) ] && exit 3; mv -- \(shellQuote(path)) \(shellQuote(target))")
        if output.status == 3 { throw SSHFailure("\(name) is already there.") }
        try output.check()
        return target
    }

    func trash(_ path: String, permanently: Bool) async throws {
        // rm -r removes a link itself, never what it points at.
        try await shell("rm -rf -- \(shellQuote(path))").check()
    }

    private func shell(_ script: String, stdin: Data? = nil) async throws -> SSHHost.Output {
        let ssh = self.ssh
        return try await Task.detached { try ssh.run(posixShell(script), stdin: stdin) }.value
    }

    private static func name(_ path: String) -> String {
        path.split(separator: "/").last.map(String.init) ?? path
    }
}
