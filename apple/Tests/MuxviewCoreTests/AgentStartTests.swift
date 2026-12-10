import Foundation
import XCTest
@testable import MuxviewCore

/// `AgentRemote.start` against a scripted Herdr: Continue on a session whose
/// tab, named after it, runs another session since a `/clear` typed there.
/// Herdr 0.9.5 refuses a name a live agent holds with `agent_name_taken`
/// (checked 2026-12-10). The same cases pin the Kotlin and Rust cores.
final class AgentStartTests: XCTestCase {
    private static let old = "7c1e2a90-4b3d-4f5e-8a6b-0c9d8e7f6a5b"
    private static let new = "3f8b6d21-9e4c-4a7b-b1d2-5e6f7a8b9c0d"

    /// Herdr on a server, answering each command by what it asks for, and
    /// remembering every command it ran, its shell quoting taken out.
    /// `holderSession`: the session Herdr names for the tab the session ran
    /// in (pane w1:p4), if any.
    private final class ScriptedHerdr: AgentHost, @unchecked Sendable {
        let id = "scripted-start"
        let name = "studio"
        let usesHerdr = true
        let usesRex = false
        private let holderSession: String?
        private let taken = HerdrCLI.agentName(sessionId: AgentStartTests.old)
        private let lock = NSLock()
        private var commands: [String] = []

        init(holderSession: String?) {
            self.holderSession = holderSession
        }

        func ran(_ part: String) -> [String] {
            lock.lock()
            defer { lock.unlock() }
            return commands.filter { $0.contains(part) }
        }

        private func agentJSON(pane: String, name: String, session: String?) -> String {
            let sessionJSON = session.map {
                #""agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"\#($0)"},"#
            } ?? ""
            return #"{"agent":"claude",\#(sessionJSON)"agent_status":"idle","cwd":"/home/sam/code","focused":false,"interactive_ready":true,"name":"\#(name)","pane_id":"\#(pane)","tab_id":"w1:t9","workspace_id":"w1"}"#
        }

        private func holderJSON() -> String { agentJSON(pane: "w1:p4", name: taken, session: holderSession) }

        private func list() -> String {
            #"{"id":"cli:agent:list","result":{"agents":[\#(holderJSON())],"type":"agent_list"}}"#
        }

        private func reply(_ command: String) -> String {
            let old = AgentStartTests.old
            if command.contains("xf-session") {
                return "xf-session default\n\(list())\n\n\(HerdrCore.missing)\nxf-done\n"
            } else if command.contains("agent start") {
                if command.contains(taken) {
                    return #"{"error":{"code":"agent_name_taken","message":"agent name \#(taken) is already used; candidates: pane_id=w1:p4"},"id":"cli:agent:start"}"#
                }
                return #"{"id":"cli:agent:start","result":{"agent":\#(agentJSON(pane: "w1:p9", name: "xf-fresh", session: old)),"argv":["claude","--resume","\#(old)"],"type":"agent_started"}}"#
            } else if command.contains("agent get") {
                if command.contains(taken) {
                    return #"{"id":"cli:agent:get","result":{"agent":\#(holderJSON()),"type":"agent_info"}}"#
                }
                return #"{"error":{"code":"agent_not_found","message":"no agent"},"id":"cli:agent:get"}"#
            } else if command.contains("agent list") {
                return list()
            } else if command.contains("workspace list") {
                return #"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"code","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"#
            } else if command.contains("tab create") {
                return #"{"id":"cli:tab:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/sam/code","focused":false,"pane_id":"w1:p9","revision":0,"tab_id":"w1:t9","terminal_id":"term_9","workspace_id":"w1"},"type":"tab_created"}}"#
            } else if command.contains("pane process-info") {
                return #"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p9","shell_pid":15784},"type":"pane_process_info"}}"#
            } else if command.contains("pane read") {
                return "sam@studio code % \n"
            }
            return ""
        }

        func exec(_ command: String, timeout: TimeInterval) throws -> Data {
            // Herdr's words arrive quoted for the login shell.
            let plain = String(command.filter { $0 != "'" && $0 != "\\" })
            lock.lock()
            commands.append(plain)
            lock.unlock()
            return Data(reply(plain).utf8)
        }

        func withFiles<T>(_ body: (any AgentHostFiles) throws -> T) throws -> T {
            throw HerdrError(code: HerdrError.noReply, message: "no files here")
        }
    }

    private func continueOld(_ host: ScriptedHerdr) throws -> HerdrAgent {
        try AgentRemote(host: host).start(kind: .claude, cwd: "/home/sam/code", label: "Battery drain", resume: Self.old)
    }

    /// The tab still wears the session's name but runs the one its `/clear`
    /// began: Continue opens the session under a name of its own.
    func testContinueTakesANewNameFromATabThatMovedOn() throws {
        let host = ScriptedHerdr(holderSession: Self.new)
        let agent = try continueOld(host)
        XCTAssertEqual("w1:p9", agent.paneId)
        XCTAssertEqual(Self.old, agent.sessionId)
        let starts = host.ran("agent start")
        XCTAssertEqual(1, starts.count, "\(starts)")
        XCTAssertFalse(starts[0].contains(HerdrCLI.agentName(sessionId: Self.old)), starts[0])
        XCTAssertTrue(starts[0].contains("--resume \(Self.old)"), starts[0])
        XCTAssertTrue(host.ran("pane close").isEmpty)
    }

    /// Where Herdr names no session for that tab, it may still run this one:
    /// no second copy. The start fails, the agent holding the name is not
    /// taken for this one, and the new tab, left at its prompt, is closed.
    func testANameHeldByAnUnknownTabFailsCleanly() {
        let host = ScriptedHerdr(holderSession: nil)
        XCTAssertThrowsError(try continueOld(host)) { error in
            XCTAssertEqual("agent_name_taken", (error as? HerdrError)?.code)
        }
        XCTAssertTrue(host.ran("report-agent-session").allSatisfy { !$0.contains("w1:p4") })
        let closed = host.ran("pane close")
        XCTAssertEqual(1, closed.count, "\(closed)")
        XCTAssertTrue(closed.first?.contains("w1:p9") == true, "\(closed)")
    }
}
