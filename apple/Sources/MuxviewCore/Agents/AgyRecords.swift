import Foundation

/// What the Antigravity CLI (`agy`) keeps about a conversation outside its
/// transcript, read without its tools: the title in protobuf text format,
/// and the working folder from the conversation's own database.
public enum AgyRecords {
    /// A protobuf text-format string (`"Fix the \"build\""`), as the CLI
    /// writes `title:"…"` in `annotations/<id>.pbtxt`. Go's `prototext`
    /// writes UTF-8 as it is and escapes quotes, backslashes and control
    /// characters; C++ writers escape other bytes in octal (`\346`), which is
    /// read too. Nil when the text is not a quoted string.
    public static func textFormatString(_ quoted: String) -> String? {
        var text = quoted.trimmingCharacters(in: .whitespaces)
        guard text.hasPrefix("\"") else { return nil }
        text.removeFirst()
        var bytes: [UInt8] = []
        var iterator = Array(text.utf8).makeIterator()
        var closed = false
        while let byte = iterator.next() {
            if byte == UInt8(ascii: "\"") {
                closed = true
                break
            }
            guard byte == UInt8(ascii: "\\") else {
                bytes.append(byte)
                continue
            }
            guard let next = iterator.next() else { break }
            switch next {
            case UInt8(ascii: "n"): bytes.append(0x0A)
            case UInt8(ascii: "t"): bytes.append(0x09)
            case UInt8(ascii: "r"): bytes.append(0x0D)
            case UInt8(ascii: "0")...UInt8(ascii: "7"):
                var value = Int(next - UInt8(ascii: "0"))
                var peek = iterator
                for _ in 0..<2 {
                    guard let digit = peek.next(), (UInt8(ascii: "0")...UInt8(ascii: "7")).contains(digit) else { break }
                    value = value * 8 + Int(digit - UInt8(ascii: "0"))
                    iterator = peek
                }
                bytes.append(UInt8(truncatingIfNeeded: value))
            case UInt8(ascii: "x"):
                var value = 0
                var digits = 0
                var peek = iterator
                while digits < 2, let digit = peek.next(), let hex = Int(String(UnicodeScalar(digit)), radix: 16) {
                    value = value * 16 + hex
                    digits += 1
                    iterator = peek
                }
                bytes.append(UInt8(truncatingIfNeeded: value))
            default:
                bytes.append(next)
            }
        }
        // `cut` may have ended a long title before its closing quote.
        let value = String(decoding: bytes, as: UTF8.self)
        guard !value.isEmpty else { return nil }
        return closed ? value : value + "…"
    }

    /// The working folder of the conversation whose transcript is at `path`
    /// (`…/brain/<id>/.system_generated/logs/transcript_full.jsonl`), from
    /// the bytes `AgentSessionScan.detailCommand` found in its database: the
    /// conversation's id, `:` (field 7 of the record, a string), a varint
    /// length, then a `file://` URI that long.
    public static func workspace(hex: String, path: String) -> String? {
        guard let id = conversationId(path: path), let bytes = bytes(hex: hex) else { return nil }
        let prefix = Array((id + ":").utf8)
        guard bytes.count > prefix.count, Array(bytes.prefix(prefix.count)) == prefix else { return nil }
        var at = prefix.count
        var length = 0
        var shift = 0
        while at < bytes.count, shift < 21 {
            let byte = bytes[at]
            at += 1
            length |= Int(byte & 0x7F) << shift
            shift += 7
            if byte < 0x80 { break }
        }
        guard length > 0, at + length <= bytes.count else { return nil }
        let uri = String(decoding: bytes[at..<(at + length)], as: UTF8.self)
        return folder(fileURI: uri)
    }

    /// `/home/dev/my app` from `file:///home/dev/my%20app`.
    static func folder(fileURI uri: String) -> String? {
        guard uri.hasPrefix("file://") else { return nil }
        let rest = String(uri.dropFirst("file://".count))
        guard let path = rest.removingPercentEncoding, path.hasPrefix("/") else { return nil }
        return path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path
    }

    /// The conversation a transcript belongs to: its folder under `brain/`.
    public static func conversationId(path: String) -> String? {
        AgentSessionScan.sessionId(relativePath: path, kind: .agy)
    }

    static func bytes(hex: String) -> [UInt8]? {
        let digits = Array(hex.utf8)
        guard digits.count >= 2 else { return nil }
        var out: [UInt8] = []
        out.reserveCapacity(digits.count / 2)
        var index = 0
        while index + 1 < digits.count {
            guard let high = nibble(digits[index]), let low = nibble(digits[index + 1]) else { return nil }
            out.append(high << 4 | low)
            index += 2
        }
        return out
    }

    private static func nibble(_ digit: UInt8) -> UInt8? {
        switch digit {
        case UInt8(ascii: "0")...UInt8(ascii: "9"): return digit - UInt8(ascii: "0")
        case UInt8(ascii: "a")...UInt8(ascii: "f"): return digit - UInt8(ascii: "a") + 10
        case UInt8(ascii: "A")...UInt8(ascii: "F"): return digit - UInt8(ascii: "A") + 10
        default: return nil
        }
    }
}
