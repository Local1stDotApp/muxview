import XCTest
@testable import MuxviewCore

final class MarkdownDocumentTests: XCTestCase {
    func testMarkdownBlocks() {
        let source = """
        # Plan

        First line
        wraps here.

        ## Tasks
        - [x] Done item
        - [ ] Open item
          continued
        * plain
          1. nested

        > quoted
        > more

        ---
        ```swift
        let a = 1
        # not a heading
        ```
        """
        XCTAssertEqual(MarkdownDocument.parse(source), [
            .heading(level: 1, text: "Plan"),
            .paragraph("First line wraps here."),
            .heading(level: 2, text: "Tasks"),
            .listItem(depth: 0, marker: .task(checked: true, line: 6), text: "Done item"),
            .listItem(depth: 0, marker: .task(checked: false, line: 7), text: "Open item continued"),
            .listItem(depth: 0, marker: .bullet, text: "plain"),
            .listItem(depth: 1, marker: .ordered("1."), text: "nested"),
            .quote("quoted more"),
            .rule,
            .code(language: "swift", text: "let a = 1\n# not a heading"),
        ])
    }

    func testMarkdownTable() {
        let source = "| A | B |\n|---|:-:|\n| 1 | 2 |\n| 3 |  |\nafter"
        XCTAssertEqual(MarkdownDocument.parse(source), [
            .table(header: ["A", "B"], rows: [["1", "2"], ["3", ""]]),
            .paragraph("after"),
        ])
    }

    func testMarkdownNotQuiteMarkup() {
        XCTAssertEqual(MarkdownDocument.parse("#hashtag"), [.paragraph("#hashtag")])
        XCTAssertEqual(MarkdownDocument.parse("-dash"), [.paragraph("-dash")])
        XCTAssertEqual(MarkdownDocument.parse("- [link](x)"), [.listItem(depth: 0, marker: .bullet, text: "[link](x)")])
        XCTAssertEqual(MarkdownDocument.parse("2026. A year"), [.listItem(depth: 0, marker: .ordered("2026."), text: "A year")])
    }

    func testToggleTaskRewritesOnlyThatLine() {
        let source = "# T\r\n- [ ] one\r\n  - [x] two [x]\r\n"
        XCTAssertEqual(MarkdownDocument.togglingTask(atLine: 1, in: source), "# T\r\n- [x] one\r\n  - [x] two [x]\r\n")
        XCTAssertEqual(MarkdownDocument.togglingTask(atLine: 2, in: source), "# T\r\n- [ ] one\r\n  - [ ] two [x]\r\n")
        XCTAssertNil(MarkdownDocument.togglingTask(atLine: 0, in: source))
        XCTAssertNil(MarkdownDocument.togglingTask(atLine: 9, in: source))
    }

    func testMarkdownNames() {
        XCTAssertTrue(MarkdownDocument.isMarkdown(name: "CLAUDE.md"))
        XCTAssertTrue(MarkdownDocument.isMarkdown(name: "notes.MARKDOWN"))
        XCTAssertFalse(MarkdownDocument.isMarkdown(name: "md"))
    }
}
