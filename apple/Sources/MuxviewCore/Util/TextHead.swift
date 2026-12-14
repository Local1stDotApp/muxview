import Foundation
import MuxviewFFI

/// The start of a text file that is too long to show whole.
public struct TextHead: Equatable, Sendable {
    public let data: Data
    /// True when the file goes on past `data`.
    public let truncated: Bool

    /// Reads at most `limit` bytes. A longer file gives its head, cut where a
    /// line or at least a character ends, instead of failing.
    public static func read(_ stream: InputStream, limit: Int) throws -> TextHead {
        if stream.streamStatus == .notOpen { stream.open() }
        defer { stream.close() }
        var out = Data()
        var buffer = [UInt8](repeating: 0, count: 64 * 1024)
        // One byte past the limit tells a longer file from one that just fits.
        while out.count <= limit {
            try Task.checkCancellation()
            let n = stream.read(&buffer, maxLength: min(buffer.count, limit + 1 - out.count))
            if n < 0 { throw AgentError(stream.streamError?.localizedDescription ?? "read failed") }
            if n == 0 {
                if let err = stream.streamError { throw AgentError(err.localizedDescription) }
                break
            }
            out.append(buffer, count: n)
        }
        guard out.count > limit else { return TextHead(data: out, truncated: false) }
        return TextHead(data: cutAtBoundary(out.prefix(limit)), truncated: true)
    }

    /// Drops a broken tail: back to the last line end when that keeps at
    /// least half of the text, otherwise off a UTF-8 character split by the
    /// cut. Where the cut goes is Muxview's Rust core (`TextHead`).
    public static func cutAtBoundary(_ data: Data) -> Data {
        textHeadCutAtBoundary(data: Data(data))
    }
}
