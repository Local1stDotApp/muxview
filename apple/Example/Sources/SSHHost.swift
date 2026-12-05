import CryptoKit
import Foundation
import MuxviewCore
import NIOConcurrencyHelpers
import NIOCore
import NIOPosix
import NIOSSH

/// The host showed a key the person has not trusted (none yet, or another one).
struct UnknownHostKey: Error {
    /// `SHA256:…`, as `ssh-keygen -lf` prints it.
    let fingerprint: String
    /// The key's type, such as `ssh-ed25519`.
    let type: String
}

struct SSHFailure: LocalizedError {
    let errorDescription: String?

    init(_ message: String) {
        errorDescription = message
    }
}

/// One host as an `AgentHost`, over one SSH connection (SwiftNIO SSH): a
/// password sign-in, and the host key pinned to the one the person trusted.
/// The agent's files go over the same connection with `cat`, `mv` and `rm`,
/// so the host needs nothing beyond a POSIX shell. Every call blocks until
/// the host answers; MuxviewUI makes them off the main actor, and SwiftNIO
/// answers on threads of its own.
final class SSHHost: AgentHost, @unchecked Sendable {
    let id: String
    let name: String
    let usesHerdr: Bool
    private let address: String
    private let port: Int
    private let user: String
    private let password: String
    private let trusted: String

    private let lock = NIOLock()
    private var session: Session?

    /// A live connection, and what its sign-in found out.
    private struct Session {
        let channel: Channel
        /// The host's key, when it was not the trusted one.
        let rejected: NIOLockedValueBox<UnknownHostKey?>
        /// The host turned the password down, or takes none.
        let refused: NIOLockedValueBox<Bool>
    }

    /// What a command printed, and how it ended.
    struct Output: Sendable {
        var stdout = Data()
        var stderr = Data()
        var status = -1

        var text: String { String(decoding: stdout, as: UTF8.self) }

        /// Fails with what the command said on stderr, unless it succeeded.
        func check() throws {
            guard status != 0 else { return }
            let said = String(decoding: stderr, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            throw SSHFailure(said.isEmpty ? "The command ended with status \(status)." : said)
        }
    }

    init(_ host: SavedHost) {
        id = host.id
        name = host.name
        usesHerdr = host.herdr
        address = host.address
        port = host.port
        user = host.user
        password = host.password
        trusted = host.fingerprint
    }

    deinit {
        session?.channel.close(promise: nil)
    }

    func close() {
        lock.withLock {
            session?.channel.close(promise: nil)
            session = nil
        }
    }

    // MARK: - AgentHost

    func exec(_ command: String, timeout: TimeInterval) throws -> Data {
        try run(command, timeout: timeout).stdout
    }

    func withFiles<T>(_ body: (any AgentHostFiles) throws -> T) throws -> T {
        try body(ShellFiles(host: self))
    }

    // MARK: - Commands

    /// Runs `command` through the login's shell, with `stdin` as its input. A
    /// connection that died while the app was away is replaced once.
    func run(_ command: String, stdin: Data? = nil, timeout: TimeInterval = 25) throws -> Output {
        try Task.checkCancellation()
        let first = try connect()
        do {
            return try run(command, stdin: stdin, timeout: timeout, on: first)
        } catch {
            guard !(error is CancellationError), !(error is UnknownHostKey), !first.channel.isActive else { throw error }
            drop(first)
            return try run(command, stdin: stdin, timeout: timeout, on: try connect())
        }
    }

