package app.local1st.muxview.ui

import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import app.local1st.muxview.agent.AgentKind
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * The mark each agent's CLI draws for itself in the terminal, shown beside the app's title.
 *
 * Nothing here is a logo file: Claude Code prints its mascot in block characters on its welcome
 * banner, Codex heads every session with `>_`, Grok Build's splash draws its logo in braille and
 * the Antigravity CLI's banner its "A" in half blocks. The app draws those same characters, cell
 * for cell, in the CLI's colours, as `AgentMark` in MuxviewCore does on iOS.
 */
internal sealed interface AgentMark {
    /** Block-element art, decoded into terminal quadrants. */
    data class Blocks(val art: TerminalBlockArt) : AgentMark

    /** Art with a colour per square pixel: half blocks or braille. */
    data class Pixels(val art: TerminalPixelArt) : AgentMark

    /** Plain text in the terminal's monospaced font. */
    data class Text(val text: String) : AgentMark

    companion object {
        val CLAUDE: AgentMark = Blocks(TerminalBlockArt.CLAUDE_CODE)
        val CODEX: AgentMark = Text(">_")
        val GROK: AgentMark = Pixels(TerminalPixelArt.GROK_BUILD)
        val AGY: AgentMark = Pixels(TerminalPixelArt.ANTIGRAVITY_CLI)

        /** The mark of [kind]'s CLI. */
        fun of(kind: AgentKind): AgentMark = when (kind) {
            AgentKind.CLAUDE -> CLAUDE
            AgentKind.CODEX -> CODEX
            AgentKind.GROK -> GROK
            AgentKind.AGY -> AGY
        }
    }
}

/**
 * Art in which every pixel is square and has a colour of its own, as a terminal paints half
 * blocks (each cell two pixels tall: `▀` in the foreground colour over the background colour) or
 * braille (each cell two dots wide and four tall). As `TerminalPixelArt` in MuxviewCore on iOS.
 */
