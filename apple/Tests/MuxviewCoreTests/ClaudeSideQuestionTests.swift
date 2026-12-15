import XCTest
@testable import MuxviewCore

/// Claude Code 2.1.329's `/btw` panel, as `herdr agent read --source visible`
/// printed it on 2026-11-20 (119 columns).
final class ClaudeSideQuestionTests: XCTestCase {
    func testTellsASideQuestionFromOtherMessages() {
        XCTAssertTrue(ClaudeScreens.isSideQuestion("/btw why?"))
        XCTAssertTrue(ClaudeScreens.isSideQuestion("  /btw what next  "))
        XCTAssertFalse(ClaudeScreens.isSideQuestion("/btwx"))
        XCTAssertFalse(ClaudeScreens.isSideQuestion("by the way /btw"))
    }
}
