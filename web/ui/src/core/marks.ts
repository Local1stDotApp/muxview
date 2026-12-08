// The mark each agent's CLI draws for itself in the terminal, as the apps
// draw it (MuxviewCore's AgentMark): nothing here is a logo file. Claude
// Code prints its mascot in block characters on its welcome banner, Codex
// heads every session with `>_`, Grok Build's splash prints its logo in
// braille and the Antigravity CLI's banner its "A" in half blocks. The page
// draws those same characters, cell for cell, in the CLI's colours.

/** Painted pixels as runs: x, y, length, colour (`#rrggbb`, or "" for the text colour). */
export interface MarkArt {
  width: number;
  height: number;
  /** How tall a pixel is for its width: 2 for block quadrants (a terminal cell is twice as tall as wide), 1 otherwise. */
  aspect: number;
  runs: { x: number; y: number; length: number; color: string }[];
}

export type Mark = { text: string } | { art: MarkArt };

const hex = (rgb: number): string => "#" + rgb.toString(16).padStart(6, "0");

function runsOf(width: number, height: number, pixel: (x: number, y: number) => string | null): MarkArt["runs"] {
  const runs: MarkArt["runs"] = [];
  for (let y = 0; y < height; y++) {
    let x = 0;
    while (x < width) {
      const color = pixel(x, y);
      if (color === null) {
        x++;
        continue;
      }
      let end = x + 1;
      while (end < width && pixel(end, y) === color) end++;
      runs.push({ x, y, length: end - x, color });
      x = end;
    }
  }
  return runs;
}

/** Fills of a block element's quadrants: upper left, upper right, lower left, lower right. */
const QUADRANTS: Record<string, [boolean, boolean, boolean, boolean]> = {
  " ": [false, false, false, false],
  "▀": [true, true, false, false],
  "▄": [false, false, true, true],
  "█": [true, true, true, true],
  "▌": [true, false, true, false],
  "▐": [false, true, false, true],
  "▖": [false, false, true, false],
  "▗": [false, false, false, true],
  "▘": [true, false, false, false],
  "▙": [true, false, true, true],
  "▚": [true, false, false, true],
  "▛": [true, true, true, false],
  "▜": [true, true, false, true],
  "▝": [false, true, false, false],
  "▞": [false, true, true, false],
  "▟": [false, true, true, true],
};

/** Block-element art: every cell is 2×2 quadrants; [painted] cells show their background colour in the empty ones. */
function blockArt(rows: string[], painted: Set<string>, foreground: number, background: number): MarkArt {
  const width = 2 * Math.max(...rows.map((row) => [...row].length));
  const height = 2 * rows.length;
  const grid: (string | null)[] = new Array(width * height).fill(null);
  rows.forEach((line, row) => {
    [...line].forEach((glyph, column) => {
      const fill = QUADRANTS[glyph];
      if (!fill) return;
      const bg = painted.has(`${row}:${column}`);
      fill.forEach((on, quadrant) => {
        const x = 2 * column + (quadrant % 2);
        const y = 2 * row + (quadrant >> 1);
        grid[y * width + x] = on ? hex(foreground) : bg ? hex(background) : null;
      });
    });
  });
  return { width, height, aspect: 2, runs: runsOf(width, height, (x, y) => grid[y * width + x]) };
}

/** Half blocks with 24-bit colours, as the CLI prints them: one pixel column per cell, two pixel rows per line. */
function halfBlocks(lines: string[]): MarkArt {
  const cells: [number | null, number | null][][] = [];
  for (const line of lines) {
    const row: [number | null, number | null][] = [];
    let foreground: number | null = null;
    let background: number | null = null;
    for (let at = 0; at < line.length; at++) {
      const char = line[at];
      if (char === "\u001b" && line[at + 1] === "[") {
        const end = line.indexOf("m", at);
        const codes = line.slice(at + 2, end).split(";").map((code) => Number(code) || 0);
        for (let index = 0; index < codes.length; index++) {
          const code = codes[index];
          if (code === 0) foreground = background = null;
          else if (code === 39) foreground = null;
          else if (code === 49) background = null;
          else if ((code === 38 || code === 48) && codes[index + 1] === 2 && index + 4 < codes.length) {
            const rgb = ((codes[index + 2] & 255) << 16) | ((codes[index + 3] & 255) << 8) | (codes[index + 4] & 255);
            if (code === 38) foreground = rgb;
            else background = rgb;
            index += 4;
          }
        }
        at = end;
        continue;
      }
      if (char === "▀") row.push([foreground, background]);
      else if (char === "▄") row.push([background, foreground]);
      else if (char === "█") row.push([foreground, foreground]);
      else row.push([background, background]);
    }
    cells.push(row);
  }
  const width = Math.max(...cells.map((row) => row.length));
  const height = cells.length * 2;
  const pixel = (x: number, y: number): string | null => {
    const value = cells[y >> 1]?.[x]?.[y & 1] ?? null;
    return value === null ? null : hex(value);
  };
  return { width, height, aspect: 1, runs: runsOf(width, height, pixel) };
}