internal data class TerminalPixelArt(
    val width: Int,
    val height: Int,
    /** `0xRRGGBB` row by row; null where nothing is painted. */
    val pixels: List<Int?>,
) {
    fun pixel(x: Int, y: Int): Int? = if (x < 0 || y < 0 || x >= width || y >= height) null else pixels[y * width + x]

    data class Bounds(val x: Int, val y: Int, val width: Int, val height: Int)

    /** A row's stretch of one colour. */
    data class Run(val y: Int, val x: Int, val length: Int, val color: Int)

    /** Smallest pixel rectangle holding every painted pixel; null for empty art. */
    val paintedBounds: Bounds?
        get() {
            var minX = width
            var minY = height
            var maxX = -1
            var maxY = -1
            for (y in 0 until height) {
                for (x in 0 until width) {
                    if (pixels[y * width + x] == null) continue
                    minX = minOf(minX, x)
                    maxX = maxOf(maxX, x)
                    minY = minOf(minY, y)
                    maxY = maxOf(maxY, y)
                }
            }
            if (maxX < 0) return null
            return Bounds(minX, minY, maxX - minX + 1, maxY - minY + 1)
        }

    /** Every row's runs of one colour, so a fill per colour leaves no seams between neighbours. */
    val runs: List<Run>
        get() = buildList {
            for (y in 0 until height) {
                var x = 0
                while (x < width) {
                    val color = pixel(x, y)
                    if (color == null) {
                        x++
                        continue
                    }
                    var end = x + 1
                    while (end < width && pixel(end, y) == color) end++
                    add(Run(y, x, end - x, color))
                    x = end
                }
            }
        }

    companion object {
        /**
         * Half blocks (`▀`, `▄`, `█`) as the CLI prints them, with its 24-bit colours
         * (`38;2;r;g;b`, `48;2;r;g;b`): a pixel column per cell and two pixel rows per line.
         */
        fun halfBlocks(lines: List<String>): TerminalPixelArt {
            val cells = lines.map { line ->
                val row = ArrayList<Pair<Int?, Int?>>()
                var foreground: Int? = null
                var background: Int? = null
                var at = 0
                while (at < line.length) {
                    val char = line[at++]
                    if (char == '\u001B' && at < line.length && line[at] == '[') {
                        at++
                        val start = at
                        while (at < line.length && line[at] != 'm') at++
                        val codes = line.substring(start, at).split(';').map { it.toIntOrNull() ?: 0 }
                        if (at < line.length) at++
                        var index = 0
                        while (index < codes.size) {
                            when (codes[index]) {
                                0 -> {
                                    foreground = null
                                    background = null
                                }
                                39 -> foreground = null
                                49 -> background = null
                                38, 48 -> if (index + 4 < codes.size && codes[index + 1] == 2) {
                                    val rgb = ((codes[index + 2] and 0xFF) shl 16) or
                                        ((codes[index + 3] and 0xFF) shl 8) or
                                        (codes[index + 4] and 0xFF)
                                    if (codes[index] == 38) foreground = rgb else background = rgb
                                    index += 4
                                }
                            }
                            index++
                        }
                        continue
                    }
                    row += when (char) {
                        '\u2580' -> foreground to background // ▀
                        '\u2584' -> background to foreground // ▄
                        '\u2588' -> foreground to foreground // █
                        else -> background to background
                    }
                }
                row
            }
            val width = cells.maxOfOrNull { it.size } ?: 0
            val pixels = arrayOfNulls<Int>(width * cells.size * 2)
            cells.forEachIndexed { y, row ->
                row.forEachIndexed { x, (top, bottom) ->
                    pixels[2 * y * width + x] = top
                    pixels[(2 * y + 1) * width + x] = bottom
                }
            }
            return TerminalPixelArt(width, cells.size * 2, pixels.toList())
        }

        /** Braille in one colour: each cell's dots as two pixel columns and four pixel rows. */
        fun braille(lines: List<String>, color: Int): TerminalPixelArt {
            // Dots 1–8 by bit: (column, row) in the cell.
            val dots = listOf(0 to 0, 0 to 1, 0 to 2, 1 to 0, 1 to 1, 1 to 2, 0 to 3, 1 to 3)
            val width = 2 * (lines.maxOfOrNull { it.length } ?: 0)
            val pixels = arrayOfNulls<Int>(width * lines.size * 4)
            lines.forEachIndexed { row, line ->
                line.forEachIndexed { column, char ->
                    if (char.code !in 0x2800..0x28FF) return@forEachIndexed
                    val bits = char.code - 0x2800
                    dots.forEachIndexed { bit, (dx, dy) ->
                        if ((bits and (1 shl bit)) != 0) pixels[(4 * row + dy) * width + 2 * column + dx] = color
                    }
                }
            }
            return TerminalPixelArt(width, lines.size * 4, pixels.toList())
        }

        /** Grok Build's logo, as the splash of Grok Build 1.0.92 prints it in braille, in its grey, rgb(108,108,108). */
        val GROK_BUILD = braille(
            listOf(
                "\u2800\u2800\u2800\u2800\u2800\u2800\u28C0\u28C0\u2840\u2800\u2800\u2800\u2880\u2804",
                "\u2800\u2800\u2800\u28E0\u28FE\u283F\u281B\u281B\u281B\u281B\u2880\u2874\u2801\u2800",
                "\u2800\u2800\u28FC\u285F\u2801\u2800\u2800\u2800\u2880\u2874\u283B\u28FF\u2840\u2800",
                "\u2800\u2800\u28FF\u2847\u2800\u2800\u2800\u2814\u2801\u2800\u2800\u28FF\u2847\u2800",
                "\u2800\u2800\u28B9\u28F7\u2800\u2800\u2800\u2800\u2800\u2880\u28F4\u287F\u2800\u2800",
                "\u2800\u2880\u281E\u2801\u2820\u28B6\u28F6\u28F6\u28F6\u283F\u280B\u2800\u2800\u2800",
                "\u2810\u2801\u2800\u2800\u2800\u2800\u2800\u2800\u2800\u2800\u2800\u2800\u2800\u2800",
            ),
            color = 0x6C6C6C,
        )

        /** The Antigravity CLI's "A", as the banner of Antigravity CLI 1.5.22 prints it in half blocks, each in its own colour. */
        val ANTIGRAVITY_CLI = halfBlocks(
            listOf(
                "      \u001B[0m\u001B[38;2;219;177;49m▄\u001B[0m\u001B[38;2;242;146;46m\u001B[48;2;246;145;46m▀\u001B[0m\u001B[38;2;240;114;54m\u001B[48;2;243;115;55m▀\u001B[0m\u001B[38;2;240;88;59m▄\u001B[0m",
                "     \u001B[0m\u001B[38;2;158;195;69m\u001B[48;2;134;198;78m▀\u001B[0m\u001B[38;2;181;180;62m\u001B[48;2;117;180;94m▀\u001B[0m\u001B[38;2;226;153;61m\u001B[48;2;204;149;77m▀\u001B[0m\u001B[38;2;246;122;52m\u001B[48;2;239;121;71m▀\u001B[0m\u001B[38;2;248;106;53m\u001B[48;2;225;102;82m▀\u001B[0m\u001B[38;2;239;84;66m\u001B[48;2;225;79;89m▀\u001B[0m",
                "    \u001B[0m\u001B[38;2;124;194;81m\u001B[48;2;128;198;84m▀\u001B[0m\u001B[38;2;113;194;92m\u001B[48;2;84;184;129m▀\u001B[0m\u001B[38;2;92;169;143m\u001B[48;2;64;151;222m▀\u001B[0m\u001B[38;2;92;145;179m▀\u001B[0m\u001B[38;2;131;115;176m▀\u001B[0m\u001B[38;2;116;111;195m\u001B[48;2;74;126;228m▀\u001B[0m\u001B[38;2;153;93;168m\u001B[48;2;112;110;206m▀\u001B[0m\u001B[38;2;156;91;151m\u001B[48;2;143;100;180m▀\u001B[0m",
                "   \u001B[0m\u001B[38;2;109;198;148m▄\u001B[0m\u001B[38;2;97;195;125m\u001B[48;2;98;186;213m▀\u001B[0m\u001B[38;2;67;174;171m\u001B[48;2;71;168;220m▀\u001B[0m    \u001B[0m\u001B[38;2;74;128;234m\u001B[48;2;61;137;251m▀\u001B[0m\u001B[38;2;108;115;216m\u001B[48;2;74;129;240m▀\u001B[0m\u001B[38;2;101;121;225m▄\u001B[0m",
                "  \u001B[0m\u001B[38;2;103;185;244m▄\u001B[0m\u001B[38;2;107;199;163m\u001B[48;2;100;182;246m▀\u001B[0m\u001B[38;2;100;182;246m▀\u001B[0m      \u001B[0m\u001B[38;2;56;134;251m▀\u001B[0m\u001B[38;2;72;129;244m\u001B[48;2;56;131;249m▀\u001B[0m\u001B[38;2;61;133;252m▄\u001B[0m",
            ),
        )
    }
}

