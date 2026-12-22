// Completion in the message box, as the CLIs complete what is typed into
// their own: `/` at the start offers the agent's commands, `@` before a word
// offers files and folders, and the next message Claude Code or Grok suggests
// in its empty box. The list floats above the box, inside the composer.
//
// Keys, as in the CLIs' menus: ↑ and ↓ move, Tab takes the row, Enter takes
// it (and sends a command, as the CLI runs it), Esc closes the list until the
// word changes. Tab with an empty box takes the suggestion. A tap takes a row.
//
// This is the logic; the composer draws the list from its state.

import { api } from "./api";
import { apply, type Item, sameToken, type Token, token } from "./completion-text";

export interface CompletionState {
  /** The rows, a note ("Looking for files…", a failure) or the agent's suggestion; null when the list is closed. */
  list: { kind: "items"; items: Item[]; active: number } | { kind: "note"; text: string } | { kind: "suggestion"; text: string } | null;
}

export interface Completer {
  state(): CompletionState;
  subscribe(listener: () => void): () => void;
  /** Looks at the word the cursor is in. */
  refresh(): void;
  /** A key in the box: true when the list took it (the box then does nothing with it). */
  key(event: KeyboardEvent | { key: string; shiftKey: boolean; isComposing: boolean; keyCode?: number }): boolean;
  pick(index: number, byEnter: boolean): void;
  takeSuggestion(): void;
  blur(): void;
  /** The box showed or went (Find takes its place). */
  boxChanged(): void;
  /** What Herdr says of the agent, from the conversation's live events. */
  live(running: boolean, status: string | undefined): void;
  /** A message went: what was suggested is past. */
  sent(): void;
  dispose(): void;
}

interface Options {
  field: () => HTMLTextAreaElement | null;
  /** Find takes the box's place, and a session that is not running has no field. */
  boxShown: () => boolean;
  /** The session's API path. */
  base: string;
  kind: string;
  send: () => void;
  /** The box's text changed from here: it grows and keeps its draft. */
  edited: () => void;
  /** A keyboard with arrow keys is at hand, so the first row starts picked and Enter sends. */
  keyboard: boolean;
  /** "Looking for files…", in the page's language. */
  looking: string;
}

