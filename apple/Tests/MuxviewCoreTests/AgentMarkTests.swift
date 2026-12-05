import XCTest
@testable import MuxviewCore

final class AgentMarkTests: XCTestCase {
    /// `#` foreground, `o` background, `.` unpainted.
    private func picture(_ art: TerminalBlockArt) -> [String] {
        art.pixels.map { row in
            String(row.map { tone -> Character in
                switch tone {
                case .foreground: "#"
                case .background: "o"
                case nil: "."
                }
            })
        }
    }

    func testClaudeCodeMascotMatchesTheBanner() {
        // The banner of Claude Code 2.1.330, read off the terminal:
        //  ▐▛███▛█
        // ▝▜██████▀
        //  ▝▝   ▝▝
        XCTAssertEqual(picture(.claudeCode), [
            "...#############..",
            "...##o#######o##..",
            ".#################",
            "...#############..",
            "...#.#.......#.#..",
            "..................",
        ])
    }

    func testMascotIsSymmetric() {
        for row in picture(.claudeCode) {
            // Painted pixels span x = 1...17, so the axis is x = 9.
            let chars = Array(row)
            for d in 0...8 {
                XCTAssertEqual(chars[9 - d] == ".", chars[min(9 + d, 17)] == ".", "row \(row) offset \(d)")
            }
        }
    }

    func testPaintedBoundsSkipEmptyEdges() {
        let bounds = TerminalBlockArt.claudeCode.paintedBounds
        XCTAssertEqual(bounds?.x, 1)
        XCTAssertEqual(bounds?.y, 0)
        XCTAssertEqual(bounds?.width, 17)
        XCTAssertEqual(bounds?.height, 5)
    }

    func testRunsMergeNeighbours() {
        let runs = TerminalBlockArt.claudeCode.runs
        XCTAssertEqual(runs.filter { $0.y == 2 }, [.init(y: 2, x: 1, length: 17, tone: .foreground)])
        XCTAssertEqual(runs.filter { $0.y == 1 }, [
            .init(y: 1, x: 3, length: 2, tone: .foreground),
            .init(y: 1, x: 5, length: 1, tone: .background),
            .init(y: 1, x: 6, length: 7, tone: .foreground),
            .init(y: 1, x: 13, length: 1, tone: .background),
            .init(y: 1, x: 14, length: 2, tone: .foreground),
        ])
    }

    func testEveryQuadrantGlyphDecodes() {
        for scalar in [0x2580, 0x2584, 0x2588, 0x258C, 0x2590] + Array(0x2596...0x259F) {
            let glyph = Character(UnicodeScalar(scalar)!)
            XCTAssertNotNil(TerminalBlockArt.quadrants(of: glyph), String(format: "U+%04X", scalar))
        }
        XCTAssertNil(TerminalBlockArt.quadrants(of: "x"))
    }

    func testMarkPerAgent() {
        XCTAssertEqual(AgentMark.of(.claude), .blocks(.claudeCode))
        XCTAssertEqual(AgentMark.of(.codex), .text(">_"))
    }
}
