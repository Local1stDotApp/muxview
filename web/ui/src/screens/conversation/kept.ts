// The conversations left open, as they were read: going back to one shows it
// at once, where the reader left it, and catches up from there.

import { openKey, openSessions, subscribeOpen } from "../../core/open";
import { ConversationController } from "./controller";

/** Past these, the one shown longest ago is read again when it shows. */
const MOST = 8;

/** Latest shown last. */
const kept = new Map<string, ConversationController>();

/** The conversation at this address: the one left open there, or a new one. */
export function conversationAt(host: string, kind: string, session: string, find: string | null): ConversationController {
  const key = openKey({ host, kind, session });
  const known = kept.get(key);
  if (known) {
    kept.delete(key);
    known.findWords(find);
    return known;
  }
  return new ConversationController(host, kind, session, find);
}

/** The one on screen now. */
let shown: ConversationController | null = null;

export function onScreen(c: ConversationController | null): void {
  shown = c;
}

/** What was read of it, for its picture among what is open. */
export const keptAt = (key: string): ConversationController | null => (shown?.openKey === key ? shown : (kept.get(key) ?? null));

/** Its page is gone: kept while it is open, unless another conversation took its place. */
export function keepConversation(c: ConversationController): void {
  for (const [key, one] of kept) if (one === c) kept.delete(key);
  if (c.over || !openSessions().some((one) => openKey(one) === c.openKey)) {
    c.close();
    return;
  }
  kept.set(c.openKey, c);
  while (kept.size > MOST) {
    const [oldest, one] = kept.entries().next().value!;
    kept.delete(oldest);
    one.close();
  }
}

// Closed from the row: what was read of it goes too.
subscribeOpen(() => {
  const open = new Set(openSessions().map(openKey));
  for (const [key, one] of kept) {
    if (open.has(key)) continue;
    kept.delete(key);
    one.close();
  }
});