/**
 * Art made of Unicode block elements (U+2580–U+259F), as a terminal paints it.
 *
 * Every cell splits into 2×2 quadrants, so a glyph row of `n` cells is a pixel row `2n` wide and
 * two pixels tall. A terminal cell is about twice as tall as it is wide, so each pixel is too:
 * draw a pixel `w` wide and `2w` tall.
 */
internal data class TerminalBlockArt(
    /** The glyphs, one string per terminal row. */
    val rows: List<String>,
    /** Cells (row to column) the CLI paints with a background colour of their own. */
    val backgroundCells: Set<Pair<Int, Int>> = emptySet(),
    /** The foreground as `0xRRGGBB`. */
    val foreground: Int,
    /** The cell background as `0xRRGGBB`. */
    val background: Int = 0,
) {
    enum class Tone { FOREGROUND, BACKGROUND }

    /** A horizontal run of same-tone pixels, in pixel coordinates. */
    data class Run(val y: Int, val x: Int, val length: Int, val tone: Tone)

    data class Bounds(val x: Int, val y: Int, val width: Int, val height: Int)

    val pixelWidth: Int get() = 2 * (rows.maxOfOrNull { it.length } ?: 0)
    val pixelHeight: Int get() = 2 * rows.size

    /** Tone of each pixel, null where nothing is painted. Indexed `[y][x]`. */
    val pixels: List<List<Tone?>>
        get() {
            val grid = Array(pixelHeight) { arrayOfNulls<Tone>(pixelWidth) }
            rows.forEachIndexed { row, line ->
                line.forEachIndexed { column, glyph ->
                    val q = quadrants(glyph) ?: return@forEachIndexed
                    val painted = (row to column) in backgroundCells
                    // Upper left, upper right, lower left, lower right.
                    val offsets = listOf(0 to 0, 1 to 0, 0 to 1, 1 to 1)
                    offsets.forEachIndexed { i, (dx, dy) ->
                        grid[2 * row + dy][2 * column + dx] = when {
                            q[i] -> Tone.FOREGROUND
                            painted -> Tone.BACKGROUND
                            else -> null
                        }
                    }
                }
            }
            return grid.map { it.toList() }
        }

    /** The painted pixels as horizontal runs, row by row. */
    val runs: List<Run>
        get() = buildList {
            pixels.forEachIndexed { y, line ->
                var x = 0
                while (x < line.size) {
                    val tone = line[x]
                    if (tone == null) { x++; continue }
                    var end = x + 1
                    while (end < line.size && line[end] == tone) end++
                    add(Run(y, x, end - x, tone))
                    x = end
                }
            }
        }

    /** Smallest pixel rectangle holding every painted pixel; null for empty art. */
    val paintedBounds: Bounds?
        get() {
            val all = runs
            if (all.isEmpty()) return null
            val minX = all.minOf { it.x }
            val maxX = all.maxOf { it.x + it.length }
            val minY = all.minOf { it.y }
            val maxY = all.maxOf { it.y }
            return Bounds(minX, minY, maxX - minX, maxY - minY + 1)
        }

    companion object {
        /**
         * Claude Code's mascot in its default pose, as the welcome banner of Claude Code 2.1.330
         * prints it. The eye cells sit on `clawd_background` (black in every theme), so the one
         * empty quadrant in each is an eye. The body is the `clawd_body` colour, rgb(215,119,87).
         */
        val CLAUDE_CODE = TerminalBlockArt(
            rows = listOf(
                " ▐▛███▛█",
                "▝▜██████▀",
                " ▝▝   ▝▝ ",
            ),
            backgroundCells = (2..7).map { 0 to it }.toSet() + (2..6).map { 1 to it },
            foreground = 0xD77757,
            background = 0x000000,
        )

        /** Filled quadrants (UL, UR, LL, LR) of a block element; null for any other character. */
        fun quadrants(glyph: Char): BooleanArray? = when (glyph) {
            ' ' -> booleanArrayOf(false, false, false, false)
            '▀' -> booleanArrayOf(true, true, false, false) // ▀
            '▄' -> booleanArrayOf(false, false, true, true) // ▄
            '█' -> booleanArrayOf(true, true, true, true) // █
            '▌' -> booleanArrayOf(true, false, true, false) // ▌
            '▐' -> booleanArrayOf(false, true, false, true) // ▐
            '▖' -> booleanArrayOf(false, false, true, false) // ▖
            '▗' -> booleanArrayOf(false, false, false, true) // ▗
            '▘' -> booleanArrayOf(true, false, false, false) // ▘
            '▙' -> booleanArrayOf(true, false, true, true) // ▙
            '▚' -> booleanArrayOf(true, false, false, true) // ▚
            '▛' -> booleanArrayOf(true, true, true, false) // ▛
            '▜' -> booleanArrayOf(true, true, false, true) // ▜
            '▝' -> booleanArrayOf(false, true, false, false) // ▝
            '▞' -> booleanArrayOf(false, true, true, false) // ▞
            '▟' -> booleanArrayOf(false, true, true, true) // ▟
            else -> null
        }
    }
}

