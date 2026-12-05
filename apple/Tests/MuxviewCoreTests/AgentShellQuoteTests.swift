import XCTest
@testable import MuxviewCore

/// Found by checking the Android port against the Swift code.
final class AgentShellQuoteTests: XCTestCase {
    private let home = AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true)

    /// Foundation's default search treats `'` plus a combining mark as one
    /// character, so a plain replace missed it and the quote ended early.
    func testAQuoteHoldsAnApostropheWithACombiningMark() {
        let evil = "a'\u{0301}; echo PWNED; '"
        let quoted = AgentShell.quote(evil)
        XCTAssertEqual(quoted, "'a'\\''\u{0301}; echo PWNED; '\\'''")
    }

    func testCRLFFilesListLikeAnyOther() {
        let output = "xf-doc /home/dev/.claude/skills/win/SKILL.md\nname: win\r\ndescription: Windows file\r\nxf-body\nBody\r\n\nxf-end\nxf-done\n"
        let items = AgentDocuments.parseList(output, kind: .skill, home: home)
        XCTAssertEqual(items?.first?.name, "win")
        XCTAssertEqual(items?.first?.description, "Windows file")
        XCTAssertEqual(items?.first?.excerpt, "Body")
        XCTAssertEqual(
            AgentDocuments.newText(kind: .skill, name: "x", description: "d", body: "Body\r\n"),
            "---\nname: x\ndescription: d\n---\n\nBody\r\n"
        )
    }

    func testTheSummaryKeepsTheFileAsWritten() {
        let withNewline = AgentSetupSummary.parse("xf-file settings\n{\"a\": 1}\n\nxf-file-end\nxf-done\n")
        XCTAssertEqual(withNewline?.settings.map { String(decoding: $0, as: UTF8.self) }, "{\"a\": 1}\n")
        let without = AgentSetupSummary.parse("xf-file settings\n{\"a\": 1}\nxf-file-end\nxf-done\n")
        XCTAssertEqual(without?.settings.map { String(decoding: $0, as: UTF8.self) }, "{\"a\": 1}")
        XCTAssertEqual(AgentSetupSummary.parse("xf-count skill 3\r\nxf-done\r\n")?.count(.skill), 3)
    }

    func testANewKeyInACRLFConfigGoesAfterTheLastKey() {
        let config = "model = \"x\"\r\n\r\n[tui]\r\nnotifications = true\r\n"
        XCTAssertEqual(
            CodexConfigToml.setting("approval_policy", to: "never", in: config),
            "model = \"x\"\r\napproval_policy = \"never\"\r\n\r\n[tui]\r\nnotifications = true\r\n"
        )
    }
}
