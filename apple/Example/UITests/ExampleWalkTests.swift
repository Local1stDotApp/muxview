import XCTest

/// The example on the agent host fixture (`fixtures/agent-host/start.sh`):
/// add the host, trust its key, open Claude Code, follow a session, send a
/// message and answer the dialog the stand-in asks. Skips when the fixture
/// is not up. TEST_RUNNER_AGENT_FIXTURE_PORT picks another port than 2223;
/// TEST_RUNNER_EXAMPLE_SHOTS names a folder for the screenshots.
final class ExampleWalkTests: XCTestCase {
    private var app: XCUIApplication!
    private let port = ProcessInfo.processInfo.environment["AGENT_FIXTURE_PORT"] ?? "2223"
    private let shots = ProcessInfo.processInfo.environment["EXAMPLE_SHOTS"]

    override func setUpWithError() throws {
        continueAfterFailure = false
        guard Self.canConnect(port: UInt16(port) ?? 2223) else {
            throw XCTSkip("No agent host listening on 127.0.0.1:\(port)")
        }
    }

    @MainActor
    func testAHostsSessionAnswersItsDialog() throws {
        app = XCUIApplication()
        app.launchArguments += ["-ui-testing", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()

        XCTAssertTrue(app.staticTexts["No hosts yet"].waitForExistence(timeout: 10))
        shot("01-no-hosts")
        app.buttons["example-add-host"].tap()
        type("Fixture", into: app.textFields["example-name"])
        type("127.0.0.1", into: app.textFields["example-address"])
        type(port, into: app.textFields["example-port"], replacing: true)
        type("xfiles", into: app.textFields["example-user"])
        type("xfiles", into: app.secureTextFields["example-password"])
        shot("02-form")
        app.buttons["example-save-host"].tap()

        // The host's key, the first time.
        let trust = app.alerts["Trust Fixture?"]
        XCTAssertTrue(trust.waitForExistence(timeout: 30), "no key question.\n\(app.debugDescription)")
        XCTAssertTrue(trust.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "SHA256:")).count > 0)
        shot("03-trust")
        trust.buttons["Trust"].tap()

        let claude = app.cells["example-agent-claude"]
        XCTAssertTrue(claude.waitForExistence(timeout: 30), "no Claude Code.\n\(app.debugDescription)")
        shot("04-agents")
        claude.tap()

        // Muxview's screens from here.
        let session = text(containing: "Fix route line flicker while panning")
        XCTAssertTrue(session.waitForExistence(timeout: 30), "session missing.\n\(app.debugDescription)")
        shot("05-sessions")
        session.tap()
        XCTAssertTrue(app.tables["transcript"].waitForExistence(timeout: 20))
        if !wait(until: { self.liveState() != "-" }, timeout: 6) {
            let resume = app.buttons["agent-continue"]
            XCTAssertTrue(resume.waitForExistence(timeout: 5), "neither live nor resumable.\n\(app.debugDescription)")
            resume.tap()
            let ask = app.alerts["Continue this session here?"]
            if ask.waitForExistence(timeout: 5) { ask.buttons["Continue Here"].tap() }
            XCTAssertTrue(wait(until: { self.liveState() != "-" }, timeout: 60), "session did not come alive.\n\(app.debugDescription)")
        }
        XCTAssertTrue(wait(until: { self.liveState() == "ready" }, timeout: 30), "state was \(liveState())")
        shot("06-session")

        let field = app.textViews["agent-message"]
        for _ in 0..<3 where !app.keyboards.firstMatch.exists {
            field.tap()
            _ = app.keyboards.firstMatch.waitForExistence(timeout: 3)
        }
        field.typeText("Rewrite the theme tokens")
        app.buttons["agent-send"].tap()
        XCTAssertTrue(wait(until: { self.liveState() == "waiting" }, timeout: 40), "never asked; state \(liveState())")
        let dialog = app.staticTexts["agent-dialog"]
        XCTAssertTrue(dialog.waitForExistence(timeout: 10))
        XCTAssertTrue(dialog.label.contains("Do you want to overwrite tokens.ts?"), dialog.label)
        shot("07-dialog")
        app.buttons["agent-key-3"].tap()
        XCTAssertTrue(text(containing: "Left tokens.ts as it was.").waitForExistence(timeout: 30))
        shot("08-answered")
    }

    // MARK: - Helpers

    @MainActor
    private func type(_ text: String, into field: XCUIElement, replacing: Bool = false) {
        XCTAssertTrue(field.waitForExistence(timeout: 5), "field missing.\n\(app.debugDescription)")
        field.tap()
        if replacing, let current = field.value as? String, !current.isEmpty {
            field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: current.count))
        }
        field.typeText(text)
    }

    /// Herdr's state for the open session, as the screen shows it.
    @MainActor
    private func liveState() -> String {
        if app.buttons["agent-key-esc"].exists { return "waiting" }
        if app.staticTexts["agent-activity"].exists { return "working" }
        if app.textViews["agent-message"].exists { return "ready" }
        return "-"
    }

    @MainActor
    private func text(containing fragment: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", fragment)).firstMatch
    }

    @MainActor
    private func wait(until condition: () -> Bool, timeout: TimeInterval) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if condition() { return true }
            RunLoop.current.run(until: Date().addingTimeInterval(0.4))
        }
        return condition()
    }

    @MainActor
    private func shot(_ name: String) {
        let screenshot = app.screenshot()
        let attachment = XCTAttachment(screenshot: screenshot)
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
        if let shots {
            try? screenshot.pngRepresentation.write(to: URL(fileURLWithPath: shots).appendingPathComponent("\(name).png"))
        }
    }

    private static func canConnect(port: UInt16) -> Bool {
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        return withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) == 0
            }
        }
    }
}
