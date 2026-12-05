import Foundation

/// The mark each agent's CLI draws for itself in the terminal, shown on the
/// agent's app row and on the folder that runs as the app.
///
/// Nothing here is a logo file: Claude Code prints its mascot in block
/// characters on its welcome banner, and Codex heads every session with `>_`.
/// The app draws those same characters, cell for cell, in the CLI's colors.
public enum AgentMark: Equatable, Sendable {
    /// Block-element art, decoded into terminal quadrants.
    case blocks(TerminalBlockArt)
    /// Art with a colour per square pixel: half blocks or braille.
    case pixels(TerminalPixelArt)
    /// Plain text in the terminal's monospaced font.
    case text(String)

    public static func of(_ kind: AgentKind) -> AgentMark {
        switch kind {
        case .claude: .blocks(.claudeCode)
        case .codex: .text(">_")
        case .grok: .pixels(.grokBuild)
        case .agy: .pixels(.antigravityCLI)
        }
    }
}

/// Art in which every pixel is square and has a colour of its own, as a
/// terminal paints half blocks (each cell two pixels tall: `▀` in the
/// foreground colour over the background colour) or braille (each cell two
/// dots wide and four tall).
public struct TerminalPixelArt: Equatable, Sendable {
    public let width: Int
    public let height: Int
    /// `0xRRGGBB` row by row; nil where nothing is painted.
    public let pixels: [UInt32?]

    public init(width: Int, height: Int, pixels: [UInt32?]) {
        self.width = width
        self.height = height
        self.pixels = pixels
    }

    public func pixel(x: Int, y: Int) -> UInt32? {
        guard x >= 0, y >= 0, x < width, y < height else { return nil }
        return pixels[y * width + x]
    }

    /// Half blocks (`▀`, `▄`, `█`) as the CLI prints them, with its 24-bit
    /// colours (`38;2;r;g;b`, `48;2;r;g;b`): a pixel column per cell and two
    /// pixel rows per line.
    public init(halfBlocks lines: [String]) {
        var cells: [[(top: UInt32?, bottom: UInt32?)]] = []
        for line in lines {
            var row: [(top: UInt32?, bottom: UInt32?)] = []
            var foreground: UInt32?
            var background: UInt32?
            var scalars = line.unicodeScalars[...]
            while let scalar = scalars.popFirst() {
                if scalar == "\u{1B}", scalars.first == "[" {
                    scalars.removeFirst()
                    var parameters = ""
                    while let next = scalars.popFirst(), next != "m" { parameters.unicodeScalars.append(next) }
                    let codes = parameters.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
                    var index = 0
                    while index < codes.count {
                        switch codes[index] {
                        case 0: foreground = nil; background = nil
                        case 39: foreground = nil
                        case 49: background = nil
                        case 38 where index + 4 < codes.count && codes[index + 1] == 2,
                             48 where index + 4 < codes.count && codes[index + 1] == 2:
                            let rgb = UInt32(codes[index + 2] & 0xFF) << 16 | UInt32(codes[index + 3] & 0xFF) << 8 | UInt32(codes[index + 4] & 0xFF)
                            if codes[index] == 38 { foreground = rgb } else { background = rgb }
                            index += 4
                        default: break
                        }
                        index += 1
                    }
                    continue
                }
                switch scalar {
                case "\u{2580}": row.append((foreground, background)) // ▀
                case "\u{2584}": row.append((background, foreground)) // ▄
                case "\u{2588}": row.append((foreground, foreground)) // █
                default: row.append((background, background))
                }
            }
            cells.append(row)
        }
        let width = cells.map(\.count).max() ?? 0
        var pixels = [UInt32?](repeating: nil, count: width * cells.count * 2)
        for (y, row) in cells.enumerated() {
            for (x, cell) in row.enumerated() {
                pixels[2 * y * width + x] = cell.top
                pixels[(2 * y + 1) * width + x] = cell.bottom
            }
        }
        self.init(width: width, height: cells.count * 2, pixels: pixels)
    }

