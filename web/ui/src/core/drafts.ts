// What was typed into a conversation's message box and not sent yet. The
// Muxview server keeps it, so every browser signed in to it finds the same
// draft: leaving the conversation, reloading the page or opening it in another
// browser doesn't lose it. Each browser keeps a copy too, which shows at once
// and holds what was typed while the server couldn't be reached.

const storageKey = "muxview.drafts.v1";
/** Past this many, the oldest go first, as in the apps and on the server. */
const limit = 40;
/** How long typing pauses before the server gets the text. */
const sendAfter = 600;
/** Reads of the server's drafts closer together than this are one. */
const readEvery = 1500;

/**
 * One box's text and when it was typed here. [server] is when the server took
 * the text, by its clock; [pending] text typed here the server hasn't taken
 * yet, a blank one a box emptied here.
 */
type Entry = { text: string; at: number; server?: number; pending?: boolean };
type Drafts = Record<string, Entry>;

/** How the drafts reach the server: the page's API, or a stand-in in tests. */
export interface DraftServer {
  all(): Promise<Record<string, { text: string; at: number }>>;
  /** Keeps [text] as the session's draft (blank removes it); when the server took it. */
  put(host: string, kind: string, session: string, text: string): Promise<number>;
}

let server: DraftServer | null = null;
const listeners = new Set<() => void>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();
/** Each box's writes on their way to the server, one after another so the last one typed lands last. */
const sending = new Map<string, Promise<void>>();
let lastRead = 0;
let reading: Promise<void> | null = null;

const draftKey = (host: string, kind: string, session: string): string => `${host}/${kind}/${session.toLowerCase()}`;

function parts(key: string): [string, string, string] {
  const first = key.indexOf("/");
  const second = key.indexOf("/", first + 1);
  return [key.slice(0, first), key.slice(first + 1, second), key.slice(second + 1)];
}

function read(): Drafts {
  try {
    const value = JSON.parse(localStorage.getItem(storageKey) ?? "{}");
    return typeof value === "object" && value ? value : {};
  } catch {
    return {};
  }
}

function write(drafts: Drafts): void {
  const keys = Object.keys(drafts);
  if (keys.length > limit) {
    keys
      .sort((a, b) => (drafts[a]?.at ?? 0) - (drafts[b]?.at ?? 0))
      .slice(0, keys.length - limit)
      .forEach((stale) => delete drafts[stale]);
  }
  try {
    localStorage.setItem(storageKey, JSON.stringify(drafts));
  } catch {
    // A browser that keeps nothing still has the server's.
  }
}

/** Not taken by the server yet: typed here, or kept here before the server kept drafts. */
const unsent = (entry: Entry): boolean => Boolean(entry.pending) || entry.server === undefined;

/** [session] is the session id, or the agent before one is known (`agent:<id>`). */
export function draft(host: string, kind: string, session: string): string {
  const entry = read()[draftKey(host, kind, session)];
  return typeof entry?.text === "string" ? entry.text : "";
}

export function setDraft(host: string, kind: string, session: string, text: string): void {
  const drafts = read();
  const key = draftKey(host, kind, session);
  const before = drafts[key];
  if (!text.trim()) {
    if (!before || (before.pending && !before.text)) return;
    // The server's copy goes too; one it never had, nor is getting, needs nothing sent.
    if (before.server === undefined && !sending.has(key)) delete drafts[key];
    else drafts[key] = { text: "", at: Date.now(), server: before.server, pending: true };
  } else {
    // Taken out and put back, so the newest is also last within one millisecond.
    delete drafts[key];
    drafts[key] = { text, at: Date.now(), server: before?.server, pending: true };
  }
  write(drafts);
  if (key in drafts) sendSoon(key);
}

/** The conversation is known by another id now (its session id, or the one a `/new` began): its draft goes along. */
export function moveDraft(host: string, kind: string, from: string, to: string): void {
  const text = draft(host, kind, from);
  if (!text || from.toLowerCase() === to.toLowerCase()) return;
  setDraft(host, kind, from, "");
  setDraft(host, kind, to, text);
}

/** Calls [listener] when drafts came from the server; returns how to stop. */
export function onDraftsChanged(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** From here on the drafts go to [to] and come from it, starting with what this browser holds. */
export function connectDrafts(to: DraftServer | null): Promise<void> {
  server = to;
  timers.forEach((timer) => clearTimeout(timer));
  timers.clear();
  lastRead = 0;
  return to ? readDrafts() : Promise.resolve();
}

function sendSoon(key: string): void {
  if (!server) return;
  const timer = timers.get(key);
  if (timer !== undefined) clearTimeout(timer);
  timers.set(
    key,
    setTimeout(() => {
      timers.delete(key);
      void send(key);
    }, sendAfter),
  );
}

function send(key: string): Promise<void> {
  const next = (sending.get(key) ?? Promise.resolve()).then(() => sendNow(key));
  sending.set(key, next);
  void next.finally(() => {
    if (sending.get(key) === next) sending.delete(key);
  });
  return next;
}

async function sendNow(key: string): Promise<void> {
  const to = server;
  const entry = read()[key];
  if (!to || !entry || !unsent(entry)) return;
  const [host, kind, session] = parts(key);
  const text = entry.text;
  let at: number;
  try {
    at = await to.put(host, kind, session, text);
  } catch {
    // Still unsent: the next read of the server's drafts sends it.
    return;
  }
  const drafts = read();
  const now = drafts[key];
  // Typed into again meanwhile: that goes next.
  if (!now || now.text !== text) return;
  if (!text) delete drafts[key];
  else drafts[key] = { ...now, server: at, pending: false };
  write(drafts);
}

/**
 * Takes what the server holds, except where this browser has text the server
 * hasn't taken, which goes to it instead. A draft the server no longer has was
 * sent or emptied in another browser, and goes here too.
 */
export function readDrafts(): Promise<void> {
  if (!server) return Promise.resolve();
  if (reading) return reading;
  if (Date.now() - lastRead < readEvery) return Promise.resolve();
  const from = server;
  reading = (async () => {
    let held: Record<string, { text: string; at: number }>;
    try {
      held = await from.all();
    } catch {
      return;
    }
    lastRead = Date.now();
    const drafts = read();
    let changed = false;
    for (const [key, there] of Object.entries(held)) {
      const here = drafts[key];
      if (here && (unsent(here) || here.server === there.at)) continue;
      delete drafts[key];
      drafts[key] = { text: there.text, at: Date.now(), server: there.at };
      changed = true;
    }
    for (const [key, here] of Object.entries(drafts)) {
      if (key in held || unsent(here)) continue;
      delete drafts[key];
      changed = true;
    }
    write(drafts);
    for (const [key, here] of Object.entries(read())) if (unsent(here)) void send(key);
    if (changed) listeners.forEach((listener) => listener());
  })().finally(() => {
    reading = null;
  });
  return reading;
}
