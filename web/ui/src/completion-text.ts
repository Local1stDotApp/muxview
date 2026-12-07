// The word the message box completes and what a pick puts in its place, as
// the apps' AgentCompletion does (spec/completion/cases.json holds the
// samples every client runs; `npm test` runs them here). Positions are
// UTF-16 offsets, as a JavaScript string counts them.

export interface Token {
  kind: "command" | "file";
  /** Where the word starts and ends in the text. */
  start: number;
  end: number;
  /** What is typed of it before the cursor, without the `/` or `@`. */
  query: string;
}

export interface Item {
  label: string;
  detail: string;
  insert: string;
  kind: "command" | "file" | "folder";
  tag: string | null;
  hint: string | null;
  /** Enter on this row sends the message too, as the CLI runs a command picked from its menu. */
  enterSends: boolean;
  /** A folder that keeps the list open inside it. */
  opensFolder: boolean;
}

const space = /\s/;

/**
 * The word at `cursor` that would complete, or null. A command is the first
 * word of a message that starts with `/`, while the cursor is in it; a file
 * is a word that starts with `@`, from just after the `@`.
 */
export function token(text: string, cursor: number): Token | null {
  if (cursor < 0 || cursor > text.length) return null;
  if (text.startsWith("/")) {
    let firstEnd = text.search(/\s/);
    if (firstEnd < 0) firstEnd = text.length;
    if (cursor >= 1 && cursor <= firstEnd) {
      const query = text.slice(1, cursor);
      // `/usr/lib` is a path, not a command.
      if (!query.includes("/")) return { kind: "command", start: 0, end: firstEnd, query };
    }
  }
  let start = cursor;
  while (start > 0 && !space.test(text[start - 1])) start--;
  if (start < cursor && text[start] === "@") {
    let end = cursor;
    while (end < text.length && !space.test(text[end])) end++;
    return { kind: "file", start, end, query: text.slice(start + 1, cursor) };
  }
  return null;
}

/**
 * The text with `insert` in place of the word, and where the cursor goes:
 * after it and the space that ends it. A space already after the word is
 * not doubled.
 */
export function apply(text: string, word: Token, insert: string): { text: string; cursor: number } {
  const end = Math.min(Math.max(word.end, 0), text.length);
  const head = text.slice(0, Math.min(Math.max(word.start, 0), end));
  const tail = text.slice(end);
  let put = insert;
  let step = 0;
  if (put.endsWith(" ") && tail.length > 0 && space.test(tail[0])) {
    put = put.slice(0, -1);
    step = 1;
  }
  return { text: head + put + tail, cursor: head.length + put.length + step };
}

/** Whether two words are the same one, typed to the same point. */
export function sameToken(a: Token | null, b: Token | null): boolean {
  return a === b || (a !== null && b !== null && a.kind === b.kind && a.start === b.start && a.end === b.end && a.query === b.query);
}