    /// Braille in one colour: each cell's dots as two pixel columns and
    /// four pixel rows.
    public init(braille lines: [String], color: UInt32) {
        // Dots 1–8 by bit: (column, row) in the cell.
        let dots = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)]
        let width = 2 * (lines.map(\.unicodeScalars.count).max() ?? 0)
        var pixels = [UInt32?](repeating: nil, count: width * lines.count * 4)
        for (row, line) in lines.enumerated() {
            for (column, scalar) in line.unicodeScalars.enumerated() where (0x2800...0x28FF).contains(scalar.value) {
                let bits = scalar.value - 0x2800
                for (bit, dot) in dots.enumerated() where bits & (1 << UInt32(bit)) != 0 {
                    pixels[(4 * row + dot.1) * width + 2 * column + dot.0] = color
                }
            }
        }
        self.init(width: width, height: lines.count * 4, pixels: pixels)
    }

    /// Grok Build's logo, as the splash of Grok Build 1.0.92 prints it in
    /// braille, in its grey, rgb(108,108,108).
    public static let grokBuild = TerminalPixelArt(braille: [
        "\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{28C0}\u{28C0}\u{2840}\u{2800}\u{2800}\u{2800}\u{2880}\u{2804}",
        "\u{2800}\u{2800}\u{2800}\u{28E0}\u{28FE}\u{283F}\u{281B}\u{281B}\u{281B}\u{281B}\u{2880}\u{2874}\u{2801}\u{2800}",
        "\u{2800}\u{2800}\u{28FC}\u{285F}\u{2801}\u{2800}\u{2800}\u{2800}\u{2880}\u{2874}\u{283B}\u{28FF}\u{2840}\u{2800}",
        "\u{2800}\u{2800}\u{28FF}\u{2847}\u{2800}\u{2800}\u{2800}\u{2814}\u{2801}\u{2800}\u{2800}\u{28FF}\u{2847}\u{2800}",
        "\u{2800}\u{2800}\u{28B9}\u{28F7}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2880}\u{28F4}\u{287F}\u{2800}\u{2800}",
        "\u{2800}\u{2880}\u{281E}\u{2801}\u{2820}\u{28B6}\u{28F6}\u{28F6}\u{28F6}\u{283F}\u{280B}\u{2800}\u{2800}\u{2800}",
        "\u{2810}\u{2801}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}\u{2800}",
    ], color: 0x6C6C6C)

    /// The Antigravity CLI's "A", as the banner of Antigravity CLI 1.5.22
    /// prints it in half blocks, each in its own colour.
    public static let antigravityCLI = TerminalPixelArt(halfBlocks: [
            "      \u{1B}[0m\u{1B}[38;2;219;177;49m▄\u{1B}[0m\u{1B}[38;2;242;146;46m\u{1B}[48;2;246;145;46m▀\u{1B}[0m\u{1B}[38;2;240;114;54m\u{1B}[48;2;243;115;55m▀\u{1B}[0m\u{1B}[38;2;240;88;59m▄\u{1B}[0m",
            "     \u{1B}[0m\u{1B}[38;2;158;195;69m\u{1B}[48;2;134;198;78m▀\u{1B}[0m\u{1B}[38;2;181;180;62m\u{1B}[48;2;117;180;94m▀\u{1B}[0m\u{1B}[38;2;226;153;61m\u{1B}[48;2;204;149;77m▀\u{1B}[0m\u{1B}[38;2;246;122;52m\u{1B}[48;2;239;121;71m▀\u{1B}[0m\u{1B}[38;2;248;106;53m\u{1B}[48;2;225;102;82m▀\u{1B}[0m\u{1B}[38;2;239;84;66m\u{1B}[48;2;225;79;89m▀\u{1B}[0m",
            "    \u{1B}[0m\u{1B}[38;2;124;194;81m\u{1B}[48;2;128;198;84m▀\u{1B}[0m\u{1B}[38;2;113;194;92m\u{1B}[48;2;84;184;129m▀\u{1B}[0m\u{1B}[38;2;92;169;143m\u{1B}[48;2;64;151;222m▀\u{1B}[0m\u{1B}[38;2;92;145;179m▀\u{1B}[0m\u{1B}[38;2;131;115;176m▀\u{1B}[0m\u{1B}[38;2;116;111;195m\u{1B}[48;2;74;126;228m▀\u{1B}[0m\u{1B}[38;2;153;93;168m\u{1B}[48;2;112;110;206m▀\u{1B}[0m\u{1B}[38;2;156;91;151m\u{1B}[48;2;143;100;180m▀\u{1B}[0m",
            "   \u{1B}[0m\u{1B}[38;2;109;198;148m▄\u{1B}[0m\u{1B}[38;2;97;195;125m\u{1B}[48;2;98;186;213m▀\u{1B}[0m\u{1B}[38;2;67;174;171m\u{1B}[48;2;71;168;220m▀\u{1B}[0m    \u{1B}[0m\u{1B}[38;2;74;128;234m\u{1B}[48;2;61;137;251m▀\u{1B}[0m\u{1B}[38;2;108;115;216m\u{1B}[48;2;74;129;240m▀\u{1B}[0m\u{1B}[38;2;101;121;225m▄\u{1B}[0m",
            "  \u{1B}[0m\u{1B}[38;2;103;185;244m▄\u{1B}[0m\u{1B}[38;2;107;199;163m\u{1B}[48;2;100;182;246m▀\u{1B}[0m\u{1B}[38;2;100;182;246m▀\u{1B}[0m      \u{1B}[0m\u{1B}[38;2;56;134;251m▀\u{1B}[0m\u{1B}[38;2;72;129;244m\u{1B}[48;2;56;131;249m▀\u{1B}[0m\u{1B}[38;2;61;133;252m▄\u{1B}[0m",
    ])

    /// Smallest pixel rectangle holding every painted pixel; nil for empty art.
    public var paintedBounds: (x: Int, y: Int, width: Int, height: Int)? {
        var minX = width, minY = height, maxX = -1, maxY = -1
        for y in 0..<height {
            for x in 0..<width where pixels[y * width + x] != nil {
                minX = min(minX, x)
                maxX = max(maxX, x)
                minY = min(minY, y)
                maxY = max(maxY, y)
            }
        }
        guard maxX >= 0 else { return nil }
        return (minX, minY, maxX - minX + 1, maxY - minY + 1)
    }
}

