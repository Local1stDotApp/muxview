import XCTest
@testable import MuxviewCore

final class AgentPermissionsTests: XCTestCase {
    private let settings = Data("""
    {
      "model": "opus",
      "permissions": {
        "defaultMode": "default",
        "allow": ["Bash(swift test:*)", "Bash(git log:*)"],
        "deny": ["Read(./.env)"],
        "additionalDirectories": ["../shared"]
      },
      "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session"}]}]}
    }
    """.utf8)

    func testReadsModeAndRules() throws {
        let permissions = try AgentPermissions(settings: settings)
        XCTAssertEqual(permissions.mode, "default")
        XCTAssertEqual(permissions.allow, ["Bash(swift test:*)", "Bash(git log:*)"])
        XCTAssertEqual(permissions.deny, ["Read(./.env)"])
        XCTAssertEqual(permissions.offeredModes, [nil, "default", "acceptEdits", "plan", "auto"])
        XCTAssertEqual(permissions.selectedMode, "default")
    }

    func testSavingKeepsEverythingTheFormDoesNotShow() throws {
        var permissions = try AgentPermissions(settings: settings)
        permissions.mode = "acceptEdits"
        permissions.allow.append("Bash(npm run lint)")
        permissions.deny = []
        let saved = try permissions.applying(to: settings)
        let root = try XCTUnwrap(JSONSerialization.jsonObject(with: saved) as? [String: Any])
        XCTAssertEqual(root["model"] as? String, "opus")
        XCTAssertNotNil(root["hooks"], "The Herdr hook lives in the same file")
        let block = try XCTUnwrap(root["permissions"] as? [String: Any])
        XCTAssertEqual(block["defaultMode"] as? String, "acceptEdits")
        XCTAssertEqual(block["allow"] as? [String], ["Bash(swift test:*)", "Bash(git log:*)", "Bash(npm run lint)"])
        XCTAssertNil(block["deny"], "An empty list is left out")
        XCTAssertEqual(block["additionalDirectories"] as? [String], ["../shared"])
        XCTAssertEqual(try AgentPermissions(settings: saved), permissions)
        XCTAssertEqual(try permissions.applying(to: saved), saved, "Saving again changes nothing")
        XCTAssertTrue(String(decoding: saved, as: UTF8.self).contains("bash '/home/dev/.claude/hooks"), "Slashes stay readable")
        let text = String(decoding: saved, as: UTF8.self)
        XCTAssertTrue(text.contains("\"defaultMode\": \"acceptEdits\""), text)
        XCTAssertFalse(text.contains("\" : "), "Keys are written the usual way")
        // A value that happens to look like a separator is left alone.
        let separator = try permissions.applying(to: Data(#"{"a": "x\" : y"}"#.utf8))
        XCTAssertTrue(String(decoding: separator, as: UTF8.self).contains(#""a": "x\" : y""#))
    }

    func testAnEmptyOrMissingFileIsAnEmptyForm() throws {
        let permissions = try AgentPermissions(settings: Data())
        XCTAssertEqual(permissions, AgentPermissions())
        XCTAssertNil(permissions.selectedMode, "Not set is its own row: Claude Code's default depends on its version")
        XCTAssertEqual(String(decoding: try permissions.applying(to: Data("\n".utf8)), as: UTF8.self), "{\n\n}\n")
        var one = permissions
        one.deny = ["Read(./.env)"]
        let saved = try one.applying(to: Data())
        XCTAssertEqual(try AgentPermissions(settings: saved).deny, ["Read(./.env)"])
    }

    func testAModeTheFormDoesNotKnowIsKeptAndOffered() throws {
        let file = Data(#"{"permissions":{"defaultMode":"dontAsk"}}"#.utf8)
        let permissions = try AgentPermissions(settings: file)
        XCTAssertEqual(permissions.offeredModes.last, "dontAsk")
        XCTAssertEqual(permissions.selectedMode, "dontAsk")
        XCTAssertEqual(try AgentPermissions(settings: try permissions.applying(to: file)).mode, "dontAsk")
    }

    func testManualIsClaudeCodesOtherNameForDefault() throws {
        let file = Data(#"{"permissions":{"defaultMode":"manual"}}"#.utf8)
        let permissions = try AgentPermissions(settings: file)
        XCTAssertEqual(permissions.selectedMode, "default")
        XCTAssertEqual(permissions.offeredModes, [nil, "default", "acceptEdits", "plan", "auto"], "No extra row for the alias")
        let saved = String(decoding: try permissions.applying(to: file), as: UTF8.self)
        XCTAssertTrue(saved.contains("\"defaultMode\": \"manual\""), "Untouched, the file keeps its own spelling")
    }

    func testChoosingNotSetRemovesTheKey() throws {
        var permissions = try AgentPermissions(settings: settings)
        permissions.mode = nil
        let root = try XCTUnwrap(JSONSerialization.jsonObject(with: try permissions.applying(to: settings)) as? [String: Any])
        XCTAssertNil((root["permissions"] as? [String: Any])?["defaultMode"])
    }

    func testBrokenJsonThrowsInsteadOfOverwriting() {
        XCTAssertThrowsError(try AgentPermissions(settings: Data("{ not json".utf8)))
        XCTAssertThrowsError(try AgentPermissions().applying(to: Data("[1, 2]".utf8)))
    }

    func testRulesAreTrimmedAndNotRepeated() {
        XCTAssertEqual(AgentPermissions.cleaned("  Bash(ls)  \n", existing: []), "Bash(ls)")
        XCTAssertNil(AgentPermissions.cleaned("Bash(ls)", existing: ["Bash(ls)"]))
        XCTAssertNil(AgentPermissions.cleaned("   ", existing: []))
    }

    func testSavingDoesNotRespellNumbersElsewhereInTheFile() throws {
        let file = Data(#"{"temperature":0.1,"ratio":-2.5,"timeout":10,"big":123456789012,"on":true,"nested":{"list":[0.25,3]}}"#.utf8)
        var permissions = try AgentPermissions(settings: file)
        permissions.deny = ["Read(./.env)"]
        let saved = String(decoding: try permissions.applying(to: file), as: UTF8.self)
        XCTAssertTrue(saved.contains("\"temperature\": 0.1,"), saved)
        XCTAssertTrue(saved.contains("\"ratio\": -2.5,"), saved)
        XCTAssertTrue(saved.contains("\"timeout\": 10"), saved)
        XCTAssertTrue(saved.contains("\"big\": 123456789012"), saved)
        XCTAssertTrue(saved.contains("\"on\": true"), saved)
        XCTAssertTrue(saved.contains("0.25"), saved)
        XCTAssertFalse(saved.contains("0000000"), saved)
        XCTAssertFalse(saved.contains("\u{F8FF}"), saved)
        XCTAssertEqual(String(decoding: try permissions.applying(to: Data(saved.utf8)), as: UTF8.self), saved)
    }
}
