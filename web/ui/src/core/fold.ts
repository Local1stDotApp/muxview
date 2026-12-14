// Matching as Find does it in the apps (agent-core's TranscriptSearch): case,
// accents and full/half width are taken out of both sides as Find on iOS does
// (Foundation's search), a match takes whole characters, and matches do not
// overlap. spec/find/cases.json has the rules.

/**
 * A text with case, accents and width taken out, and for each of its units the span of the original it came from:
 * the units one character of the original folded to (ß gives two) share their start.
 */
interface Folded {
  text: string;
  starts: number[];
  ends: number[];
}

const ascii = /^[\x00-\x7f]*$/;
const nonSpacingMark = /^\p{Mn}$/u;
const number = /^\p{N}$/u;
const folds = new Map<number, string>();

/** The non-spacing marks Find on iOS keeps, found by asking Foundation about each one (macOS 27): first and last of each run. */
const keptMarks: [number, number][] = [
  [0x093a, 0x093a], [0x0941, 0x0948], [0x094d, 0x094d], [0x0955, 0x0957], [0x0962, 0x0963],
  [0x09c1, 0x09c4], [0x09cd, 0x09cd], [0x09e2, 0x09e3], [0x0ac1, 0x0ac5], [0x0ac7, 0x0ac8],
  [0x0acd, 0x0acd], [0x0ae2, 0x0ae3], [0x3099, 0x309a], [0xa8ff, 0xa8ff],
];

/**
 * A mark of its own that Find ignores, as Find on iOS does: the basic plane's non-spacing marks but the vowel signs
 * and viramas of Devanagari, Bengali and Gujarati, and the kana voicing marks, which change the letter. Foundation lets
 * the marks beyond the basic plane through in some places and not others, so they count everywhere.
 */
function isIgnoredMark(codePoint: number): boolean {
  return (
    codePoint <= 0xffff &&
    nonSpacingMark.test(String.fromCharCode(codePoint)) &&
    !keptMarks.some(([first, last]) => codePoint >= first && codePoint <= last)
  );
}

/** Full case folding, as on iOS: ß is ss, ς is σ, ﬁ is fi. Lower, upper and lower again reach the same classes, but for Turkish ı, which stays a letter of its own. */
function caseFold(part: string): string {
  return part === "ı" ? part : part.toLowerCase().toUpperCase().toLowerCase();
}

/**
 * A character taken apart: a Latin, Greek or Cyrillic letter drops its accents (≠ too, an equals sign with a stroke),
 * and a Devanagari or Bengali letter its nukta, as on iOS. Other letters keep theirs: ガ is not カ, nor أ ا. A Korean
 * syllable comes apart into the letters it is spelled with.
 */
function foldDecomposed(character: string): string {
  const parts = [...character.normalize("NFD")];
  const strip = parts[0].codePointAt(0)! < 0x530 || parts.includes("़") || parts.includes("়");
  return parts
    .filter((part) => !(strip && isIgnoredMark(part.codePointAt(0)!)))
    .map(caseFold)
    .join("");
}

/**
 * Full- and half-width forms, and numbers written with digits (², ①, ½), read as their compatibility forms; other
 * compatibility forms (™, …) stay as they are, as on iOS. ﬁ comes apart in case folding.
 */
function foldLetter(letter: string): string {
  const codePoint = letter.codePointAt(0)!;
  const width = codePoint >= 0xff00 && codePoint <= 0xffef;
  if (width || number.test(letter)) {
    const compatible = letter.normalize("NFKD");
    if (width || /[0-9]/.test(compatible)) return [...compatible].map(foldDecomposed).join("");
  }
  return foldDecomposed(letter);
}

function foldOther(codePoint: number): string {
  // The spaces that differ from the plain one only in width or in not breaking a line, as on iOS.
  if (codePoint === 0xa0 || (codePoint >= 0x2000 && codePoint <= 0x200a) || codePoint === 0x202f || codePoint === 0x205f || codePoint === 0x3000) {
    return " ";
  }
  if (isIgnoredMark(codePoint)) return "";
  // A character that NFC takes apart (the ohm sign, ਫ਼ as ਫ and its mark) folds as those parts.
  return [...String.fromCodePoint(codePoint).normalize("NFC")]
    .filter((part, at) => at === 0 || !isIgnoredMark(part.codePointAt(0)!))
    .map(foldLetter)
    .join("");
}