    private func run(_ command: String, stdin: Data?, timeout: TimeInterval, on session: Session) throws -> Output {
        let connection = session.channel
        let loop = connection.eventLoop
        let done = loop.makePromise(of: Output.self)
        let opened: EventLoopFuture<Channel> = loop.flatSubmit {
            let child = loop.makePromise(of: Channel.self)
            do {
                let ssh = try connection.pipeline.syncOperations.handler(type: NIOSSHHandler.self)
                ssh.createChannel(child, channelType: .session) { channel, type in
                    guard type == .session else {
                        return channel.eventLoop.makeFailedFuture(SSHFailure("The host opened the wrong kind of channel."))
                    }
                    // The host's end of output comes as a half-close, and the exit status after it.
                    return channel.setOption(ChannelOptions.allowRemoteHalfClosure, value: true).flatMap {
                        channel.eventLoop.makeCompletedFuture {
                            try channel.pipeline.syncOperations.addHandler(
                                ExecHandler(command: command, stdin: stdin, done: done)
                            )
                        }
                    }
                }
            } catch {
                child.fail(error)
            }
            return child.futureResult
        }
        // Past the time limit the command's channel closes, or the whole
        // connection while the host has not even opened one.
        let timedOut = NIOLockedValueBox(false)
        let running = NIOLockedValueBox<Channel?>(nil)
        let timer = loop.scheduleTask(in: .milliseconds(Int64(timeout * 1000))) {
            timedOut.withLockedValue { $0 = true }
            (running.withLockedValue { $0 } ?? connection).close(promise: nil)
        }
        defer { timer.cancel() }
        let late = SSHFailure("\(name) didn't answer within \(Int(timeout)) seconds.")
        do {
            let child = try opened.wait()
            running.withLockedValue { $0 = child }
        } catch {
            done.fail(error)
            if let key = session.rejected.withLockedValue({ $0 }) { throw key }
            if session.refused.withLockedValue({ $0 }) {
                throw SSHFailure("\(user) couldn't sign in to \(name): the password was wrong, or the host takes none.")
            }
            if timedOut.withLockedValue({ $0 }) { throw late }
            throw SSHFailure("Couldn't open a session on \(name): \(error)")
        }
        let output = try done.futureResult.wait()
        if timedOut.withLockedValue({ $0 }) { throw late }
        return output
    }

    // MARK: - Connection

    private func connect() throws -> Session {
        try lock.withLock {
            if let session, session.channel.isActive { return session }
            let rejected = NIOLockedValueBox<UnknownHostKey?>(nil)
            let refused = NIOLockedValueBox(false)
            let (user, password, trusted) = (self.user, self.password, self.trusted)
            let bootstrap = ClientBootstrap(group: MultiThreadedEventLoopGroup.singleton)
                .connectTimeout(.seconds(10))
                .channelOption(ChannelOptions.socketOption(.tcp_nodelay), value: 1)
                .channelInitializer { channel in
                    channel.eventLoop.makeCompletedFuture {
                        let client = SSHClientConfiguration(
                            userAuthDelegate: PasswordLogin(user: user, password: password, refused: refused),
                            serverAuthDelegate: HostKeyCheck(trusted: trusted, rejected: rejected)
                        )
                        try channel.pipeline.syncOperations.addHandler(
                            NIOSSHHandler(role: .client(client), allocator: channel.allocator, inboundChildChannelInitializer: nil)
                        )
                    }
                }
            let channel: Channel
            do {
                channel = try bootstrap.connect(host: address, port: port).wait()
            } catch {
                throw SSHFailure("Couldn't reach \(address) on port \(port): \(error)")
            }
            let fresh = Session(channel: channel, rejected: rejected, refused: refused)
            session = fresh
            return fresh
        }
    }

    private func drop(_ stale: Session) {
        lock.withLock {
            if session?.channel === stale.channel { session = nil }
        }
        stale.channel.close(promise: nil)
    }

    /// The fingerprint `ssh-keygen -lf` prints for `key`: SHA-256 of its bytes.
    static func describe(_ key: NIOSSHPublicKey) -> UnknownHostKey {
        // "ssh-ed25519 AAAAC3Nza…": the type, then the key's bytes in base64.
        let parts = String(openSSHPublicKey: key).split(separator: " ")
        let bytes = parts.count > 1 ? Data(base64Encoded: String(parts[1])) ?? Data() : Data()
        let digest = Data(SHA256.hash(data: bytes)).base64EncodedString().replacingOccurrences(of: "=", with: "")
        return UnknownHostKey(fingerprint: "SHA256:" + digest, type: parts.first.map(String.init) ?? "")
    }
}

/// `text` as one word for `sh`.
func shellQuote(_ text: String) -> String {
    "'" + text.replacingOccurrences(of: "'", with: "'\\''", options: .literal) + "'"
}

/// `script` run by `/bin/sh`, whatever the login's shell is (fish reads no POSIX).
func posixShell(_ script: String) -> String {
    "exec /bin/sh -c " + shellQuote(script)
}

/// Offers the password once; after that, or when the host takes none, nothing.
private final class PasswordLogin: NIOSSHClientUserAuthenticationDelegate, @unchecked Sendable {
    private let user: String
    private let password: String
    private let refused: NIOLockedValueBox<Bool>
    private var offered = false

    init(user: String, password: String, refused: NIOLockedValueBox<Bool>) {
        self.user = user
        self.password = password
        self.refused = refused
    }

