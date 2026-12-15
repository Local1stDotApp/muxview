import XCTest
@testable import MuxviewCore

final class AgentAttachmentsTests: XCTestCase {
    func testClaudeGetsAMentionAndCodexThePath() {
        XCTAssertEqual(AgentAttachments.reference(path: "/tmp/xfiles-ab-a.jpg", kind: .claude), "@/tmp/xfiles-ab-a.jpg")
        XCTAssertEqual(AgentAttachments.reference(path: "/tmp/xfiles-ab-a.jpg", kind: .codex), "/tmp/xfiles-ab-a.jpg")
        XCTAssertEqual(AgentAttachments.reference(path: "/home/a b/x.jpg", kind: .claude), "@\"/home/a b/x.jpg\"")
    }

    func testRemoteNamesHaveNoBlanks() {
        XCTAssertEqual(AgentAttachments.remoteName("Screen Shot 2026.png"), "Screen_Shot_2026.png")
        XCTAssertEqual(AgentAttachments.remoteName("dir/a\tb.pdf"), "a_b.pdf")
        let plan = try? AgentAttachments.plan(directory: "/tmp", files: [(name: "My Photo.heic", byteCount: 3)], token: "t0")
        XCTAssertEqual(plan, ["/tmp/xfiles-t0-My_Photo.heic"])
    }

    /// Two files of one name in one upload: numbered in front, as on
    /// Android, so the path in the message has no blank.
    func testTwoFilesOfOneNameStayApart() throws {
        let plan = try AgentAttachments.plan(
            directory: "/home/me/",
            files: [(name: "shot.png", byteCount: 4), (name: "shot.png", byteCount: 5), (name: "a/b:c.txt", byteCount: 1)],
            token: "t1"
        )
        XCTAssertEqual(plan, ["/home/me/xfiles-t1-0-shot.png", "/home/me/xfiles-t1-1-shot.png", "/home/me/xfiles-t1-b-c.txt"])
    }

    func testANameKeepsItsExtensionWithinTheLongestName() throws {
        let long = String(repeating: "é", count: 200) + ".jpeg"
        let path = try XCTUnwrap(AgentAttachments.plan(directory: "/tmp", files: [(name: long, byteCount: 1)], token: "t2").first)
        let name = (path as NSString).lastPathComponent
        XCTAssertLessThanOrEqual(name.utf8.count, 255)
        XCTAssertTrue(name.hasPrefix("xfiles-t2-é"))
        XCTAssertTrue(name.hasSuffix("é.jpeg"), name)
    }

    func testWhatCannotGoUpIsRefusedBeforeAnythingIsWritten() {
        XCTAssertThrowsError(try AgentAttachments.plan(directory: "/tmp", files: [])) {
            XCTAssertEqual($0 as? AgentAttachmentError, .empty)
        }
        XCTAssertThrowsError(try AgentAttachments.plan(directory: "/tmp", files: [(name: "a", byteCount: 0)])) {
            XCTAssertEqual($0 as? AgentAttachmentError, .empty)
        }
        let big = AgentAttachments.maxBytes + 1
        XCTAssertThrowsError(try AgentAttachments.plan(directory: "/tmp", files: [(name: "v.mov", byteCount: big)], token: "t3")) {
            XCTAssertEqual($0 as? AgentAttachmentError, .tooLarge(name: "xfiles-t3-v.mov", bytes: big))
        }
        XCTAssertThrowsError(try AgentAttachments.plan(directory: "/", files: [(name: "a", byteCount: 1)])) {
            XCTAssertEqual($0 as? AgentAttachmentError, .noFolder)
        }
        XCTAssertEqual(try AgentAttachments.folder(tmpAvailable: true, home: ""), "/tmp")
        XCTAssertEqual(try AgentAttachments.folder(tmpAvailable: false, home: " /home/me\n"), "/home/me")
        XCTAssertThrowsError(try AgentAttachments.folder(tmpAvailable: false, home: "/"))
    }

    func testAnInsertedReferenceStandsApartFromTheWords() {
        let mid = AgentAttachments.inserting("@/t/a.jpg", into: "look at this", at: NSRange(location: 4, length: 0))
        XCTAssertEqual(mid.text, "look @/t/a.jpg at this")
        XCTAssertEqual(mid.cursor, 14)
        let end = AgentAttachments.inserting("@/t/a.jpg", into: "what is ", at: NSRange(location: 8, length: 0))
        XCTAssertEqual(end.text, "what is @/t/a.jpg ")
        XCTAssertEqual(AgentAttachments.inserting("@/t/a.jpg", into: "", at: NSRange(location: 0, length: 0)).text, "@/t/a.jpg ")
        XCTAssertEqual(AgentAttachments.inserting("@/t/a.jpg", into: "a XX b", at: NSRange(location: 2, length: 2)).text, "a @/t/a.jpg b")
        XCTAssertEqual(AgentAttachments.inserting("@/t/a.jpg", into: "ab", at: NSRange(location: 9, length: 3)).text, "ab @/t/a.jpg ")
    }
}