/** How much of the icon box a mark may span, like the glyph inside a Material icon. */
private const val MARK_FILL = 0.94f

/** Text marks are solid strokes, so they span less to weigh the same as block art. */
private const val TEXT_FILL = 0.8f

/**
 * Draws [mark] in the icon slot. Block art keeps the CLI's own colours; text takes [textColor],
 * like the terminal's foreground.
 */
@Composable
internal fun AgentMarkIcon(mark: AgentMark, textColor: Color, modifier: Modifier = Modifier) {
    when (mark) {
        is AgentMark.Blocks -> BlockArtIcon(mark.art, modifier)
        is AgentMark.Pixels -> PixelArtIcon(mark.art, modifier)
        is AgentMark.Text -> TextMarkIcon(mark.text, textColor, modifier)
    }
}

/** Square pixels, each in its own colour, as the terminal paints half blocks and braille dots. */
@Composable
private fun PixelArtIcon(art: TerminalPixelArt, modifier: Modifier) {
    val runs = remember(art) { art.runs }
    val bounds = remember(art) { art.paintedBounds } ?: return
    Canvas(modifier) {
        val side = min(size.width, size.height)
        var pixel = side * MARK_FILL / maxOf(bounds.width, bounds.height)
        // Whole device pixels keep the edges crisp, unless that shrinks the mark a lot.
        val snapped = floor(pixel)
        if (snapped >= pixel * 0.85f) pixel = snapped
        val originX = ((size.width - pixel * bounds.width) / 2).roundToInt().toFloat()
        val originY = ((size.height - pixel * bounds.height) / 2).roundToInt().toFloat()
        // One fill per colour, so neighbouring runs leave no hairline seams.
        val paths = LinkedHashMap<Int, Path>()
        for (run in runs) {
            val left = originX + (run.x - bounds.x) * pixel
            val top = originY + (run.y - bounds.y) * pixel
            paths.getOrPut(run.color) { Path() }.addRect(Rect(left, top, left + run.length * pixel, top + pixel))
        }
        for ((color, path) in paths) drawPath(path, Color(0xFF000000.toInt() or color))
    }
}

