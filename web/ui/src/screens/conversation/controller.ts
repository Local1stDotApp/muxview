// One conversation followed live: the server's stream of the log and of what
// Herdr says about the agent, the messages on their way, and the reader's
// place. The page draws from this; it keeps no state of its own that the
// stream decides.

import { api, ApiError, path } from "../../core/api";
import type { Head, Item, Live, OutboxEntry, Runs, TranscriptEvent } from "../../core/api";
import { backgroundRows } from "../../core/background";
import type { BackgroundRow } from "../../core/background";
import type { Completer } from "../../core/completer";
import { copyText } from "../../core/copy";
import { draft, moveDraft, readDrafts, setDraft } from "../../core/drafts";
import { createFinder } from "../../core/find";
import type { Finder } from "../../core/find";
import { takeFirst } from "../../core/handoff";
import { t } from "../../core/l10n";
import { replaceAddress, replaceWith } from "../../core/nav";
import { agentName, savedOptions } from "../../core/options";
import { resumeAsked } from "../../core/resume";
import { createSwitcher } from "../../core/switcher";
import type { Switcher } from "../../core/switcher";
import { describeOpen, openKey, renameOpen, stateOf } from "../../core/open";
import { message, toast } from "../../core/toast";
import { agentHref } from "../../app/router";
import { holdBar, scrollPage } from "../../ui/bar-follow";
import { holdPage } from "../../ui/page-hold";
import { keysFor } from "./keys";

/** A message typed here, and not yet in the stream's outbox. */
export interface Typed {
  nonce: string;
  text: string;
  rev?: number;
}

/** Lines past this many show folded until opened. */
export const OUTPUT_LINES = 14;

export const isLongOutput = (text: string): boolean => text.split("\n").length > OUTPUT_LINES;