/// Art made of Unicode block elements (U+2580–U+259F), as a terminal paints it.
///
/// Every cell splits into 2×2 quadrants, so a glyph row of `n` cells is a pixel
/// row `2n` wide and two pixels tall. A terminal cell is about twice as tall as
/// it is wide, so each pixel is too: draw a pixel `w` wide and `2w` tall.
public struct TerminalBlockArt: Equatable, Sendable {
    /// One cell position, in glyph rows and columns.
    public struct Cell: Hashable, Sendable {
        public let row: Int
        public let column: Int
        public init(row: Int, column: Int) {
            self.row = row
            self.column = column
        }
    }

    /// What a pixel shows: the glyph's foreground, or the background colour a
    /// cell was given (the empty quadrants of such a cell show it).
    public enum Tone: Equatable, Sendable {
        case foreground
        case background
    }

    /// A horizontal run of same-tone pixels, in pixel coordinates.
    public struct Run: Equatable, Sendable {
        public let y: Int
        public let x: Int
        public let length: Int
        public let tone: Tone
        public init(y: Int, x: Int, length: Int, tone: Tone) {
            self.y = y
            self.x = x
            self.length = length
            self.tone = tone
        }
    }

    /// The glyphs, one string per terminal row.
    public let rows: [String]
    /// Cells the CLI paints with a background colour of their own.
    public let backgroundCells: Set<Cell>
    /// The foreground as `0xRRGGBB`.
    public let foreground: UInt32
    /// The cell background as `0xRRGGBB`.
    public let background: UInt32

    public init(rows: [String], backgroundCells: Set<Cell> = [], foreground: UInt32, background: UInt32 = 0) {
        self.rows = rows
        self.backgroundCells = backgroundCells
        self.foreground = foreground
        self.background = background
    }

