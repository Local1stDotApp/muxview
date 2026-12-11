// Where the page came from, so that Back, or a form that is done, returns
// the way the person came instead of piling copies of pages onto the
// history. Each entry the page makes carries its place in the history, and
// the tab keeps the addresses by place, so Back after Back still knows.

const storageKey = "muxview.history";
let stack: string[] = kept();
let index = -1;

function kept(): string[] {
  try {
    const value = JSON.parse(sessionStorage.getItem(storageKey) ?? "[]");
    return Array.isArray(value) ? value.map(String) : [];
  } catch {
    return [];
  }
}

function keep(): void {
  try {
    sessionStorage.setItem(storageKey, JSON.stringify(stack));
  } catch {
    // Nothing kept: Back links then add entries instead of going back.
  }
}

function placeOf(state: unknown): number | null {
  const at = (state as { muxview?: unknown } | null)?.muxview;
  return typeof at === "number" ? at : null;
}

/** An address without its "#/" and search words: the page it is, so "" and "#/" are the same one. */
const pageOf = (hash: string): string => hash.replace(/^#\/?/, "").split("?")[0];

/** Called on every route change, with the address shown now. */
export function routed(hash: string): void {
  // The browser puts each page's scroll back on Back and Forward, as on any
  // site: Safari's swipe back shows its picture of the page before only
  // when it does (else a blank page slides in). The router draws that page
  // as the browser goes back, before its scroll lands (router.ts). An
  // entry keeps its setting across reloads, and some were set "manual".
  history.scrollRestoration = "auto";
  const at = placeOf(history.state);
  if (at === null) {
    // A new entry: the ones that came after the page before it are gone.
    index += 1;
    stack = stack.slice(0, index);
    history.replaceState({ ...(history.state ?? {}), muxview: index }, "");
  } else {
    index = at;
  }
  stack[index] = hash;
  keep();
}

/** The place in the history of the entry the browser shows now; null for one the page has not seen yet (a link's new entry). */
export function historyPlace(): number | null {
  return placeOf(history.state);
}

/** The place in the history of the page shown. */
export function shownPlace(): number {
  return index;
}

/** Whether the page before this one is [href]. */
export function cameFrom(href: string): boolean {
  return index > 0 && stack[index - 1] !== undefined && pageOf(stack[index - 1]) === pageOf(href);
}

/** The address of the page shown, as last routed or changed in place. */
export function shownAddress(): string {
  return index >= 0 ? stack[index] ?? "" : "";
}

/** The address of the page before this one, if this visit has one. */
export function previousRoute(): string | null {
  return index > 0 ? stack[index - 1] ?? null : null;
}

/** One step back in the history, the page's own way (the router's, which draws the page before as it goes). */
let goBack: () => void = () => history.back();

export function setGoBack(back: () => void): void {
  goBack = back;
}

/** The page's own Back, to the page it came from. */
export function back(): void {
  goBack();
}

/** Back to [href]: the browser's Back when that is where the page came from, otherwise in this page's place. */
export function leave(href: string): void {
  if (cameFrom(href)) {
    goBack();
    return;
  }
  replaceWith(href);
}

/** [href] in this page's place, as a started session takes New session's: Back then skips it. */
export function replaceWith(href: string): void {
  history.replaceState({ muxview: index }, "", href);
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

/**
 * Where a page of an agent goes back to: the list it was opened from (its
 * sessions or a search of them, its projects or a project), or else
 * [home], its sessions.
 */
export function listBack(home: string): string {
  const before = previousRoute();
  if (!before) return home;
  const page = pageOf(before);
  const base = pageOf(home);
  return page === base || page === `${base}/projects` || page.startsWith(`${base}/projects/`) ? before : home;
}

/** The address of this page changes without a new entry, as a search's words do. */
export function replaceAddress(hash: string): void {
  history.replaceState(history.state, "", hash);
  if (index < 0) return;
  stack[index] = hash;
  keep();
}

/** Leaving was called off: back to this page's entry, the way the browser left it. */
export function stay(): void {
  const at = placeOf(history.state);
  if (at !== null && at !== index) history.go(index - at);
  // A link's new entry: this page's is the one before it.
  else history.back();
}
