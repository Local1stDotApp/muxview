// Find in a conversation, as the apps have it (Android's AgentSessionFind,
// iOS's TranscriptView): every place the words turn up, in the title, the
// messages, the tool calls and their output, and the summaries of compacted
// parts, matched without regard to case, accents or width. Its bar takes the
// message box's place. The match shown is marked strongest and the others
// with a tint, and a folded run or a long output that holds the match shown
// opens. Up from the oldest match read so far, the log is read further back.

import type { Item, Step } from "./api";
import { h } from "./dom";
import { countOf, needleOf, rangesOf } from "./fold";
import { t } from "./l10n";

export interface FindPage {
  items(): Item[];
  title(): string | null;
  /** The messages on their way, in the order they show. */
  outgoing(): string[];
  /** The log goes back further than what was read. */
  hasEarlier(): boolean;
  /** The element that shows item [index]. */
  row(index: number): HTMLElement | null;
  /** The element that shows message [index] on its way. */
  outgoingRow(index: number): HTMLElement | null;
  titleElement(): HTMLElement | null;
  /** Opens what hides item [index] (or its step [step]): a folded run, a compacted part, a long output. */
  reveal(index: number, step: number | null): void;
  /** Asks for the stretch before what was read that holds [query]; [Finder.earlierRead] follows. */
  readEarlier(query: string): Promise<void>;
  /** The item at the top of what shows; null while the reader follows the end. */
  placeOnScreen(): number | null;
  /** Scrolls so [rect], in the window's coordinates, shows in the conversation's open part. */
  scrollToRect(rect: DOMRect): void;
  /** The bar shows (true) or goes (false): the message box makes way for it. */
  showing(on: boolean): void;
}

export interface Finder {
  bar: HTMLElement;
  /** Opens Find, on [query] when given; [focus] false keeps the keyboard away (a session opened from a search). */
  start(query?: string, focus?: boolean): void;
  /** Closes Find: the marks go, opened runs stay open. */
  end(): void;
  active(): boolean;
  /** The conversation changed: the matches are counted again, the one shown kept. */
  changed(): void;
  /** Rows were drawn again: the marks are put back. */
  redrawn(): void;
  /** The server answered a read further back: [found] says whether it read anything, [error] why it could not. */
  earlierRead(found: boolean, error?: string | null): void;
  /** Ctrl/⌘G and Shift+Ctrl/⌘G step through the matches while Find shows. */
  key(event: KeyboardEvent): boolean;
}

type Place = { k: "title" } | { k: "item"; index: number; step: number } | { k: "out"; index: number };
interface Match {
  place: Place;
  /** The match's number within its place, from 0, in reading order. */
  occurrence: number;
}

const marking = typeof CSS !== "undefined" && "highlights" in CSS && typeof Highlight !== "undefined";
// Text in these is not the place's own words: a row's time and model, a label, a fold's arrow.
const SKIP = ".meta, .label, .mark, .chevron, button";
// Text in different blocks never runs into one match.
const BLOCK = "p, div, li, pre, h1, h2, h3, h4, h5, h6, blockquote, td, th, .name";

/** A tool call is searched by its name and argument, as the apps search it. */
function stepText(step: Step): string {
  if (step.t === "call") return step.text ? `${step.name}  ${step.text}` : step.name;
  return step.text;
}

function order(place: Place): [number, number] {
  if (place.k === "title") return [-1, 0];
  if (place.k === "item") return [place.index, place.step];
  return [1e9 + place.index, 0];
}

function samePlace(a: Place, b: Place): boolean {
  const [a1, a2] = order(a);
  const [b1, b2] = order(b);
  return a1 === b1 && a2 === b2;
}

function matchesOf(needle: string, title: string | null, items: Item[], outgoing: string[]): Match[] {
  const found: Match[] = [];
  const add = (place: Place, text: string): void => {
    const count = countOf(needle, text);
    for (let occurrence = 0; occurrence < count; occurrence++) found.push({ place, occurrence });
  };
  if (title) add({ k: "title" }, title);
  items.forEach((item, index) => {
    if (item.t === "tools") item.steps.forEach((step, at) => add({ k: "item", index, step: at }, stepText(step)));
    else add({ k: "item", index, step: -1 }, item.text);
  });
  outgoing.forEach((text, index) => add({ k: "out", index }, text));
  return found;
}

