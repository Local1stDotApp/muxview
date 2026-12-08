// Matching as Find does it in the apps (agent-core's TranscriptSearch): case,
// accents and full/half width are taken out of both sides, as Find in Safari
// does, and matches do not overlap.

/** A text with case, accents and width taken out, and for each of its units the span of the original it came from. */
interface Folded {
  text: string;
  starts: number[];
  ends: number[];
}

const ascii = /^[\x00-\x7f]*$/;
const marks = /\p{Mn}/gu;
const folds = new Map<number, string>();

function foldCodePoint(codePoint: number): string {
  if (codePoint < 0x80) return String.fromCharCode(codePoint).toLowerCase();
  // Han characters fold to themselves: the common case in Chinese text, without a lookup.
  if ((codePoint >= 0x4e00 && codePoint <= 0x9fff) || (codePoint >= 0x3400 && codePoint <= 0x4dbf)) return String.fromCodePoint(codePoint);
  let folded = folds.get(codePoint);
  if (folded === undefined) {
    // Compatibility forms (full width `ｃ`) to their plain letters, accents to marks of their own, which are dropped.
    folded = String.fromCodePoint(codePoint).normalize("NFKD").toLowerCase().normalize("NFKD").replace(marks, "");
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
    for (let unit = 0; unit < folded.length; unit++) {
      starts.push(index);
      ends.push(next);
    }
    parts.push(folded);
    index = next;
  }
  return { text: parts.join(""), starts, ends };
}

/** The words looked for, folded; empty for a blank query. */
export function needleOf(query: string): string {
  const trimmed = query.trim();
  return ascii.test(trimmed) ? trimmed.toLowerCase() : fold(trimmed).text;
}

/** Where a folded [needle] sits in [text]: start inclusive, end exclusive, in reading order. */
export function rangesOf(needle: string, text: string): [number, number][] {
  if (!needle || !text) return [];
  const found: [number, number][] = [];
  if (ascii.test(text)) {
    const haystack = text.toLowerCase();
    for (let at = haystack.indexOf(needle); at >= 0; at = haystack.indexOf(needle, at + needle.length)) found.push([at, at + needle.length]);
    return found;
  }
  const haystack = fold(text);
  for (let at = haystack.text.indexOf(needle); at >= 0; at = haystack.text.indexOf(needle, at + needle.length)) {
    found.push([haystack.starts[at], haystack.ends[at + needle.length - 1]]);
  }
  return found;
}

/** How many times a folded [needle] turns up in [text]. */
export function countOf(needle: string, text: string): number {
  if (!needle || !text) return 0;
  const haystack = ascii.test(text) ? text.toLowerCase() : fold(text).text;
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