@Composable
private fun BlockArtIcon(art: TerminalBlockArt, modifier: Modifier) {
    val runs = remember(art) { art.runs }
    val bounds = remember(art) { art.paintedBounds } ?: return
    Canvas(modifier) {
        val side = min(size.width, size.height)
        // A terminal pixel is a quadrant of a cell: twice as tall as it is wide.
        var pixel = min(side * MARK_FILL / bounds.width, side * MARK_FILL / (bounds.height * 2))
        // Whole device pixels keep the edges crisp, unless that shrinks the mark a lot.
        val snapped = floor(pixel)
        if (snapped >= pixel * 0.85f) pixel = snapped
        val width = pixel * bounds.width
        val height = pixel * 2 * bounds.height
        val originX = ((size.width - width) / 2).roundToInt().toFloat()
        val originY = ((size.height - height) / 2).roundToInt().toFloat()
        val foreground = Path()
        val background = Path()
        for (run in runs) {
            val left = originX + (run.x - bounds.x) * pixel
            val top = originY + (run.y - bounds.y) * pixel * 2
            val rect = Rect(left, top, left + run.length * pixel, top + pixel * 2)
            if (run.tone == TerminalBlockArt.Tone.FOREGROUND) foreground.addRect(rect) else background.addRect(rect)
        }
        // One fill per tone, so neighbouring runs leave no hairline seams.
        drawPath(background, Color(0xFF000000.toInt() or art.background))
        drawPath(foreground, Color(0xFF000000.toInt() or art.foreground))
    }
}

@Composable
private fun TextMarkIcon(text: String, color: Color, modifier: Modifier) {
    val paint = remember {
        Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD) }
    }
    val ink = remember { android.graphics.Rect() }
    Canvas(modifier) {
        paint.color = color.toArgb()
        // Size the glyphs by their ink, then centre the ink, not the line box:
        // `_` hangs below the baseline and `>` sits above it.
        paint.textSize = 100f
        paint.getTextBounds(text, 0, text.length, ink)
        if (ink.width() <= 0 || ink.height() <= 0) return@Canvas
        paint.textSize = 100f * min(size.width * TEXT_FILL / ink.width(), size.height * TEXT_FILL / ink.height())
        paint.getTextBounds(text, 0, text.length, ink)
        drawIntoCanvas {
            it.nativeCanvas.drawText(
                text,
                (size.width - ink.width()) / 2f - ink.left,
                (size.height - ink.height()) / 2f - ink.top,
                paint,
            )
        }
    }
}
