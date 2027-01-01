import XCTest
@testable import MuxviewCore

/// Which messages go back to an earlier session. The core's own tests have
/// the rest.
final class AgentResumeTests: XCTestCase {
    func testTellsWhichMessagesAskToGoBack() {
        XCTAssertEqual(AgentResume.asked("/resume", kind: .claude), AgentResume(session: nil, words: ""))
        XCTAssertEqual(AgentResume.asked(" /continue the tomatoes ", kind: .claude), AgentResume(session: nil, words: "the tomatoes"))
        XCTAssertNil(AgentResume.asked("/continue", kind: .codex))
        XCTAssertNil(AgentResume.asked("/resume\nthe tomatoes", kind: .codex))
        XCTAssertNil(AgentResume.asked("please /resume", kind: .grok))
        let id = "7A1C2E90-3B4D-4F6A-9C1E-2D3F4A5B6C04"
        XCTAssertEqual(AgentResume.asked("/resume \(id)", kind: .agy), AgentResume(session: id.lowercased(), words: ""))
    }
}
