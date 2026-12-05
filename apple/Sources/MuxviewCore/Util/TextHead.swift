import Foundation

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
    /// cut.
    public static func cutAtBoundary(_ data: Data) -> Data {
        let window = max(data.count / 2, 1)
        if let newline = data.lastIndex(of: 0x0A), data.endIndex - newline <= window {
            return data.prefix(upTo: data.index(after: newline))
        }
        var end = data.endIndex
        var back = 0
        while end > data.startIndex, back < 4 {
            let byte = data[data.index(before: end)]
            if byte & 0x80 == 0 { break }
            end = data.index(before: end)
            back += 1
            if byte & 0xC0 == 0xC0 { break }
        }
        // Only a sequence the cut left short is dropped; a whole one stays.
        let tail = data[end...]
        if let lead = tail.first, lead & 0xC0 == 0xC0 {
            let need = lead & 0xE0 == 0xC0 ? 2 : (lead & 0xF0 == 0xE0 ? 3 : 4)
            if tail.count >= need { return data }
        }
        return data.prefix(upTo: end)
    }
}
