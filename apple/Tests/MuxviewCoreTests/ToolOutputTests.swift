import XCTest
@testable import MuxviewCore

final class ToolOutputTests: XCTestCase {
    private func lines(_ count: Int, prefix: String = "line") -> String {
        (1...count).map { "\(prefix) \($0)" }.joined(separator: "\n")
    }

    func testAShortOutputShowsWholeAndALongOneFolds() {
        XCTAssertFalse(ToolOutput.folds("", failed: false))
        XCTAssertFalse(ToolOutput.folds(lines(4), failed: false))
        XCTAssertTrue(ToolOutput.folds(lines(5), failed: false))
        // A failure shows a little more before it folds.
        XCTAssertFalse(ToolOutput.folds(lines(6), failed: true))
        XCTAssertTrue(ToolOutput.folds(lines(7), failed: true))
        // A few long lines would wrap past the preview.
        XCTAssertTrue(ToolOutput.folds(String(repeating: "word ", count: 60), failed: false))
        XCTAssertEqual(ToolOutput.lineCount(""), 0)
        XCTAssertEqual(ToolOutput.lineCount("one"), 1)
        XCTAssertEqual(ToolOutput.lineCount(lines(2050)), 2050)
    }

    func testThePreviewIsTheFirstLinesWherePlacesInTheWholeOutputHold() {
        let text = lines(100) as NSString
        let preview = ToolOutput.preview(of: text as String, failed: false)
        XCTAssertEqual(preview.location, 0)
        XCTAssertEqual(text.substring(with: preview), "line 1\nline 2\nline 3\nline 4")
        XCTAssertEqual((lines(100) as NSString).substring(with: ToolOutput.preview(of: lines(100), failed: true)).split(separator: "\n").count, 6)
        // One line of a megabyte previews only as much as a row holds.
        let wide = String(repeating: "x", count: 100_000)
        XCTAssertEqual(ToolOutput.preview(of: wide, failed: false).length, ToolOutput.partLength)
    }

    func testAnOpenOutputIsCutIntoRowsAtLineEndsThatTogetherHoldAllOfIt() {
        let text = lines(2050)
        let string = text as NSString
        let parts = ToolOutput.parts(of: text)
        XCTAssertEqual(parts.count, Int((2050.0 / Double(ToolOutput.partLines)).rounded(.up)))
        XCTAssertEqual(string.substring(with: parts[0]).split(separator: "\n").first, "line 1")
        XCTAssertEqual(string.substring(with: parts[0]).split(separator: "\n").count, ToolOutput.partLines)
        XCTAssertEqual(string.substring(with: parts[1]).split(separator: "\n").first, "line 41")
        XCTAssertEqual(string.substring(with: parts.last!).split(separator: "\n").last, "line 2050")
        // End to end, with only the line break between two rows left out.
        for (before, after) in zip(parts, parts.dropFirst()) {
            XCTAssertEqual(NSMaxRange(before) + 1, after.location)
        }
        XCTAssertEqual(parts.map { string.substring(with: $0) }.joined(separator: "\n"), text)
        for part in parts { XCTAssertLessThanOrEqual(part.length, ToolOutput.partLength) }
    }

    func testALineLongerThanARowIsCutBetweenCharacters() {
        // Emoji are two UTF-16 units; a row never ends between them.
        let text = "head\n" + String(repeating: "😀", count: 3_000) + "\ntail"
        let string = text as NSString
        let parts = ToolOutput.parts(of: text)
        XCTAssertGreaterThan(parts.count, 3)
        var rebuilt = ""
        var at = 0
        for part in parts {
            XCTAssertLessThanOrEqual(part.length, ToolOutput.partLength)
            // Rows follow each other, a line break between two left out.
            XCTAssertTrue(part.location == at || (part.location == at + 1 && string.character(at: at) == 0x0A))
            if part.location > at { rebuilt += "\n" }
            let piece = string.substring(with: part)
            XCTAssertFalse(piece.unicodeScalars.contains { $0.value == 0xFFFD }, "a row ends inside a character")
            XCTAssertFalse(UTF16.isLeadSurrogate(string.character(at: NSMaxRange(part) - 1)))
            rebuilt += piece
            at = NSMaxRange(part)
        }
        XCTAssertEqual(rebuilt, text)
        XCTAssertEqual(string.substring(with: parts[0]), "head")
        XCTAssertEqual(ToolOutput.parts(of: ""), [NSRange(location: 0, length: 0)])
        XCTAssertEqual(ToolOutput.parts(of: "one line"), [NSRange(location: 0, length: 8)])
        // The same rows as on Android for the same text.
        XCTAssertEqual(parts, [
            NSRange(location: 0, length: 4), NSRange(location: 5, length: 2400),
            NSRange(location: 2405, length: 2400), NSRange(location: 4805, length: 1205),
        ])
    }
}