function nonce(): string {
  // Not crypto.randomUUID: a page served over plain http on a LAN has none.
  const bytes = crypto.getRandomValues(new Uint8Array(9));
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** The elements the controller places and scrolls; the page hands them over once drawn. */
export interface ConversationElements {
  bar: HTMLElement | null;
  rows: HTMLElement | null;
  outgoing: HTMLElement | null;
  main: HTMLElement | null;
  composer: HTMLElement | null;
  jump: HTMLElement | null;
  /** The glass circle holding the jump to the end, placed over the composer at its trailing edge. */
  jumps: HTMLElement | null;
  /** The button to the person's previous message, in the bar before More. */
  mine: HTMLElement | null;
  title: HTMLElement | null;
}

/** How many earlier stretches one tap on the button to the person's previous message reads at most. */
const MINE_READS = 8;

/**
 * iOS (Safari and every other browser there): Safari pans the page under
 * the keyboard and doesn't keep fixed boxes on the part you see, so while a
 * field of the conversation has the keyboard, its screen follows the visual
 * viewport and scrolls inside itself, keeping the composer above the
 * keyboard. The rest of the time the page scrolls, as any web page does:
 * Safari can then fold its toolbar and show the page under the status bar.
 * Elsewhere the page always scrolls.
 */
export function followsViewport(): boolean {
  const ios = /iPhone|iPad|iPod/.test(navigator.platform) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  return ios && Boolean(window.visualViewport);
}

/** Keys that move within a dialog's choices rather than answer it. */
const movingKeys = new Set(["up", "down", "shift+left", "shift+right"]);

export class ConversationController {
  readonly base: string;
  readonly hostId: string;
  readonly kind: string;
  readonly sessionId: string;

  items: Item[] = [];
  /** A key for each row, kept while the row is the same one, so what was opened stays open. */
  keys: number[] = [];
  private nextKey = 1;
  head: Head | null = null;
  streamId: string | null = null;
  hostName: string;
  live: Live | null = null;
  /** What the agent still runs in the background, as rows. */
  background: BackgroundRow[] = [];
  runs: Runs | null = null;
  /** The session has no log yet (a terminal started before its first message). */
  noLog = false;
  problem: string | null = null;
  connection: "connecting" | "open" | "reconnecting" = "connecting";

  /** The stream's messages on their way, as its last reading had them. */
  outbox: OutboxEntry[] = [];
  /** Typed here, and not yet in the stream's outbox. */
  local: Typed[] = [];
  private seenRev = 0;
  /** Messages waiting to go to the agent, one at a time and in order. */
  private queue: Typed[] = [];
  private sending = false;
  /**
   * While a switch runs or the agent's picker is open, messages wait: typed
   * into the agent then, they would land in its menu.
   */
  private held = false;
  /** The message a session started here was started for: it goes once the agent is at its prompt, after any question it asks first. */
  private first: Typed | null = null;
  private firstSent: Typed | null = null;
  /** What is typed and not sent stays with the session, under the id it was opened by. */
  draftId: string;

  /** Rows and outputs the reader opened, by row key: `r<key>`, `o<key>:<step>`. */
  readonly open = new Set<string>();
  earlierBusy = false;
  /** The last read of earlier text failed: the row offers to try again instead of reading by itself. */
  earlierFailed = false;
  /** A tap on the button to the person's previous message reads further back while it looks for one. */
  mineBusy = false;
  private mineReads = 0;
  /** A read for that button is under way: the next "earlier" answer is its. */
  private mineWaiting = false;
  /** When the working line was read, so its time counts on from there. */
  workingAt = 0;
  resuming = false;
  /** `/resume` was typed: the list of sessions is up, with these words to look for. Null when it isn't. */
  resumeWords: string | null = null;
  /** The session picked from it, until the agent is there; then why it didn't go, if it didn't. */
  goingTo: string | null = null;
  resumeProblem: string | null = null;
  stopping = false;
  findShowing = false;
  /** The session was opened from a search: Find runs on its words once the conversation shows. */
  private pendingFind: string | null;

  readonly finder: Finder;
  readonly switcher: Switcher;
  completer: Completer | null = null;
  /** The message box, once drawn. */
  field: HTMLTextAreaElement | null = null;
  findField: HTMLInputElement | null = null;
  /** The box changed from here: the page grows it and keeps its draft. */
  onEdited: () => void = () => {};
  uploading = false;

  // ---- Following the end ----

  /** The reader follows the end, as in Messages, until they scroll up themselves; sending or the jump button brings them back. */
  follow = true;
  /** Where this page last scrolled to follow the end: a scroll there is not the reader's. */
  private autoTop = -1;
  /** Rows were read in front: the reader stays where they were, measured from the foot. */
  private keepFromBottom: number | null = null;
  private el: ConversationElements = { bar: null, rows: null, outgoing: null, main: null, composer: null, jump: null, jumps: null, mine: null, title: null };
  /** Rows that came in live since the last drawing: they rise into place (see drawn). */
  private readonly arriving = new Set<number>();
  /** A scroll under way that this page started (see glide), and whether it goes to the end. */
  private glideFrame = 0;

  private source: EventSource | null = null;
  /** Not on screen: nothing is followed, and nothing it still waits for is drawn. */
  private closed = true;
  /** Where the reader was when it left the screen, measured from the foot; null at the end. */
  private leftAt: number | null = null;
  private version = 0;
  private readonly listeners = new Set<() => void>();
  private readonly cleanups: (() => void)[] = [];
  private earlierInView = false;
  private earlierTimer = 0;
  /** On iOS, while a field has the keyboard: the conversation's screen, which follows the visual viewport, and the box it scrolls in (see followsViewport). Otherwise the page scrolls. */
  private root: HTMLElement | null = null;
  private box: HTMLElement | null = null;
  /** How far the conversation was scrolled as the keyboard came or went, carried to the other way of scrolling. */
  private carried = 0;
  /** How tall the part you see was before the keyboard came. */
  private fullHeight = 0;

  constructor(hostId: string, kind: string, sessionId: string, findOnOpen: string | null) {
    this.hostId = hostId;
    this.kind = kind;
    this.sessionId = sessionId;
    this.hostName = hostId;
    this.base = path("hosts", hostId, "agents", kind, "sessions", sessionId);
    this.pendingFind = findOnOpen?.trim() ? findOnOpen : null;
    this.draftId = sessionId;

    this.finder = createFinder({
      items: () => this.items,
      title: () => this.head?.title ?? null,
      outgoing: () => this.outgoingTexts(),
      hasEarlier: () => Boolean(this.head?.earlier),
      row: (index) => (this.el.rows?.children[index] as HTMLElement | undefined) ?? null,
      outgoingRow: (index) => (this.el.outgoing?.children[index] as HTMLElement | undefined) ?? null,
      titleElement: () => this.el.title,
      reveal: (index, step) => this.reveal(index, step),
      readEarlier: async (query) => {
        if (!this.streamId) throw new ApiError(t("agent_web_still_connecting"), 0);
        this.follow = false;
        await api("POST", path("streams", this.streamId, "earlier"), { matching: query });
      },
      placeOnScreen: () => this.placeOnScreen(),
      scrollToRect: (rect) => this.scrollToRect(rect),
      showing: (on) => {
        // What Continue does goes with the message box it is in.
        this.findShowing = on;
        this.completer?.boxChanged();
        this.changed();
      },
      focusField: () => {
        window.setTimeout(() => {
          this.findField?.focus();
          this.findField?.select();
        }, 0);
      },
      blurField: () => {
        if (this.findField && document.activeElement === this.findField) this.findField.blur();
      },
    });

    this.switcher = createSwitcher({
      base: this.base,
      stream: () => this.streamId,
      hostId,
      kind,
      hostName: () => this.hostName,
      live: () => this.live,
      runs: () => this.runs,
      holding: (on) => {
        this.held = on;
        if (!on) void this.pump();
      },
      changed: () => this.changed(),
      find: {
        can: () => this.head !== null && (this.items.length > 0 || Boolean(this.head.title)),
        start: () => this.finder.start(),
      },
    });
    this.switcher.subscribe(() => this.changed());
  }

  // ---- For the page ----

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = (): number => this.version;

  private changed(): void {
    if (this.closed) return;
    this.version++;
    this.listeners.forEach((listener) => listener());
  }

  /** Its place among what is open: a terminal started here goes on under its session's id. */
  get openKey(): string {
    return openKey({ host: this.hostId, kind: this.kind, session: this.draftId });
  }

  /** Opened again from a search: Find shows its words. */
  findWords(words: string | null): void {
    if (words?.trim()) this.pendingFind = words;
  }

  /** What the page drew: the elements it placed. */
  attach(elements: Partial<ConversationElements>): void {
    Object.assign(this.el, elements);
  }

  /** The message box's saved draft, when the conversation opens; a session started here with its first message has none yet. */
  initialDraft(): string {
    return draft(this.hostId, this.kind, this.draftId);
  }

  /** The draft as the server has it, which another browser may have typed since. */
  refreshDrafts(): void {
    void readDrafts();
  }

  saveDraft(text: string): void {
    setDraft(this.hostId, this.kind, this.draftId, text);
  }

  outgoingTexts(): string[] {
    return [...(this.head?.queued ?? []), ...this.outbox.map((entry) => entry.text), ...this.local.map((entry) => entry.text)];
  }

  /** The agent runs this session in Herdr. */
  running(): boolean {
    return this.live?.herdr === "running" && Boolean(this.live.agent);
  }

  /** Not running, and Herdr can start it again. */
  canResume(): boolean {
    const live = this.live;
    return Boolean(live) && (live!.herdr === "running" || live!.herdr === "stopped") && !this.running();
  }

  /** A session whose idle tab this server closed keeps its box: a message resumes it. */
  resumes(): boolean {
    return this.canResume() && Boolean(this.live?.resumes);
  }

  /** The box shows: the agent runs, or a message resumes it. */
  typing(): boolean {
    return this.running() || this.resumes();
  }

  /** While a dialog waits, words typed would land in it: its keys answer it. A file still going up has no path in the message yet. */
  sendBlocked(): boolean {
    return Boolean(this.live?.dialog) || this.uploading;
  }

  /** While the agent works and the box is empty, Send stops the turn (Esc), as in the apps. */
  stops(text: string): boolean {
    return !text.trim() && this.running() && this.live?.status === "working";
  }

  /** The terminal's screen shows in place of the log there isn't. */
  mirrorShown(): boolean {
    return this.noLog && this.items.length === 0 && Boolean(this.live?.screen) && !this.live?.dialog;
  }

  // ---- The stream ----

  connect(): void {
    // The browser connects again by itself after a drop, naming the stream it
    // had: the server goes on with it and sends the conversation whole again.
    const source = new EventSource(`${this.base}/events`);
    this.source = source;
    const data = <T>(event: Event): T => JSON.parse((event as MessageEvent).data) as T;
    source.addEventListener("hello", (event) => {
      const hello = data<{ stream: string; host?: string }>(event);
      this.streamId = hello.stream;
      this.hostName = hello.host ?? this.hostId;
      describeOpen(this.openKey, { hostName: this.hostName });
      this.changed();
      // Typed while the stream was coming back.
      void this.pump();
    });
    source.addEventListener("session", (event) => {
      const id = data<{ id: string }>(event).id;
      // The terminal started here has its session now: the address names it, and its draft goes there.
      moveDraft(this.hostId, this.kind, this.draftId, id);
      renameOpen(this.hostId, this.kind, this.draftId, id, true);
      this.draftId = id;
      replaceAddress(`${agentHref(this.hostId, this.kind)}/${encodeURIComponent(id)}`);
    });
    source.addEventListener("moved", (event) => {
      this.movedTo(data<{ id: string }>(event).id);
    });
    source.addEventListener("transcript", (event) => this.applyTranscript(data<TranscriptEvent>(event)));
    // Claude Code put a message stopped before its answer back in its own box:
    // it comes back to this one, to fix and send again, as at the desk.
    source.addEventListener("takeBack", (event) => {
      const text = data<{ text: string }>(event).text;
      const field = this.field;
      if (!field || !this.typing() || field.value.trim()) return;
      field.value = text;
      this.onEdited();
      void api("POST", `${this.base}/took-back`, { stream: this.streamId, text }).catch(() => {});
    });
    // The answer to a read further back, after the rows it read.
    source.addEventListener("earlier", (event) => {
      const answer = data<{ found: boolean; error?: string | null }>(event);
      this.finder.earlierRead(answer.found, answer.error ?? null);
      if (this.mineWaiting) this.mineRead(answer.found, answer.error ?? null);
    });
    source.addEventListener("live", (event) => this.applyLive(data<Live>(event)));
    source.addEventListener("runs", (event) => {
      this.runs = data<Runs>(event);
      this.switcher.pageChanged();
      this.changed();
    });
    source.addEventListener("missing", () => {
      this.noLog = true;
      this.changed();
    });
    source.addEventListener("problem", (event) => {
      this.problem = data<{ error: string }>(event).error;
      this.changed();
    });
    source.onerror = () => {
      if (this.closed) return;
      this.connection = "reconnecting";
      this.changed();
      // A signed-out page goes to sign-in.
      void api<{ signedIn: boolean }>("GET", "/api/me")
        .then((me) => {
          if (!me.signedIn) location.hash = "#/";
        })
        .catch(() => {});
    };
    source.onopen = () => {
      this.connection = "open";
      this.changed();
    };
  }

  /**
   * A /new or /clear sent from here began another conversation, or the agent
   * went back to an earlier one: it takes this one's place, as in the apps,
   * and this one stays in the list. What was typed since goes along, as the
   * apps keep their box, unless an earlier session has a draft of its own.
   */
  private movedTo(id: string): void {
    if (!draft(this.hostId, this.kind, id)) moveDraft(this.hostId, this.kind, this.draftId, id);
    renameOpen(this.hostId, this.kind, this.draftId, id, false);
    this.over = true;
    replaceWith(`${agentHref(this.hostId, this.kind)}/${encodeURIComponent(id)}`);
  }

  private applyTranscript(event: TranscriptEvent): void {
    const before = this.items;
    if (event.reset || event.from === 0) {
      // The whole conversation: earlier text read in front (reset), or the
      // stream again after the page reconnected, which may have rows at the
      // end the page missed. A row that was here keeps its key, wherever it
      // moved, so React keeps it as it is, opened or not; a key by count
      // once took rows added at the end for rows in front, and every row
      // was drawn again.
      const firstBefore = this.keys[0];
      this.keys = keysFor(before, this.keys, event.items, () => this.nextKey++);
      this.arriving.clear();
      this.items = event.items;
      if (before.length === 0) {
        // The first reading opens at the end. A scroll of the empty page
        // meanwhile is no reader's: Chrome on Android keeps a page its
        // toolbar's height short of its end, so it put the empty page back
        // at its top by itself, and the end let go (the conversation opened
        // at its top).
        this.follow = true;
      } else if (!this.follow && this.keys[0] !== firstBefore) {
        // Rows came or went in front: the reader stays where they were, measured from the foot.
        this.keepFromBottom = this.fromEnd();
      }
    } else {
      const keys = this.keys.slice(0, event.from);
      const fresh: number[] = [];
      event.items.forEach((item, index) => {
        const known = this.keys[event.from + index];
        if (known !== undefined) {
          keys.push(known);
          return;
        }
        const key = this.nextKey++;
        keys.push(key);
        // Their own messages were on screen already, on their way: those land without a second entrance.
        if (item.t !== "user") fresh.push(key);
      });
      // A few rows as the agent writes them rise into place; a catch-up after a reconnect just shows.
      if (fresh.length <= 3) fresh.forEach((key) => this.arriving.add(key));
      this.items = this.items.slice(0, event.from).concat(event.items);
      this.keys = keys;
    }
    this.head = event.head;
    this.problem = null;
    this.switcher.pageChanged();
    this.nameThePage();
    this.outbox = this.head.outbox ?? [];
    this.seenRev = Math.max(this.seenRev, this.head.rev ?? 0);
    // The stream holds them now, or they are in the log already.
    const held = new Set(this.outbox.map((entry) => entry.nonce));
    this.local = this.local.filter((entry) => !held.has(entry.nonce) && !(entry.rev !== undefined && entry.rev <= this.seenRev));
    if (event.reset || event.from === 0) this.armEarlier();
    this.changed();
  }

  private nameThePage(): void {
    document.title = `${this.head?.title ?? t("agent_web_conversation")} · Muxview`;
    describeOpen(this.openKey, { title: this.head?.title ?? null });
  }

  /** After the page drew what changed: the reader's place, Find's marks, and Find for a session opened from a search. */
  drawn(): void {
    if (this.arriving.size > 0) {
      const rows = this.el.rows;
      for (const key of this.arriving) rows?.children[this.keys.indexOf(key)]?.classList.add("arriving");
      this.arriving.clear();
    }
    if (this.keepFromBottom !== null) {
      const fromBottom = this.keepFromBottom;
      this.keepFromBottom = null;
      // A page just drawn has no room for the composer yet, and without it can't scroll as far.
      if (!this.el.main?.style.paddingBottom) this.place();
      this.scrollTop(Math.max(0, this.scrollHeight() - this.room() - fromBottom));
    }
    this.settle();
    this.finder.changed();
    this.finder.redrawn();
    if (this.pendingFind !== null && this.head) {
      const words = this.pendingFind;
      this.pendingFind = null;
      this.finder.start(words, false);
    }
  }

  private applyLive(next: Live): void {
    this.live = next;
    this.background = backgroundRows(next.background ?? null, this.kind, this.background);
    describeOpen(this.openKey, { state: this.running() ? stateOf(next.dialog ? "blocked" : next.status) : null });
    if (this.answering && this.answered !== null && next.dialog?.text !== this.answered) this.answerSettled();
    this.workingAt = performance.now();
    const running = this.running();
    if (this.first && running && (next.status === "idle" || next.status === "done") && !next.dialog && !this.firstGoesBack()) {
      this.firstSent = this.first;
      this.first = null;
      this.queue.push(this.firstSent);
      void this.pump();
    }
    this.completer?.live(running, next.status);
    this.switcher.pageChanged();
    this.changed();
  }

  // ---- Messages on their way ----

  sendNow(): void {
    const field = this.field;
    if (!field) return;
    const text = field.value;
    if (!text.trim() || this.sendBlocked() || this.resuming) return;
    const asked = resumeAsked(text, this.kind);
    if (asked) {
      if (asked.session && !this.streamId) {
        toast(t("agent_web_still_connecting"));
        return;
      }
      field.value = "";
      this.onEdited();
      if (asked.session) void this.goBackTo(asked.session, text);
      else this.showResume(asked.words);
      return;
    }
    if (!this.live?.agent && this.live?.resumes) {
      this.resumeAndSend(text);
      return;
    }
    // The message leaves the box at once and shows at the end of the
    // conversation, marked as on its way, until the agent's log has it.
    // The box is free for the next one.
    const entry: Typed = { nonce: nonce(), text };
    this.local.push(entry);
    this.queue.push(entry);
    field.value = "";
    this.onEdited();
    this.completer?.sent();
    // Read up the conversation: back down to the end, where the message shows.
    const away = !this.follow && !this.atEnd();
    this.follow = true;
    this.stopMine();
    if (away) this.glide(null);
    this.changed();
    void this.pump();
  }

  /**
   * A message typed into a session whose idle tab was closed: the session
   * opens again with the start options, then the message goes, once the
   * agent is at its prompt, as in the apps.
   */
  private resumeAndSend(text: string): void {
    const field = this.field!;
    const entry: Typed = { nonce: nonce(), text };
    this.first = entry;
    this.local.push(entry);
    field.value = "";
    this.onEdited();
    this.follow = true;
    this.resuming = true;
    this.changed();
    api("POST", `${this.base}/continue`, savedOptions(this.hostId, this.kind))
      .catch((error: unknown) => {
        // Not opened again: the message goes back in the box.
        if (this.first === entry) this.first = null;
        this.local = this.local.filter((typed) => typed !== entry);
        if (this.field && !this.field.value.trim()) {
          this.field.value = text;
          this.onEdited();
        }
        toast(message(error));
      })
      .finally(() => {
        this.resuming = false;
        this.changed();
      });
  }

  /**
   * The list `/resume` opens, or null to put it away. A session picked from
   * it is then gone to only where the agent goes back to it in this terminal.
   */
  showResume(words: string | null): void {
    this.resumeWords = words;
    this.resumeProblem = null;
    this.changed();
  }

  /**
   * Back to an earlier session: in this terminal where the agent rests in
   * it, else on that session's own page. Nothing is sent meanwhile. [typed]:
   * the message that named it, put back in the box if it doesn't go.
   */
  async goBackTo(id: string, typed = ""): Promise<void> {
    if (this.resuming) return;
    const listed = this.resumeWords !== null;
    this.resuming = true;
    this.goingTo = id;
    this.resumeProblem = null;
    this.changed();
    try {
      const went = await api<{ here: boolean; id: string }>("POST", `${this.base}/resume`, { stream: this.streamId, session: id });
      const putAway = listed && this.resumeWords === null;
      this.resumeWords = null;
      // The stream may have said so first, or the reader gone elsewhere.
      if (this.closed) return;
      if (went.here) this.movedTo(went.id);
      else if (!putAway) replaceWith(`${agentHref(this.hostId, this.kind)}/${encodeURIComponent(went.id)}`);
    } catch (error) {
      const words = this.resumeFailed(error);
      if (typed) this.putBack(typed);
      if (this.resumeWords === null) toast(words);
      else this.resumeProblem = words;
    } finally {
      this.resuming = false;
      this.goingTo = null;
      this.changed();
    }
  }

  /** A session started with `/resume` as its first message opens the list, as the box does. */
  private firstGoesBack(): boolean {
    const first = this.first;
    const asked = first && resumeAsked(first.text, this.kind);
    if (!first || !asked) return false;
    this.first = null;
    this.local = this.local.filter((entry) => entry !== first);
    if (asked.session) void this.goBackTo(asked.session, first.text);
    else this.showResume(asked.words);
    return true;
  }

  /** A message that went nowhere is in the box again, ahead of what was typed since. */
  private putBack(typed: string): void {
    const field = this.closed ? null : this.field;
    const since = field ? field.value : this.initialDraft();
    const text = since.trim() ? `${typed}\n${since}` : typed;
    if (!field) {
      if (!this.over) this.saveDraft(text);
      return;
    }
    field.value = text;
    this.onEdited();
  }

  private resumeFailed(error: unknown): string {
    switch (error instanceof ApiError ? error.code : undefined) {
      case "not_resumed": return t("agent_resume_failed", agentName(this.kind));
      case "no_session": return t("agent_search_none");
      case "input_not_empty": return t("agent_live_switch_box_not_empty", agentName(this.kind));
      default: return message(error);
    }
  }

  private async pump(): Promise<void> {
    // Until the stream is there, a message has nowhere to be on its way in.
    if (this.sending || this.held || !this.streamId) return;
    this.sending = true;
    try {
      while (this.queue.length > 0 && !this.closed && !this.held) {
        const entry = this.queue[0];
        const stream: string | null = this.streamId;
        try {
          const reply = await api<{ rev?: number | null }>("POST", `${this.base}/send`, { text: entry.text, stream, nonce: entry.nonce });
          this.queue.shift();
          // Sent on a stream left meanwhile: the agent has it, and the one now knows nothing of its counts.
          if (stream !== this.streamId || reply.rev == null || reply.rev <= this.seenRev) this.local = this.local.filter((typed) => typed !== entry);
          else entry.rev = reply.rev;
        } catch (error) {
          const code = error instanceof ApiError ? error.code : undefined;
          if (code === "agent_blocked" && entry === this.firstSent) {
            // A question came up first; the message waits for its answer.
            this.queue.shift();
            this.first = entry;
            this.changed();
            continue;
          }
          // What did not go out goes back in the box, ahead of anything typed since.
          const unsent = this.queue.splice(0);
          this.local = this.local.filter((typed) => !unsent.includes(typed));
          const back = unsent.map((typed) => typed.text).join("\n");
          if (this.closed) {
            // The page has gone on to another conversation: it waits in this one's box.
            const kept = this.initialDraft();
            this.saveDraft(kept.trim() ? `${back}\n${kept}` : back);
          } else if (this.field) {
            this.field.value = this.field.value.trim() ? `${back}\n${this.field.value}` : back;
            this.onEdited();
          }
          // Blocked: a question came up first, and shows.
          if (code === "input_not_empty" && this.kind === "claude") toast(t("agent_input_not_empty"));
          else if (code !== "agent_blocked") toast(message(error));
        }
        this.changed();
      }
    } finally {
      this.sending = false;
    }
  }

  /** Send, or Stop while the agent works and the box is empty. */
  sendOrStop(): void {
    const text = this.field?.value ?? "";
    if (!this.stops(text)) {
      this.sendNow();
      return;
    }
    if (this.stopping) return;
    this.stopping = true;
    this.changed();
    api("POST", `${this.base}/stop`, { stream: this.streamId })
      .catch((error: unknown) => toast(message(error)))
      .finally(() => {
        this.stopping = false;
        this.changed();
      });
  }

  /**
   * An answer to the dialog is on its way, or has landed and the dialog shown
   * is still the one it answered: the dialog's keys wait, so it never reads as
   * unanswered meanwhile and a second tap can't land on what the agent asks next.
   */
  answering = false;
  private answered: string | null = null;
  private answerTimer = 0;

  /** A key of the dialog the agent waits at. Moves (↑ ↓) may follow one another; an answer closes the dialog's keys. */
  pressKey(key: string): Promise<unknown> {
    return this.sendToDialog({ key }, movingKeys.has(key));
  }

  /** A row of Claude Code's dialog drawn natively: the server sends the keys it takes now. It answers, as a key does. */
  pickChoice(position: number): Promise<unknown> {
    return this.sendToDialog({ choice: position }, false);
  }

  private sendToDialog(body: { key: string } | { choice: number }, moves: boolean): Promise<unknown> {
    if (this.answering) return Promise.resolve();
    if (!moves) {
      this.answering = true;
      this.changed();
    }
    const asked = this.live?.dialog?.text ?? null;
    return api("POST", `${this.base}/keys`, { ...body, stream: this.streamId }).then(
      (result) => {
        if (moves) return result;
        this.answered = asked;
        // Looks that keep failing don't hold the dialog's keys for good.
        window.clearTimeout(this.answerTimer);
        this.answerTimer = window.setTimeout(() => this.answerSettled(), 5000);
        if (this.live?.dialog?.text !== asked) this.answerSettled();
        return result;
      },
      (error: unknown) => {
        if (!moves) this.answerSettled();
        throw error;
      },
    );
  }

  private answerSettled(): void {
    window.clearTimeout(this.answerTimer);
    this.answered = null;
    if (!this.answering) return;
    this.answering = false;
    this.changed();
  }

  /** Copies a side answer here: Claude Code's `c` copies on the computer it runs on. */
  copyAnswer(text: string): Promise<boolean> {
    return text ? copyText(text) : Promise.resolve(false);
  }

  /** Continue: Herdr opens the session again, with the start options. */
  continueSession(): Promise<unknown> {
    return api("POST", `${this.base}/continue`, savedOptions(this.hostId, this.kind));
  }

  /** Herdr's hook, once the person has read what it changes and said yes. */
  installHook(): Promise<unknown> {
    return api("POST", `${this.base}/integration`, {});
  }

  // ---- Earlier text ----

  loadEarlier(asked: boolean): void {
    if (this.earlierBusy) return;
    if (!this.streamId) {
      if (asked) toast(t("agent_web_still_connecting"));
      return;
    }
    // The reader wants what came before: the end lets go of them.
    if (asked) this.follow = false;
    this.earlierBusy = true;
    this.earlierFailed = false;
    this.changed();
    api("POST", path("streams", this.streamId, "earlier"))
      .catch((error: unknown) => {
        this.earlierFailed = true;
        toast(message(error));
      })
      .finally(() => {
        this.earlierBusy = false;
        this.changed();
      });
  }

  /**
   * Near the top, earlier text loads by itself once its row has stayed in
   * view a moment, as in the apps: the page goes to the end first, and a row
   * merely drawn on the way there is not enough.
   */
  setEarlierInView(inView: boolean): void {
    this.earlierInView = inView;
    this.armEarlier();
  }

  private armEarlier(): void {
    window.clearTimeout(this.earlierTimer);
    if (!this.earlierInView) return;
    this.earlierTimer = window.setTimeout(() => {
      if (this.earlierInView && this.head?.earlier && !this.earlierBusy && !this.earlierFailed && this.streamId) this.loadEarlier(false);
    }, 350);
  }

  // ---- Opening rows ----

  toggle = (id: string): void => {
    if (this.open.has(id)) this.open.delete(id);
    else this.open.add(id);
    this.changed();
  };

  private reveal(index: number, step: number | null): void {
    // The reader is looking for something: the end lets go of them.
    this.follow = false;
    const item = this.items[index];
    const key = this.keys[index];
    if (!item || key === undefined) return;
    let opened = false;
    if ((item.t === "tools" || item.t === "compacted") && !this.open.has(`r${key}`)) {
      this.open.add(`r${key}`);
      opened = true;
    }
    if (item.t === "tools" && step !== null) {
      const shown = item.steps[step];
      const id = `o${key}:${step}`;
      if (shown?.t === "result" && isLongOutput(shown.text) && !this.open.has(id)) {
        this.open.add(id);
        opened = true;
      }
    }
    if (opened) this.changed();
  }

  // ---- The reader's place ----

  private top(): number {
    return this.box ? this.box.scrollTop : window.scrollY;
  }

  private scrollTop(top: number): void {
    if (this.box) {
      this.box.scrollTop = top;
      return;
    }
    scrollPage(top);
  }

  /** Where the conversation's open part starts: under the bar while it shows, else under the status bar. */
  private underBar(): number {
    const bar = this.el.bar;
    if (!bar) return 0;
    return Math.max(bar.getBoundingClientRect().bottom, parseFloat(getComputedStyle(bar).paddingTop) || 0);
  }

  private scrollHeight(): number {
    return this.box ? this.box.scrollHeight : document.documentElement.scrollHeight;
  }

  /** Under the last row, for the composer: as tall as its text, which may be another when the reader is back. */
  private room(): number {
    return parseFloat(this.el.main?.style.paddingBottom || "0");
  }

  /** From the window's top to the last row's end. */
  private fromEnd(): number {
    return this.scrollHeight() - this.room() - this.top();
  }

  private maxTop(): number {
    return Math.max(0, this.scrollHeight() - (this.box ? this.box.clientHeight : window.innerHeight));
  }

  private atEnd(): boolean {
    return this.top() >= this.maxTop() - 4;
  }

  /** The jump to the end floats once the reader is a little way up; the button to their message is on where it has somewhere to go. */
  showJump(): void {
    const far = !this.follow && this.maxTop() - this.top() >= 120;
    this.el.jump?.classList.toggle("shown", far);
    this.el.jumps?.classList.toggle("shown", far);
    const mine = this.el.mine;
    if (mine instanceof HTMLButtonElement) {
      // Off rather than gone, so the title does not move. Set here, not drawn: it follows the scroll.
      const off = !this.mineEnabled();
      if (mine.disabled !== off) mine.disabled = off;
    }
  }

  toEnd(): void {
    const end = this.maxTop();
    const top = this.top();
    this.autoTop = end;
    // At its end already, or past either end in Safari's bounce, which brings it back by
    // itself. Scrolling now would cut the bounce short on every frame, and the page would shake.
    if (top >= 0 && top < end) this.scrollTop(end);
    this.showJump();
  }

  settle(): void {
    // A glide to the end follows the end as it grows.
    if (this.follow && !this.glideFrame) this.toEnd();
    else this.showJump();
  }

  jumpToEnd(): void {
    this.follow = true;
    this.stopMine();
    this.glide(null);
  }

  /**
   * Scrolls to [target], or to the end (read again each frame, as rows
   * keep coming) when it is null, over a moment rather than at once; from
   * far away most of the way is skipped, so the last screen and a half
   * glides. The reader's own touch, wheel or press stops it where it is.
   */
  private glide(target: number | null): void {
    this.stopGlide();
    const goal = (): number => Math.min(this.maxTop(), Math.max(0, target ?? this.maxTop()));
    const view = this.box ? this.box.clientHeight : window.innerHeight;
    let from = this.top();
    const far = view * 1.5;
    if (Math.abs(goal() - from) > far) {
      from = goal() - Math.sign(goal() - from) * far;
      this.scrollTop(from);
    }
    const distance = Math.abs(goal() - from);
    if (distance < 2 || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      if (target === null) this.toEnd();
      else this.scrollTop(goal());
      this.showJump();
      return;
    }
    const duration = Math.min(460, 240 + distance / 6);
    const began = performance.now();
    const step = (now: number): void => {
      const progress = Math.min(1, (now - began) / duration);
      // Fast at first, settling softly, as a fling comes to rest.
      const eased = 1 - Math.pow(1 - progress, 4);
      const top = from + (goal() - from) * eased;
      this.autoTop = top;
      this.scrollTop(top);
      if (progress < 1) {
        this.glideFrame = requestAnimationFrame(step);
        return;
      }
      this.glideFrame = 0;
      if (target === null && this.follow) this.toEnd();
      else this.showJump();
    };
    this.glideFrame = requestAnimationFrame(step);
  }

  private stopGlide = (): void => {
    if (!this.glideFrame) return;
    cancelAnimationFrame(this.glideFrame);
    this.glideFrame = 0;
  };

  // ---- The person's previous message ----

  /**
   * The person's nearest message above what shows: the last row of theirs
   * that starts above the top of the conversation's open part, under the bar.
   */
  private mineAbove(): number | null {
    const rows = this.el.rows;
    if (!rows || rows.children.length === 0) return null;
    // A row a jump left at the top is not above: only one that starts higher.
    const line = this.underBar() - 4;
    // The first row that starts at or below the line; theirs before it are above.
    let low = 0;
    let high = rows.children.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (rows.children[middle].getBoundingClientRect().top < line) low = middle + 1;
      else high = middle;
    }
    for (let index = Math.min(low, this.items.length) - 1; index >= 0; index--) {
      if (this.items[index]?.t === "user") return index;
    }
    return null;
  }

  /**
   * The bar holds the button to the person's previous message once the
   * conversation has rows, or more to read before them: a button that is
   * always there lives in a bar that is always there, over none of the words.
   */
  get mineOffered(): boolean {
    return this.items.length > 0 || Boolean(this.head?.earlier);
  }

  /** The button is on while a message of theirs is above what shows, or may be further back. */
  private mineEnabled(): boolean {
    if (this.mineBusy) return true;
    return Boolean(this.head?.earlier) || this.mineAbove() !== null;
  }

  /**
   * The button to the person's previous message: their nearest message above
   * what shows comes to the top. With none in what was read, earlier
   * stretches are read first, a few at most; then the top of what was read
   * shows, where the conversation begins or reads on.
   */
  seekMine(): void {
    if (this.mineBusy) return;
    const index = this.mineAbove();
    if (index !== null) {
      this.toRow(index);
      return;
    }
    if (!this.head?.earlier) return;
    if (!this.streamId) {
      toast(t("agent_web_still_connecting"));
      return;
    }
    // The reader wants what came before: the end lets go of them.
    this.follow = false;
    this.mineBusy = true;
    this.mineReads = 0;
    this.changed();
    this.readForMine();
  }

  private readForMine(): void {
    this.mineReads++;
    this.mineWaiting = true;
    api("POST", path("streams", this.streamId!, "earlier")).catch((error: unknown) => {
      this.mineWaiting = false;
      if (!this.mineBusy) return;
      this.mineBusy = false;
      this.changed();
      toast(message(error));
    });
  }

  /** A read for that button ended, after the rows it read: their message, one more read, or the top. */
  private mineRead(found: boolean, error: string | null): void {
    this.mineWaiting = false;
    // Jumped to the end or sent meanwhile: that tap came later, and stands.
    if (!this.mineBusy) return;
    const index = this.mineAbove();
    if (index === null && found && !error && this.head?.earlier && this.mineReads < MINE_READS) {
      this.readForMine();
      return;
    }
    this.mineBusy = false;
    this.changed();
    if (index !== null) this.toRow(index);
    else this.toTop();
  }

  private stopMine(): void {
    if (!this.mineBusy) return;
    this.mineBusy = false;
    this.changed();
  }

  /** The row at the top of the conversation's open part, under the bar. */
  private toRow(index: number): void {
    const row = this.el.rows?.children[index];
    if (!row) return;
    this.follow = false;
    const top = this.underBar() + 8;
    this.glide(Math.max(0, this.top() + row.getBoundingClientRect().top - top));
  }

  private toTop(): void {
    this.follow = false;
    this.glide(0);
  }

  private onScroll = (): void => {
    if (this.follow && Math.abs(this.top() - this.autoTop) < 2) return;
    this.follow = this.atEnd();
    this.showJump();
  };

  private onWheel = (event: WheelEvent): void => {
    this.stopGlide();
    if (event.deltaY < 0 && this.follow) {
      this.follow = false;
      this.showJump();
    }
  };

  /** On a phone the keyboard covers the page's foot without making the page shorter (Safari): the composer moves up over it, and the end with it. */
  private keyboard(): number {
    const viewport = window.visualViewport;
    if (!viewport || viewport.scale > 1.01) return 0;
    // On iOS the screen itself ends at the keyboard (fit).
    if (this.root) return 0;
    // In Safari's bounce at either end, the part you see can sit above the page's window: that is no keyboard.
    return Math.max(0, Math.round(window.innerHeight - viewport.height - Math.max(0, viewport.offsetTop)));
  }

  /** The page ends above the composer, however tall a dialog or a long message makes it, so the end of the conversation always shows over it. */
  place = (): void => {
    const composer = this.el.composer;
    if (!composer) return;
    const covered = this.keyboard();
    composer.classList.toggle("over-keyboard", covered > 0 || this.keyboardUp());
    composer.style.bottom = covered > 0 ? `${covered}px` : "";
    const room = composer.offsetHeight + covered;
    if (this.el.main) this.el.main.style.paddingBottom = `${room + 20}px`;
    this.el.jumps?.style.setProperty("--jump-bottom", `${room + 12}px`);
    // What the browser scrolls into view (a focused link, a key, Find in page) stops clear of the bar and the composer floating over the page.
    const padded = (this.box ?? document.documentElement).style;
    padded.setProperty("scroll-padding-bottom", `${room + 8}px`);
    padded.setProperty("scroll-padding-top", `${(this.el.bar?.offsetHeight ?? 0) + 8}px`);
    this.settle();
  };

  /**
   * iOS, while typing: the screen covers what you see of the page and ends
   * at the keyboard, however Safari pans or shrinks the view, so the bar
   * stays at its top and the composer on its foot. Set in the same frame as
   * the viewport's event.
   */
  private fit = (): void => {
    const root = this.root;
    const viewport = window.visualViewport;
    if (!root || !viewport) return;
    const zoomed = viewport.scale > 1.01;
    root.style.height = zoomed ? "" : `${viewport.height}px`;
    root.style.transform = zoomed ? "" : `translateY(${viewport.offsetTop}px)`;
  };

  /** iOS: the keyboard is up when the part you see is much shorter than the page's window. */
  private keyboardUp(): boolean {
    const viewport = window.visualViewport;
    return Boolean(this.root && viewport && viewport.scale <= 1.01 && window.innerHeight - viewport.height > 80);
  }

  private placeOnScreen(): number | null {
    if (this.follow) return null;
    const rows = this.el.rows;
    if (!rows) return null;
    // The first row whose foot is below the bar.
    const top = this.underBar();
    let low = 0;
    let high = rows.children.length - 1;
    let found: number | null = null;
    while (low <= high) {
      const middle = (low + high) >> 1;
      if (rows.children[middle].getBoundingClientRect().bottom > top) {
        found = middle;
        high = middle - 1;
      } else {
        low = middle + 1;
      }
    }
    return found;
  }

  private scrollToRect(rect: DOMRect): void {
    this.follow = false;
    const top = this.underBar() + 8;
    const bottom = (this.el.composer?.getBoundingClientRect().top ?? window.innerHeight) - 8;
    if (rect.top < top || rect.bottom > bottom) this.scrollTop(Math.max(0, this.top() + rect.top - (top + (bottom - top) * 0.35)));
    this.showJump();
  }

  /** iOS: a field is about to take the keyboard; the page still scrolls. Its place goes to the screen's box, and the bar holds. */
  willType(): void {
    if (this.root) return;
    this.stopGlide();
    this.carried = window.scrollY;
    this.fullHeight = window.visualViewport?.height ?? 0;
    holdBar(true);
  }

  /**
   * iOS: calls [done] once the keyboard has gone, at once if none is up,
   * and returns what cancels it. As the keyboard goes, Safari puts the page
   * back where it was before it came; the page scrolls again only after
   * that, or the two fight over where it is.
   */
  afterKeyboard(done: () => void): () => void {
    const viewport = window.visualViewport;
    if (!viewport || !this.root || viewport.height >= this.fullHeight - 1) {
      done();
      return () => undefined;
    }
    const from = viewport.height;
    const cancel = (): void => {
      viewport.removeEventListener("resize", resized);
      clearTimeout(timer);
    };
    const finish = (): void => {
      cancel();
      done();
    };
    const resized = (): void => {
      if (viewport.height > from + 100) finish();
    };
    viewport.addEventListener("resize", resized);
    // A keyboard that stays (for a field outside the conversation) lets go too.
    const timer = window.setTimeout(finish, 1200);
    return cancel;
  }

  /** iOS: the keyboard is going; the screen's box still scrolls. Its place goes back to the page. */
  willStopTyping(): void {
    if (!this.box) return;
    this.stopGlide();
    this.carried = this.box.scrollTop;
  }

  /**
   * iOS: the screen now follows the visual viewport while a field has the
   * keyboard ([screen] has its class), or the page scrolls again; either
   * way the conversation shows where it was.
   */
  followKeyboard(on: boolean, screen: HTMLElement | null): void {
    if (on) {
      const box = screen?.querySelector<HTMLElement>(":scope > .screen-body") ?? null;
      if (this.root || !screen || !box || !window.visualViewport) return;
      this.root = screen;
      this.box = box;
      box.scrollTop = this.carried;
      window.scrollTo(0, 0);
      this.fit();
      holdPage(true);
    } else {
      if (!this.root) return;
      holdPage(false);
      this.root.style.height = "";
      this.root.style.transform = "";
      this.root = null;
      this.box = null;
      scrollPage(this.carried);
      holdBar(false);
    }
    this.place();
  }

  /** Another conversation took this one's place (a /new): it isn't kept. */
  over = false;

  /**
   * Starts following: the stream, the scroll, the keyboard. A conversation
   * that was left open shows as it was, and catches up as its stream comes.
   */
  start(): void {
    this.closed = false;
    if (this.head) this.nameThePage();
    const firstText = takeFirst(`${this.hostId}/${this.kind}/${this.sessionId}`);
    if (firstText) {
      this.first = { nonce: nonce(), text: firstText };
      this.local.push(this.first);
      this.changed();
    }
    this.connect();
    const viewport = window.visualViewport;
    const onViewport = (): void => {
      this.fit();
      this.place();
    };
    // The page scrolls, or on iOS while typing the screen's own box (see followKeyboard).
    const box = followsViewport() ? (this.el.main?.closest(".screen")?.querySelector<HTMLElement>(":scope > .screen-body") ?? null) : null;
    const scrollers: (HTMLElement | Window)[] = box ? [window, box] : [window];
    for (const scroller of scrollers) {
      scroller.addEventListener("scroll", this.onScroll, { passive: true });
      scroller.addEventListener("wheel", this.onWheel as EventListener, { passive: true });
      scroller.addEventListener("touchstart", this.stopGlide, { passive: true });
      scroller.addEventListener("mousedown", this.stopGlide, { passive: true });
    }
    viewport?.addEventListener("resize", onViewport);
    viewport?.addEventListener("scroll", onViewport);
    this.cleanups.push(() => {
      for (const scroller of scrollers) {
        scroller.removeEventListener("scroll", this.onScroll);
        scroller.removeEventListener("wheel", this.onWheel as EventListener);
        scroller.removeEventListener("touchstart", this.stopGlide);
        scroller.removeEventListener("mousedown", this.stopGlide);
      }
      this.stopGlide();
      viewport?.removeEventListener("resize", onViewport);
      viewport?.removeEventListener("scroll", onViewport);
    });
    // ⌘F (Ctrl+F elsewhere) opens Find, as in the apps with a keyboard; a second one in Find's own field is the browser's.
    const mac = /Mac|iPhone|iPad/.test(navigator.platform);
    const onKey = (event: KeyboardEvent): void => {
      if ((mac ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "f") {
        if (!this.head || (this.finder.active() && document.activeElement === this.findField)) return;
        event.preventDefault();
        this.finder.start();
        return;
      }
      this.finder.key(event);
    };
    window.addEventListener("keydown", onKey);
    this.cleanups.push(() => window.removeEventListener("keydown", onKey));
  }

  /** Before the page goes: where the reader was. */
  leave(): void {
    this.leftAt = this.follow || !this.head ? null : this.fromEnd();
  }

  /** How far over the last row's end the reader left it; null at the end itself. */
  get leftFromEnd(): number | null {
    return this.keepFromBottom;
  }

  /** Off the screen, still open: it follows nothing until it shows again, and keeps what was read. */
  rest(): void {
    this.closed = true;
    document.documentElement.style.removeProperty("scroll-padding-bottom");
    document.documentElement.style.removeProperty("scroll-padding-top");
    this.source?.close();
    this.source = null;
    this.streamId = null;
    this.connection = "connecting";
    this.finder.end();
    window.clearTimeout(this.earlierTimer);
    this.cleanups.splice(0).forEach((cleanup) => cleanup());
    // The next stream counts its own messages, and tells of those on their way.
    this.seenRev = 0;
    this.outbox = [];
    this.local = this.local.filter((entry) => this.queue.includes(entry) || entry === this.first);
    this.earlierInView = false;
    this.earlierBusy = false;
    this.mineBusy = false;
    this.mineWaiting = false;
    this.arriving.clear();
    this.keepFromBottom = this.leftAt;
    this.leftAt = null;
    this.answerSettled();
    this.switcher.toggleMenu(false);
    this.resumeWords = null;
    // The agent's own menu was open in its terminal: how that went is read anew.
    if (this.held) this.over = true;
  }

  /** Closed: nothing of it is kept. */
  close(): void {
    if (!this.closed) this.rest();
    this.switcher.close();
    this.listeners.clear();
  }
}
