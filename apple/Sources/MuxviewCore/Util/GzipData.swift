import Compression
import Foundation

/// Unpacks what `gzip` printed, through Apple's raw-deflate decoder.
/// The agent apps ask the server to pack long command output: a session
/// log's text shrinks four to six times, and a weak network feels it.
public enum GzipData {
    public enum Failure: Error, Equatable {
        case notGzip
        case truncated
        case corrupt
    }

    /// The bytes of the first member, the only one `gzip` writes for one
    /// input. What follows it (the CRC and size) is not checked: SSH already
    /// guards the bytes on the way.
    public static func decompress(_ data: Data) throws -> Data {
        let start = try deflateStart(data[data.startIndex...])
        return try inflate(data[start...])
    }

    /// Where the deflate stream begins, past the member's header.
    private static func deflateStart(_ data: Data.SubSequence) throws -> Data.Index {
        let base = data.startIndex
        guard data.count >= 10 else { throw data.count >= 2 && data[base] == 0x1F ? Failure.truncated : Failure.notGzip }
        guard data[base] == 0x1F, data[base + 1] == 0x8B, data[base + 2] == 8 else { throw Failure.notGzip }
        let flags = data[base + 3]
        var index = base + 10
        if flags & 0x04 != 0 {
            guard index + 2 <= data.endIndex else { throw Failure.truncated }
            let length = Int(data[index]) | Int(data[index + 1]) << 8
            index += 2 + length
        }
        for flag in [UInt8(0x08), 0x10] where flags & flag != 0 {
            // A file name or comment, ended by a zero byte.
            guard let zero = data[min(index, data.endIndex)...].firstIndex(of: 0) else { throw Failure.truncated }
            index = zero + 1
        }
        if flags & 0x02 != 0 { index += 2 }
        guard index <= data.endIndex else { throw Failure.truncated }
        return index
    }

    private static func inflate(_ input: Data.SubSequence) throws -> Data {
        let streamPointer = UnsafeMutablePointer<compression_stream>.allocate(capacity: 1)
        defer { streamPointer.deallocate() }
        guard compression_stream_init(streamPointer, COMPRESSION_STREAM_DECODE, COMPRESSION_ZLIB) == COMPRESSION_STATUS_OK else {
            throw Failure.corrupt
        }
        defer { compression_stream_destroy(streamPointer) }
        let chunk = 256 * 1024
        let buffer = UnsafeMutablePointer<UInt8>.allocate(capacity: chunk)
        defer { buffer.deallocate() }
        var output = Data()
        return try input.withUnsafeBytes { (raw: UnsafeRawBufferPointer) -> Data in
            guard let source = raw.bindMemory(to: UInt8.self).baseAddress else { throw Failure.truncated }
            streamPointer.pointee.src_ptr = source
            streamPointer.pointee.src_size = raw.count
            while true {
                let before = streamPointer.pointee.src_size
                streamPointer.pointee.dst_ptr = buffer
                streamPointer.pointee.dst_size = chunk
                let status = compression_stream_process(streamPointer, Int32(COMPRESSION_STREAM_FINALIZE.rawValue))
                let produced = chunk - streamPointer.pointee.dst_size
                output.append(buffer, count: produced)
                switch status {
                case COMPRESSION_STATUS_END:
                    return output
                case COMPRESSION_STATUS_OK:
                    // The input ran out before the deflate stream ended.
                    if produced == 0, streamPointer.pointee.src_size == before { throw Failure.truncated }
                default:
                    throw Failure.corrupt
                }
            }
        }
    }
}