    /// Claude Code's mascot in its default pose, as the welcome banner of
    /// Claude Code 2.1.330 prints it. The eye cells sit on `clawd_background`
    /// (black in every theme), so the one empty quadrant in each is an eye.
    /// The body is the `clawd_body` colour, rgb(215,119,87).
    public static let claudeCode = TerminalBlockArt(
        rows: [
            " \u{2590}\u{259B}\u{2588}\u{2588}\u{2588}\u{259B}\u{2588}",
            "\u{259D}\u{259C}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2580}",
            " \u{259D}\u{259D}   \u{259D}\u{259D} ",
        ],
        backgroundCells: Set((2...7).map { Cell(row: 0, column: $0) } + (2...6).map { Cell(row: 1, column: $0) }),
        foreground: 0xD77757,
        background: 0x000000
    )

    /// Filled quadrants of a block element: upper left, upper right, lower
    /// left, lower right. Nil for a character that is not one.
    public static func quadrants(of glyph: Character) -> (ul: Bool, ur: Bool, ll: Bool, lr: Bool)? {
        switch glyph {
        case " ": (false, false, false, false)
        case "\u{2580}": (true, true, false, false) // ▀
        case "\u{2584}": (false, false, true, true) // ▄
        case "\u{2588}": (true, true, true, true) // █
        case "\u{258C}": (true, false, true, false) // ▌
        case "\u{2590}": (false, true, false, true) // ▐
        case "\u{2596}": (false, false, true, false) // ▖
        case "\u{2597}": (false, false, false, true) // ▗
        case "\u{2598}": (true, false, false, false) // ▘
        case "\u{2599}": (true, false, true, true) // ▙
        case "\u{259A}": (true, false, false, true) // ▚
        case "\u{259B}": (true, true, true, false) // ▛
        case "\u{259C}": (true, true, false, true) // ▜
        case "\u{259D}": (false, true, false, false) // ▝
        case "\u{259E}": (false, true, true, false) // ▞
        case "\u{259F}": (false, true, true, true) // ▟
        default: nil
        }
    }

    /// Pixel grid size: two pixels per cell each way.
    public var pixelWidth: Int { 2 * (rows.map(\.count).max() ?? 0) }
    public var pixelHeight: Int { 2 * rows.count }

    /// Tone of each pixel, `nil` where nothing is painted. Indexed `[y][x]`.
    public var pixels: [[Tone?]] {
        var grid = [[Tone?]](repeating: [Tone?](repeating: nil, count: pixelWidth), count: pixelHeight)
        for (row, line) in rows.enumerated() {
            for (column, glyph) in line.enumerated() {
                guard let q = Self.quadrants(of: glyph) else { continue }
                let painted = backgroundCells.contains(Cell(row: row, column: column))
                let filled = [(0, 0, q.ul), (1, 0, q.ur), (0, 1, q.ll), (1, 1, q.lr)]
                for (dx, dy, on) in filled {
                    let tone: Tone? = on ? .foreground : (painted ? .background : nil)
                    grid[2 * row + dy][2 * column + dx] = tone
                }
            }
        }
        return grid
    }

    /// The painted pixels as horizontal runs, row by row.
    public var runs: [Run] {
        var result: [Run] = []
        for (y, line) in pixels.enumerated() {
            var x = 0
            while x < line.count {
                guard let tone = line[x] else { x += 1; continue }
                var end = x + 1
                while end < line.count, line[end] == tone { end += 1 }
                result.append(Run(y: y, x: x, length: end - x, tone: tone))
                x = end
            }
        }
        return result
    }

    /// Smallest pixel rectangle holding every painted pixel, as
    /// `(x, y, width, height)`; nil for empty art.
    public var paintedBounds: (x: Int, y: Int, width: Int, height: Int)? {
        let all = runs
        guard let minX = all.map(\.x).min(),
              let maxX = all.map({ $0.x + $0.length }).max(),
              let minY = all.map(\.y).min(),
              let maxY = all.map(\.y).max() else { return nil }
        return (minX, minY, maxX - minX, maxY - minY + 1)
    }
}