/** The match to show first: the last one at or before the item on screen, so Find opens near what the reader was looking at, or else the newest. */
function startIndex(matches: Match[], near: number | null): number | null {
  if (matches.length === 0) return null;
  if (near === null) return matches.length - 1;
  for (let at = matches.length - 1; at >= 0; at--) if (order(matches[at].place)[0] <= near) return at;
  return 0;
}

/** Where a folded [needle] turns up in [root]'s text, block by block, as ranges a highlight can hold. */
function textRanges(root: Element, needle: string): Range[] {
  const found: Range[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let block: Element | null = null;
  let nodes: Text[] = [];
  let offsets: number[] = [];
  let text = "";
  const locate = (at: number, end: boolean): [Text, number] => {
    for (let index = nodes.length - 1; index > 0; index--) {
      if (offsets[index] < at || (!end && offsets[index] === at)) return [nodes[index], at - offsets[index]];
    }
    return [nodes[0], at - offsets[0]];
  };
  const flush = (): void => {
    if (text) {
      for (const [start, end] of rangesOf(needle, text)) {
        const range = document.createRange();
        range.setStart(...locate(start, false));
        range.setEnd(...locate(end, true));
        found.push(range);
      }
    }
    nodes = [];
    offsets = [];
    text = "";
  };
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || (parent !== root && root.contains(parent) && parent.closest(SKIP) && root.contains(parent.closest(SKIP)))) continue;
    const at = parent.closest(BLOCK);
    if (at !== block) {
      flush();
      block = at;
    }
    offsets.push(text.length);
    nodes.push(node as Text);
    text += (node as Text).data;
  }
  flush();
  return found;
}

function icon(kind: "search" | "up" | "down" | "close"): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const shapes: Record<typeof kind, string> = {
    search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20",
    up: "M6 15l6-6 6 6",
    down: "M6 9l6 6 6-6",
    close: "M6 6l12 12M18 6 6 18",
  };
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", shapes[kind]);
  svg.appendChild(path);
  return svg;
}

