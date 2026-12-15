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
}
