// What is open: a session looked at stays open until it is closed, so
// moving between a few of them is one tap, swipe or key, as in the apps.
// Leaving one for the list closes nothing. The row belongs to this browser
// tab and is kept for its next reload.

export type OpenState = "waiting" | "working" | null;

export interface OpenSession {
  host: string;
  kind: string;
  session: string;
  hostName: string;
  title: string | null;
  state: OpenState;
}

export const openKey = (at: { host: string; kind: string; session: string }): string => `${at.host}/${at.kind}/${at.session}`;

const storageKey = "muxview.open";
/** More than anyone moves between; past it the one opened longest ago goes. */
const MOST = 24;

let row: OpenSession[] = read();
/** The keys shown, latest last: closing one goes back to the one before it. */
let shown: string[] = [];
const listeners = new Set<() => void>();

function read(): OpenSession[] {
  try {
    const value: unknown = JSON.parse(sessionStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(value)) return [];
    return value
      .filter((one) => typeof one?.host === "string" && typeof one?.kind === "string" && typeof one?.session === "string")
      .map((one) => ({ host: one.host, kind: one.kind, session: one.session, hostName: String(one.hostName ?? one.host), title: typeof one.title === "string" ? one.title : null, state: null }));
  } catch {
    return [];
  }
}

function set(next: OpenSession[]): void {
  row = next;
  try {
    // Who waits or works is asked again after a reload.
    sessionStorage.setItem(storageKey, JSON.stringify(next.map(({ state: _state, ...kept }) => kept)));
  } catch {
    // Not kept: a reload starts with the session it shows.
  }
  listeners.forEach((listener) => listener());
}

export const openSessions = (): OpenSession[] => row;

export function subscribeOpen(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The session shows now: it joins the row's end, or keeps its place there. */
export function showing(at: { host: string; kind: string; session: string }, hostName: string): void {
  const key = openKey(at);
  shown = [...shown.filter((other) => other !== key), key];
  if (row.some((one) => openKey(one) === key)) return;
  const next = [...row, { host: at.host, kind: at.kind, session: at.session, hostName, title: null, state: null }];
  while (next.length > MOST) next.splice(0, 1);
  set(next);
}

/** What is known of it changed: its title, its server's name, whether its agent waits or works. */
export function describeOpen(key: string, facts: Partial<Pick<OpenSession, "title" | "hostName" | "state">>): void {
  const now = row.find((one) => openKey(one) === key);
  if (!now) return;
  const next = { ...now, ...facts };
  if (next.title === now.title && next.hostName === now.hostName && next.state === now.state) return;
  set(row.map((one) => (one === now ? next : one)));
}

/** When each server's agent was last looked at, by whoever looked. */
const looks = new Map<string, number>();
export const lookedAt = (host: string, kind: string): number => looks.get(`${host}/${kind}`) ?? -Infinity;

interface Look {
  /** By session id, lower case. */
  sessions?: Record<string, { live: string | null }>;
  /** Running, with no log in the list yet: by the agent's id. */
  others?: { id: string; live: string | null }[];
}

/** A look at who waits or works on one agent of one server. The one shown knows better by itself: [except]. */
export function markOpen(host: string, kind: string, look: Look, except: string | null = null): void {
  looks.set(`${host}/${kind}`, performance.now());
  const others = new Map((look.others ?? []).map((one) => [one.id.toLowerCase(), one.live]));
  let changed = false;
  const next = row.map((one) => {
    if (one.host !== host || one.kind !== kind || openKey(one) === except) return one;
    const id = one.session.toLowerCase();
    const state = stateOf(look.sessions?.[id]?.live ?? others.get(id));
    if (state === one.state) return one;
    changed = true;
    return { ...one, state };
  });
  if (changed) set(next);
}

export function stateOf(live: string | null | undefined): OpenState {
  return live === "blocked" ? "waiting" : live === "working" ? "working" : null;
}

/** The session goes on under another id (its log came, or a /new took its place): the same place in the row. */
export function renameOpen(host: string, kind: string, from: string, to: string, sameConversation: boolean): void {
  if (from === to) return;
  const before = openKey({ host, kind, session: from });
  const after = openKey({ host, kind, session: to });
  shown = shown.map((key) => (key === before ? after : key));
  const place = row.find((one) => openKey(one) === before);
  if (!place) return;
  // Open under its new id already: that one stays.
  if (row.some((one) => openKey(one) === after)) {
    set(row.filter((one) => one !== place));
    return;
  }
  set(row.map((one) => (one === place ? { ...one, session: to, title: sameConversation ? one.title : null } : one)));
}

/** Closes it; the agent goes on in its terminal. Returns what to show instead of it: the one shown before, else its neighbour, else nothing. */
export function closeOpen(key: string): OpenSession | null {
  const at = row.findIndex((one) => openKey(one) === key);
  shown = shown.filter((other) => other !== key);
  if (at < 0) return null;
  const next = row.filter((_, index) => index !== at);
  set(next);
  const before = [...shown].reverse().map((other) => next.find((one) => openKey(one) === other)).find(Boolean);
  return before ?? next[Math.min(at, next.length - 1)] ?? null;
}

/** The next one along the row, or the one before; null at its ends, unless it goes [around]. */
export function alongOpen(key: string, step: 1 | -1, around = false): OpenSession | null {
  const at = row.findIndex((one) => openKey(one) === key);
  if (at < 0 || row.length < 2) return null;
  const to = at + step;
  if (to >= 0 && to < row.length) return row[to];
  return around ? row[(to + row.length) % row.length] : null;
}

/** The next one along the row whose agent waits for the person, going around. */
export function nextWaiting(key: string | null): OpenSession | null {
  const at = row.findIndex((one) => openKey(one) === key);
  for (let step = 1; step <= row.length; step++) {
    const one = row[(at + step + row.length) % row.length];
    if (one?.state === "waiting" && openKey(one) !== key) return one;
  }
  return null;
}