    func nextAuthenticationType(
        availableMethods: NIOSSHAvailableUserAuthenticationMethods,
        nextChallengePromise: EventLoopPromise<NIOSSHUserAuthenticationOffer?>
    ) {
        guard !offered, availableMethods.contains(.password) else {
            refused.withLockedValue { $0 = true }
            nextChallengePromise.succeed(nil)
            return
        }
        offered = true
        nextChallengePromise.succeed(
            NIOSSHUserAuthenticationOffer(username: user, serviceName: "", offer: .password(.init(password: password)))
        )
    }
}

/// Lets the connection on only with the host key the person trusted.
private final class HostKeyCheck: NIOSSHClientServerAuthenticationDelegate, @unchecked Sendable {
    private let trusted: String
    private let rejected: NIOLockedValueBox<UnknownHostKey?>

    init(trusted: String, rejected: NIOLockedValueBox<UnknownHostKey?>) {
        self.trusted = trusted
        self.rejected = rejected
    }

    func validateHostKey(hostKey: NIOSSHPublicKey, validationCompletePromise: EventLoopPromise<Void>) {
        let key = SSHHost.describe(hostKey)
        if !trusted.isEmpty, key.fingerprint == trusted {
            validationCompletePromise.succeed(())
        } else {
            rejected.withLockedValue { $0 = key }
            validationCompletePromise.fail(key)
        }
    }
}

/// One command on a channel of its own: sends it, gives it `stdin` and the
/// end of input, and keeps what it prints and how it exits.
private final class ExecHandler: ChannelDuplexHandler {
    typealias InboundIn = SSHChannelData
    typealias InboundOut = ByteBuffer
    typealias OutboundIn = ByteBuffer
    typealias OutboundOut = SSHChannelData

    private let command: String
    private let stdin: Data?
    private let done: EventLoopPromise<SSHHost.Output>
    private var output = SSHHost.Output()

    init(command: String, stdin: Data?, done: EventLoopPromise<SSHHost.Output>) {
        self.command = command
        self.stdin = stdin
        self.done = done
    }

    func channelActive(context: ChannelHandlerContext) {
        let request = SSHChannelRequestEvent.ExecRequest(command: command, wantReply: true)
        context.triggerUserOutboundEvent(request, promise: nil)
        context.fireChannelActive()
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        switch event {
        case is ChannelSuccessEvent:
            // The command runs: its input, then the end of it.
            if let stdin, !stdin.isEmpty {
                var buffer = context.channel.allocator.buffer(capacity: stdin.count)
                buffer.writeBytes(stdin)
                context.write(wrapOutboundOut(SSHChannelData(type: .channel, data: .byteBuffer(buffer))), promise: nil)
            }
            context.flush()
            context.close(mode: .output, promise: nil)
        case is ChannelFailureEvent:
            done.fail(SSHFailure("The host refused to run the command."))
            context.close(promise: nil)
        case let status as SSHChannelRequestEvent.ExitStatus:
            output.status = status.exitStatus
        default:
            context.fireUserInboundEventTriggered(event)
        }
    }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let message = unwrapInboundIn(data)
        guard case .byteBuffer(var bytes) = message.data, let chunk = bytes.readBytes(length: bytes.readableBytes) else { return }
        switch message.type {
        case .channel: output.stdout.append(contentsOf: chunk)
        case .stdErr: output.stderr.append(contentsOf: chunk)
        default: break
        }
    }

    func channelInactive(context: ChannelHandlerContext) {
        done.succeed(output)
        context.fireChannelInactive()
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) {
        done.fail(error)
        context.close(promise: nil)
    }
}

/// The few file operations an attachment upload needs, as shell commands.
private struct ShellFiles: AgentHostFiles {
    let host: SSHHost

    func directoryExists(_ path: String) -> Bool {
        (try? host.run(posixShell("test -d \(shellQuote(path))")).status) == 0
    }

    func homeDirectory() throws -> String {
        let home = try host.run(posixShell(#"printf %s "$HOME""#)).text
        guard home.hasPrefix("/") else { throw SSHFailure("This login has no home folder on \(host.name).") }
        return home
    }

    func writeFile(path: String, data: Data, mode: Int) throws {
        let file = shellQuote(path)
        // Made private first, then given its mode.
        try host.run(
            posixShell("umask 077 && cat > \(file) && chmod \(String(mode, radix: 8)) \(file)"),
            stdin: data,
            timeout: 120
        ).check()
    }

    func remove(path: String) throws {
        try host.run(posixShell("rm -f -- \(shellQuote(path))")).check()
    }
}