/** Braille in one colour: each cell's dots as two pixel columns and four pixel rows. */
function braille(lines: string[], color: number): MarkArt {
  const dots: [number, number][] = [[0, 0], [0, 1], [0, 2], [1, 0], [1, 1], [1, 2], [0, 3], [1, 3]];
  const width = 2 * Math.max(...lines.map((line) => [...line].length));
  const height = 4 * lines.length;
  const grid: (string | null)[] = new Array(width * height).fill(null);
  lines.forEach((line, row) => {
    [...line].forEach((char, column) => {
      const code = char.codePointAt(0) ?? 0;
      if (code < 0x2800 || code > 0x28ff) return;
      const bits = code - 0x2800;
      dots.forEach(([dx, dy], bit) => {
        if (bits & (1 << bit)) grid[(4 * row + dy) * width + 2 * column + dx] = hex(color);
      });
    });
  });
  return { width, height, aspect: 1, runs: runsOf(width, height, (x, y) => grid[y * width + x]) };
}

/** Only the painted part, so marks of different sizes line up in a row's icon square. */
function trimmed(art: MarkArt): MarkArt {
  if (art.runs.length === 0) return art;
  const minX = Math.min(...art.runs.map((run) => run.x));
  const maxX = Math.max(...art.runs.map((run) => run.x + run.length));
  const minY = Math.min(...art.runs.map((run) => run.y));
  const maxY = Math.max(...art.runs.map((run) => run.y)) + 1;
  return {
    width: maxX - minX,
    height: maxY - minY,
    aspect: art.aspect,
    runs: art.runs.map((run) => ({ ...run, x: run.x - minX, y: run.y - minY })),
  };
}

/** Claude Code's mascot in its default pose, as the welcome banner of Claude Code 2.1.330 prints it; the eye cells sit on black. */
const claude = trimmed(
  blockArt(
    [" ▐▛███▛█", "▝▜██████▀", " ▝▝   ▝▝ "],
    new Set([...[2, 3, 4, 5, 6, 7].map((column) => `0:${column}`), ...[2, 3, 4, 5, 6].map((column) => `1:${column}`)]),
    0xd77757,
    0x000000,
  ),
);

/** Grok Build's logo, as the splash of Grok Build 1.0.92 prints it in braille, in its grey. */
const grok = trimmed(
  braille(
    [
      "⠀⠀⠀⠀⠀⠀⣀⣀⡀⠀⠀⠀⢀⠄",
      "⠀⠀⠀⣠⣾⠿⠛⠛⠛⠛⢀⡴⠁⠀",
      "⠀⠀⣼⡟⠁⠀⠀⠀⢀⡴⠻⣿⡀⠀",
      "⠀⠀⣿⡇⠀⠀⠀⠔⠁⠀⠀⣿⡇⠀",
      "⠀⠀⢹⣷⠀⠀⠀⠀⠀⢀⣴⡿⠀⠀",
      "⠀⢀⠞⠁⠠⢶⣶⣶⣶⠿⠋⠀⠀⠀",
      "⠐⠁⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀",
    ],
    0x6c6c6c,
  ),
);

const E = "\u001b[";
/** The Antigravity CLI's "A", as the banner of Antigravity CLI 1.5.22 prints it in half blocks, each in its own colour. */
const agy = trimmed(
  halfBlocks([
    `      ${E}0m${E}38;2;219;177;49m▄${E}0m${E}38;2;242;146;46m${E}48;2;246;145;46m▀${E}0m${E}38;2;240;114;54m${E}48;2;243;115;55m▀${E}0m${E}38;2;240;88;59m▄${E}0m`,
    `     ${E}0m${E}38;2;158;195;69m${E}48;2;134;198;78m▀${E}0m${E}38;2;181;180;62m${E}48;2;117;180;94m▀${E}0m${E}38;2;226;153;61m${E}48;2;204;149;77m▀${E}0m${E}38;2;246;122;52m${E}48;2;239;121;71m▀${E}0m${E}38;2;248;106;53m${E}48;2;225;102;82m▀${E}0m${E}38;2;239;84;66m${E}48;2;225;79;89m▀${E}0m`,
    `    ${E}0m${E}38;2;124;194;81m${E}48;2;128;198;84m▀${E}0m${E}38;2;113;194;92m${E}48;2;84;184;129m▀${E}0m${E}38;2;92;169;143m${E}48;2;64;151;222m▀${E}0m${E}38;2;92;145;179m▀${E}0m${E}38;2;131;115;176m▀${E}0m${E}38;2;116;111;195m${E}48;2;74;126;228m▀${E}0m${E}38;2;153;93;168m${E}48;2;112;110;206m▀${E}0m${E}38;2;156;91;151m${E}48;2;143;100;180m▀${E}0m`,
    `   ${E}0m${E}38;2;109;198;148m▄${E}0m${E}38;2;97;195;125m${E}48;2;98;186;213m▀${E}0m${E}38;2;67;174;171m${E}48;2;71;168;220m▀${E}0m    ${E}0m${E}38;2;74;128;234m${E}48;2;61;137;251m▀${E}0m${E}38;2;108;115;216m${E}48;2;74;129;240m▀${E}0m${E}38;2;101;121;225m▄${E}0m`,
    `  ${E}0m${E}38;2;103;185;244m▄${E}0m${E}38;2;107;199;163m${E}48;2;100;182;246m▀${E}0m${E}38;2;100;182;246m▀${E}0m      ${E}0m${E}38;2;56;134;251m▀${E}0m${E}38;2;72;129;244m${E}48;2;56;131;249m▀${E}0m${E}38;2;61;133;252m▄${E}0m`,
  ]),
);

export function markOf(kind: string): Mark | null {
  switch (kind) {
    case "claude":
      return { art: claude };
    case "codex":
      return { text: ">_" };
    case "grok":
      return { art: grok };
    case "agy":
      return { art: agy };
    default:
      return null;
  }
}