export function finder(page: FindPage): Finder {
  const field = h("input", {
    type: "search",
    class: "find-field",
    placeholder: t("agent_find_placeholder"),
    "aria-label": t("agent_find_placeholder"),
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    enterkeyhint: "search",
  });
  const count = h("span", { class: "find-count", "aria-live": "polite", hidden: true });
  const previous = h("button", { class: "find-step", "aria-label": t("agent_find_previous"), title: t("agent_find_previous") }, icon("up"));
  const next = h("button", { class: "find-step", "aria-label": t("agent_find_next"), title: t("agent_find_next") }, icon("down"));
  const done = h("button", { class: "find-step", "aria-label": t("agent_close"), title: t("agent_close") }, icon("close"));
  // Why a read further back stopped, on a line of its own above the bar.
  const note = h("div", { class: "find-note", role: "status", hidden: true });
  const bar = h(
    "div",
    { class: "find-bar", role: "search", hidden: true },
    note,
    h("div", { class: "find-row" }, h("label", { class: "find-box" }, icon("search"), field, count), previous, next, done),
  );

  let active = false;
  /** The words the matches are of. */
  let query = "";
  let matches: Match[] = [];
  let current: number | null = null;
  let timer: number | undefined;
  // A read further back on its way, and what to do when it comes.
  let reading: { stepping: boolean; before: number; query: string } | null = null;
  let readingTimer: number | undefined;
  // Why the last read further back failed, until the next search.
  let failed: string | null = null;
  // The conversation's first row when the matches were counted: rows read in
  // front of it move what points into the conversation down.
  let first: string | null = null;
  let length = 0;
  let marked: HTMLElement | null = null;

  function snapshot(items: Item[]): void {
    first = items.length > 0 ? JSON.stringify(items[0]) : null;
    length = items.length;
  }

  function placeElement(place: Place): HTMLElement | null {
    if (place.k === "title") return page.titleElement();
    if (place.k === "out") return page.outgoingRow(place.index);
    const row = page.row(place.index);
    if (!row || place.step < 0) return row;
    return (row.querySelector(".steps")?.children[place.step] as HTMLElement | undefined) ?? null;
  }

  /** Every place's element that shows, for the tint. */
  function shownPlaces(): HTMLElement[] {
    const places: HTMLElement[] = [];
    const title = page.titleElement();
    if (title) places.push(title);
    page.items().forEach((item, index) => {
      const row = page.row(index);
      if (!row) return;
      if (item.t === "tools") row.querySelectorAll<HTMLElement>(".steps > *").forEach((step) => places.push(step));
      else places.push(row);
    });
    for (let index = 0; ; index++) {
      const row = page.outgoingRow(index);
      if (!row) break;
      places.push(row);
    }
    return places;
  }

  function clearMarks(): void {
    if (marking) {
      CSS.highlights.delete("muxview-find");
      CSS.highlights.delete("muxview-find-current");
    }
    marked?.classList.remove("find-current");
    marked = null;
  }

  /** Marks every match that shows, and the one shown strongest; returns where that one is. */
  function mark(): DOMRect | null {
    clearMarks();
    const needle = needleOf(query);
    if (!active || !needle) return null;
    let rect: DOMRect | null = null;
    const shown = current !== null ? matches[current] : null;
    const element = shown ? placeElement(shown.place) : null;
    if (marking) {
      const all: Range[] = [];
      for (const place of shownPlaces()) all.push(...textRanges(place, needle));
      CSS.highlights.set("muxview-find", new Highlight(...all));
      if (shown && element) {
        const inPlace = textRanges(element, needle);
        const range = inPlace[Math.min(shown.occurrence, inPlace.length - 1)];
        if (range) {
          CSS.highlights.set("muxview-find-current", new Highlight(range));
          rect = range.getBoundingClientRect();
        }
      }
    }
    if (element && !rect) {
      // Without marks (or the words drawn differently), the row itself is shown.
      element.classList.add("find-current");
      marked = element;
      rect = element.getBoundingClientRect();
    }
    return rect;
  }

  function reveal(match: Match): void {
    if (match.place.k === "item") page.reveal(match.place.index, match.place.step < 0 ? null : match.place.step);
    const rect = mark();
    if (rect && match.place.k !== "title") page.scrollToRect(rect);
  }

  function draw(): void {
    let words: string | null = null;
    // A read for words typed before goes on to these when they have no match.
    const searching = reading !== null && (reading.query === query || current === null);
    if (searching) words = t("agent_find_earlier");
    else if (failed !== null) words = null;
    else if (current !== null) words = t("agent_find_count", current + 1, matches.length);
    else if (query) words = t("agent_find_none");
    count.textContent = words ?? "";
    count.hidden = words === null;
    note.textContent = !searching && failed !== null ? t("agent_search_failed", failed) : "";
    note.hidden = note.textContent === "";
    const canStep = matches.length > 1;
    previous.disabled = !(canStep || (page.hasEarlier() && current !== null));
    next.disabled = !canStep;
  }

  /** Counts the matches of what the field holds and shows the one nearest what is on screen. Only the log's end was read: with none, Find reads further back. */
  function run(): void {
    window.clearTimeout(timer);
    failed = null;
    query = field.value.trim();
    const needle = needleOf(query);
    const items = page.items();
    matches = needle ? matchesOf(needle, page.title(), items, page.outgoing()) : [];
    snapshot(items);
    current = startIndex(matches, page.placeOnScreen());
    if (current !== null) reveal(matches[current]);
    else mark();
    if (matches.length === 0 && query && page.hasEarlier() && !reading) readEarlier(false);
    draw();
  }

  /** The next match (1) or the one before (-1), round the ends. Up from the oldest match read so far, the log is read further back first. */
  function step(delta: number): void {
    if (field.value.trim() !== query) return run();
    if (current === null || matches.length === 0) return;
    failed = null;
    if (delta < 0 && current === 0 && page.hasEarlier()) {
      if (!reading) readEarlier(true);
      return;
    }
    current = (((current + delta) % matches.length) + matches.length) % matches.length;
    reveal(matches[current]);
    draw();
  }

  function readEarlier(stepping: boolean): void {
    reading = { stepping, before: matches.length, query };
    draw();
    page.readEarlier(query).catch(() => {
      reading = null;
      draw();
    });
    // The answer comes on the conversation's stream; a dropped stream does not leave the bar waiting.
    window.clearTimeout(readingTimer);
    readingTimer = window.setTimeout(() => {
      reading = null;
      draw();
    }, 90_000);
  }

  field.addEventListener("input", () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(run, 180);
  });
  field.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      // Return goes on up the conversation, to older matches; Shift+Return down.
      if (current === null || field.value.trim() !== query) run();
      else step(event.shiftKey ? 1 : -1);
    } else if (event.key === "Escape") {
      event.preventDefault();
      api.end();
    }
  });
  previous.addEventListener("click", () => step(-1));
  next.addEventListener("click", () => step(1));
  done.addEventListener("click", () => api.end());

  const api: Finder = {
    bar,
    start(text, focus = true) {
      if (text !== undefined) field.value = text;
      if (!active) {
        active = true;
        bar.hidden = false;
        page.showing(true);
      }
      if (focus) {
        field.focus();
        field.select();
      }
      if (field.value.trim()) run();
      else draw();
    },
    end() {
      if (!active) return;
      active = false;
      window.clearTimeout(timer);
      window.clearTimeout(readingTimer);
      reading = null;
      failed = null;
      query = "";
      matches = [];
      current = null;
      clearMarks();
      // A hidden field keeps the focus until the next frame, and ⌘F there is the browser's.
      if (bar.contains(document.activeElement)) (document.activeElement as HTMLElement).blur();
      bar.hidden = true;
      page.showing(false);
    },
    active: () => active,
    changed() {
      if (!active || !query) return;
      const items = page.items();
      // Rows read in front of the first one move what points into the conversation down.
      let moved = 0;
      if (first !== null && items.length > 0 && JSON.stringify(items[0]) !== first) {
        const grown = items.length - length;
        moved = Math.max(0, grown);
        for (let at = 0; at < Math.min(items.length, grown + 2); at++) {
          if (JSON.stringify(items[at]) === first) {
            moved = at;
            break;
          }
        }
      }
      const shown = current !== null ? matches[current] : null;
      matches = matchesOf(needleOf(query), page.title(), items, page.outgoing());
      snapshot(items);
      if (shown) {
        const place: Place = shown.place.k === "item" ? { ...shown.place, index: shown.place.index + moved } : shown.place;
        const at = matches.findIndex((match) => samePlace(match.place, place) && match.occurrence === shown.occurrence);
        current = at >= 0 ? at : matches.length > 0 ? Math.min(current!, matches.length - 1) : null;
      } else {
        // The words turned up since: counted, without moving the reader.
        current = matches.length > 0 ? matches.length - 1 : null;
      }
      mark();
      draw();
    },
    redrawn() {
      if (active) mark();
    },
    earlierRead(found, error = null) {
      const job = reading;
      reading = null;
      window.clearTimeout(readingTimer);
      if (!active || !job) return draw();
      if (error) {
        failed = error;
        return draw();
      }
      if (job.query !== query) {
        // The words changed while it read: on with the words the field holds now.
        if (query && matches.length === 0 && page.hasEarlier()) return readEarlier(false);
        return draw();
      }
      if (matches.length > job.before) {
        if (job.stepping && current !== null) {
          // The newest match in what was read in, just above the one shown.
          current = (current - 1 + matches.length) % matches.length;
        } else {
          current = startIndex(matches, page.placeOnScreen());
        }
        if (current !== null) reveal(matches[current]);
      } else if (found && page.hasEarlier()) {
        // Read, but the words there were in a part the conversation does not show: on further back.
        return readEarlier(job.stepping);
      } else if (job.stepping && current !== null) {
        // The log begins here: round to the newest match, as Find does.
        current = matches.length - 1;
        reveal(matches[current]);
      }
      draw();
    },
    key(event) {
      if (!active) return false;
      const mac = /Mac|iPhone|iPad/.test(navigator.platform);
      if ((mac ? event.metaKey : event.ctrlKey) && event.key.toLowerCase() === "g") {
        event.preventDefault();
        step(event.shiftKey ? -1 : 1);
        return true;
      }
      return false;
    },
  };
  return api;
}
