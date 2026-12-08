// What was typed into a conversation's message box and not sent yet, kept in
// this browser for each session, as the apps keep it on the device: leaving
// the conversation or reloading the page doesn't lose it.

const storageKey = "muxview.drafts.v1";
/** Past this many, the oldest go first, as in the apps. */
const limit = 40;

type Drafts = Record<string, { text: string; at: number }>;

const draftKey = (host: string, kind: string, session: string): string => `${host}/${kind}/${session.toLowerCase()}`;

function read(): Drafts {
  try {
    const value = JSON.parse(localStorage.getItem(storageKey) ?? "{}");
    return typeof value === "object" && value ? value : {};
  } catch {
    return {};
  }
}

function write(drafts: Drafts): void {
  try {
    localStorage.setItem(storageKey, JSON.stringify(drafts));
  } catch {
    // A browser that keeps nothing loses the draft with the page.
  }
}

/** [session] is the session id, or the agent before one is known (`agent:<id>`). */
export function draft(host: string, kind: string, session: string): string {
  const entry = read()[draftKey(host, kind, session)];
  return typeof entry?.text === "string" ? entry.text : "";
}

export function setDraft(host: string, kind: string, session: string, text: string): void {
  const drafts = read();
  const key = draftKey(host, kind, session);
  if (!text.trim()) {
    if (!(key in drafts)) return;
    delete drafts[key];
  } else {
    // Taken out and put back, so the newest is also last within one millisecond.
    delete drafts[key];
    drafts[key] = { text, at: Date.now() };
    const keys = Object.keys(drafts);
    if (keys.length > limit) {
      keys
        .sort((a, b) => (drafts[a]?.at ?? 0) - (drafts[b]?.at ?? 0))
        .slice(0, keys.length - limit)
        .forEach((stale) => delete drafts[stale]);
    }
  }
  write(drafts);
}

/** The conversation is known by another id now (its session id, or the one a `/new` began): its draft goes along. */
export function moveDraft(host: string, kind: string, from: string, to: string): void {
  const text = draft(host, kind, from);
  if (!text || from.toLowerCase() === to.toLowerCase()) return;
  setDraft(host, kind, from, "");
  setDraft(host, kind, to, text);
}