/** What one character of a text folds to, which is nothing for a mark Find ignores. */
function foldCodePoint(codePoint: number): string {
  if (codePoint < 0x80) return String.fromCharCode(codePoint).toLowerCase();
  // Han characters fold to themselves: the common case in Chinese text, without the lookups.
  if ((codePoint >= 0x4e00 && codePoint <= 0x9fff) || (codePoint >= 0x3400 && codePoint <= 0x4dbf)) return String.fromCodePoint(codePoint);
  let folded = folds.get(codePoint);
  if (folded === undefined) {
    folded = foldOther(codePoint);
    folds.set(codePoint, folded);
  }
  return folded;
}

function fold(text: string): Folded {
  const parts: string[] = [];
  const starts: number[] = [];
  const ends: number[] = [];
  for (let index = 0; index < text.length; ) {
    const codePoint = text.codePointAt(index)!;
    const next = index + (codePoint > 0xffff ? 2 : 1);
    const folded = foldCodePoint(codePoint);
    if (!folded) {
      // A mark of its own belongs to the letter before it: a match that ends on that letter takes it along.
      if (ends.length) ends[ends.length - 1] = next;
    } else {
      for (let unit = 0; unit < folded.length; unit++) {
        starts.push(index);
        ends.push(next);
      }
      parts.push(folded);
    }
    index = next;
  }
  return { text: parts.join(""), starts, ends };
}

/** The words looked for, folded; empty for a blank query. Composed first, so a needle pasted as a letter and its mark finds the letter. */
export function needleOf(query: string): string {
  const trimmed = query.trim();
  return ascii.test(trimmed) ? trimmed.toLowerCase() : fold(trimmed.normalize("NFC")).text;
}

/**
 * Where a folded [needle] sits in [text]: start inclusive, end exclusive, in reading order. A match takes whole
 * characters of the text: never half of ß or ﬁ, nor the カ of ガ.
 */
export function rangesOf(needle: string, text: string): [number, number][] {
  if (!needle || !text) return [];
  const found: [number, number][] = [];
  if (ascii.test(text)) {
    const haystack = text.toLowerCase();
    for (let at = haystack.indexOf(needle); at >= 0; at = haystack.indexOf(needle, at + needle.length)) found.push([at, at + needle.length]);
    return found;
  }
  const haystack = fold(text);
  const { starts } = haystack;
  for (let at = haystack.text.indexOf(needle); at >= 0; ) {
    const last = at + needle.length - 1;
    if ((at === 0 || starts[at - 1] !== starts[at]) && (last + 1 === starts.length || starts[last + 1] !== starts[last])) {
      found.push([haystack.starts[at], haystack.ends[last]]);
      at = haystack.text.indexOf(needle, last + 1);
    } else {
      at = haystack.text.indexOf(needle, at + 1);
    }
  }
  return found;
}

/** How many times a folded [needle] turns up in [text]. */
export function countOf(needle: string, text: string): number {
  if (!needle || !text) return 0;
  if (!ascii.test(text)) return rangesOf(needle, text).length;
  const haystack = text.toLowerCase();
  let count = 0;
  for (let at = haystack.indexOf(needle); at >= 0; at = haystack.indexOf(needle, at + needle.length)) count++;
  return count;
}

/** Where [query] sits in [text], for marking what a row shows. */
export function ranges(query: string, text: string): [number, number][] {
  return rangesOf(needleOf(query), text);
}

/** Long enough to search the logs for: two characters, or one that is not ASCII (a word in Chinese can be one character). */
export function isSearchable(query: string): boolean {
  const trimmed = query.trim();
  return [...trimmed].length >= 2 || /[^\x00-\x7f]/.test(trimmed);
}