export function createCompleter(o: Options): Completer {
  let word: Token | null = null;
  let items: Item[] = [];
  let active = -1;
  /** The word Esc closed the list on; it stays closed until the word changes. */
  let dismissed: Token | null = null;
  let asked = 0;
  let timer = 0;
  let slow = 0;
  let suggestion: string | null = null;
  let suggestionShut = false;
  let looks: number[] = [];
  let working = true;
  let disposed = false;
  let list: CompletionState["list"] = null;
  let shown: CompletionState = { list: null };
  const listeners = new Set<() => void>();

  function show(next: CompletionState["list"]): void {
    list = next;
    shown = { list };
    listeners.forEach((listener) => listener());
  }

  const open = (): boolean => list !== null;
  const suggesting = (): boolean => list?.kind === "suggestion";

  function close(): void {
    window.clearTimeout(timer);
    window.clearTimeout(slow);
    asked++;
    word = null;
    items = [];
    active = -1;
    show(null);
    showSuggestion();
  }

  function drawItems(): void {
    show(items.length > 0 ? { kind: "items", items, active } : null);
  }

  /** Looks at the word the cursor is in, and asks the server for its rows when it changed. */
  function refresh(): void {
    if (disposed) return;
    const field = o.field();
    const next = field && field.selectionStart === field.selectionEnd ? token(field.value, field.selectionStart ?? 0) : null;
    if (next === null || !o.boxShown()) {
      if (word !== null || open()) close();
      else showSuggestion();
      return;
    }
    // Typing puts the suggestion away at once, as in the CLI's box.
    if (suggesting()) show(null);
    if (sameToken(next, word) && open()) return;
    if (sameToken(next, dismissed)) return;
    dismissed = null;
    word = next;
    const ask = ++asked;
    window.clearTimeout(timer);
    window.clearTimeout(slow);
    // Commands come from the server's memory; files may need a look on the host.
    timer = window.setTimeout(() => void load(ask, next), next.kind === "command" ? 40 : 120);
  }

  async function load(ask: number, wanted: Token): Promise<void> {
    if (wanted.kind === "file") {
      slow = window.setTimeout(() => {
        if (ask === asked && items.length === 0) show({ kind: "note", text: o.looking });
      }, 350);
    }
    try {
      const query = new URLSearchParams({ type: wanted.kind, word: wanted.query });
      const reply = await api<{ items: Item[] }>("GET", `${o.base}/complete?${query}`);
      if (ask !== asked || disposed) return;
      window.clearTimeout(slow);
      items = reply.items;
      // No match closes the list, as the CLIs' menus close.
      active = items.length > 0 && o.keyboard ? 0 : -1;
      drawItems();
    } catch (error) {
      if (ask !== asked || disposed) return;
      window.clearTimeout(slow);
      items = [];
      active = -1;
      show({ kind: "note", text: error instanceof Error ? error.message : String(error) });
    }
  }

  function pick(index: number, byEnter: boolean): void {
    const item = items[index];
    const field = o.field();
    if (!item || word === null || !field) return;
    const edit = apply(field.value, word, item.insert);
    const sends = byEnter && item.enterSends;
    field.value = sends ? edit.text.replace(/\s+$/, "") : edit.text;
    field.focus();
    field.setSelectionRange(edit.cursor, edit.cursor);
    o.edited();
    close();
    if (sends) {
      o.send();
      return;
    }
    // A folder goes on listing what is inside it.
    if (item.opensFolder) refresh();
  }

  function move(step: number): void {
    if (items.length === 0) return;
    active = active < 0 ? (step > 0 ? 0 : items.length - 1) : (active + step + items.length) % items.length;
    drawItems();
  }

  // ---- The next message the agent suggests ----

  function showSuggestion(): void {
    if (open() && word !== null) return;
    const field = o.field();
    const shows = suggestion !== null && !suggestionShut && field !== null && field.value === "" && o.boxShown();
    if (!shows) {
      if (suggesting()) show(null);
      return;
    }
    show({ kind: "suggestion", text: suggestion! });
  }

  function takeSuggestion(): void {
    const field = o.field();
    if (suggestion === null || !field) return;
    field.value = suggestion;
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
    o.edited();
    show(null);
  }

  async function lookForSuggestion(): Promise<void> {
    if (working || disposed) return;
    try {
      const reply = await api<{ suggestion: string | null }>("GET", `${o.base}/suggestion`);
      if (working || disposed || !reply.suggestion) return;
      if (reply.suggestion !== suggestion) suggestionShut = false;
      suggestion = reply.suggestion;
      looks.forEach((look) => window.clearTimeout(look));
      looks = [];
      showSuggestion();
    } catch {
      // A suggestion is a nicety: without one the box is as it was.
    }
  }

  function dropSuggestion(): void {
    suggestion = null;
    looks.forEach((look) => window.clearTimeout(look));
    looks = [];
    if (suggesting()) show(null);
  }

  return {
    state: () => shown,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    refresh,
    key(event) {
      // Before the page's own keys, so Enter picks a row instead of sending.
      if (event.isComposing || event.keyCode === 229) return false;
      const field = o.field();
      if (!open() || word === null) {
        // The page sends on Enter: what was suggested is past.
        if (event.key === "Enter" && !event.shiftKey && o.keyboard && field?.value.trim()) {
          dropSuggestion();
          return false;
        }
        if (suggesting() && event.key === "Tab" && !event.shiftKey && field?.value === "") {
          takeSuggestion();
          return true;
        }
        if (suggesting() && event.key === "Escape") {
          suggestionShut = true;
          show(null);
          return true;
        }
        return false;
      }
      switch (event.key) {
        case "ArrowDown":
          move(1);
          return true;
        case "ArrowUp":
          move(-1);
          return true;
        case "Tab":
          if (event.shiftKey || items.length === 0) return false;
          pick(active >= 0 ? active : 0, false);
          return true;
        case "Enter":
          if (event.shiftKey || active < 0) return false;
          pick(active, true);
          return true;
        case "Escape":
          dismissed = word;
          close();
          return true;
        default:
          return false;
      }
    },
    pick,
    takeSuggestion,
    blur() {
      // Leaving the box closes the list; the suggestion stays.
      if (word !== null || (open() && !suggesting())) close();
    },
    boxChanged() {
      if (o.boxShown()) showSuggestion();
      else close();
    },
    live(running, status) {
      const busy = !running || status === "working" || status === "blocked";
      if (busy) {
        working = true;
        dropSuggestion();
        return;
      }
      if (!working) return;
      working = false;
      if (o.kind !== "claude" && o.kind !== "grok") return;
      // The suggestion comes a moment after the turn ends.
      looks = [800, 2500, 6000].map((ms) => window.setTimeout(() => void lookForSuggestion(), ms));
    },
    sent: dropSuggestion,
    dispose() {
      disposed = true;
      window.clearTimeout(timer);
      window.clearTimeout(slow);
      looks.forEach((look) => window.clearTimeout(look));
      listeners.clear();
    },
  };
}
