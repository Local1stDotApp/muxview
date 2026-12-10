// The page's addresses, as hash routes (the same ones the page has always
// had, so bookmarks and the apps' links keep working), and the question a
// page with unsaved changes asks before it is left.

import { useSyncExternalStore } from "react";
import { historyPlace, routed, shownAddress, shownPlace, stay } from "../core/nav";
import { movePage } from "./motion";

export type SetupPage =
  | { name: "tab" }
  | { name: "documents"; doc: string }
  | { name: "document"; doc: string; path: string | null }
  | { name: "file"; path: string }
  | { name: "model" }
  | { name: "codex"; key: "approval_policy" | "sandbox_mode" }
  | { name: "permissions" }
  | { name: "plugins" };

export type Route =
  | { page: "hosts" }
  | { page: "sessions"; host: string; kind: string; q: string }
  | { page: "projects"; host: string; kind: string }
  | { page: "project"; host: string; kind: string; key: string }
  | { page: "new"; host: string; kind: string; project: string | null }
  | { page: "setup"; host: string; kind: string; setup: SetupPage }
  | { page: "conversation"; host: string; kind: string; session: string; find: string | null };

export type AgentRoute = Exclude<Route, { page: "hosts" }>;

const decode = (part: string): string => {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
};

/** The page for an address: after a "?", the words of a search (q) or of Find (find), the file a Setup page shows (path), or New session's folder (project). */
export function parseRoute(hash: string): Route {
  const [where = "", query = ""] = hash.replace(/^#\/?/, "").split("?");
  const parts = where.split("/").filter(Boolean).map(decode);
  const words = new URLSearchParams(query);
  if (parts[0] !== "h" || parts.length < 3) return { page: "hosts" };
  const host = parts[1];
  const kind = parts[2];
  if (parts[3] === "setup") return { page: "setup", host, kind, setup: setupPage(kind, parts.slice(4), words) };
  if (parts.length === 3) return { page: "sessions", host, kind, q: words.get("q") ?? "" };
  if (parts[3] === "projects") return parts[4] ? { page: "project", host, kind, key: parts[4] } : { page: "projects", host, kind };
  if (parts.length === 4 && parts[3] === "new") return { page: "new", host, kind, project: words.get("project") };
  return { page: "conversation", host, kind, session: parts[3], find: words.get("find") };
}

/** The Setup page for the address after `#/h/{host}/{kind}/setup`; the tab itself for one this agent doesn't have. */
function setupPage(kind: string, rest: string[], words: URLSearchParams): SetupPage {
  const [page, arg] = rest;
  const filePath = words.get("path");
  if (page === "documents" && arg) return { name: "documents", doc: arg };
  if (page === "document" && arg) return { name: "document", doc: arg, path: filePath };
  if (page === "file" && filePath) return { name: "file", path: filePath };
  if (page === "model" && (kind === "claude" || kind === "codex")) return { name: "model" };
  if (page === "codex" && kind === "codex" && (arg === "approval_policy" || arg === "sandbox_mode")) return { name: "codex", key: arg };
  if (page === "permissions" && kind === "claude") return { name: "permissions" };
  if (page === "plugins" && (kind === "claude" || kind === "codex")) return { name: "plugins" };
  return { name: "tab" };
}

export const agentHref = (host: string, kind: string): string => `#/h/${encodeURIComponent(host)}/${encodeURIComponent(kind)}`;

/** An agent's home: its sessions, its projects or its Setup tab, as the sidebar shows them. */
export function isHome(route: Route): boolean {
  return route.page === "sessions" || route.page === "projects" || (route.page === "setup" && route.setup.name === "tab");
}

/** Whether two routes are pages of the same agent on the same host. */
export function sameAgent(a: Route, b: Route): boolean {
  return a.page !== "hosts" && b.page !== "hosts" && a.host === b.host && a.kind === b.kind;
}

/** The page an address shows, for keeping one screen while only its words change. */
export function routeKey(route: Route): string {
  switch (route.page) {
    case "hosts":
      return "hosts";
    case "setup":
      return `setup:${route.host}/${route.kind}/${JSON.stringify(route.setup)}`;
    case "conversation":
      return `conversation:${route.host}/${route.kind}/${route.session}`;
    case "project":
      return `project:${route.host}/${route.kind}/${route.key}`;
    case "new":
      return `new:${route.host}/${route.kind}/${route.project ?? ""}`;
    default:
      return `${route.page}:${route.host}/${route.kind}`;
  }
}

/** One screen for each page; an agent's tabs share one, so a tab changes without the page being drawn anew. */
export function screenKey(route: Route): string {
  if (isHome(route) && route.page !== "hosts") return `home:${route.host}/${route.kind}`;
  return routeKey(route);
}

// ---- Following the address ----

let address = "";
let started = false;
/** How the page got to the address shown: a new entry, Back (or Forward to an entry it had), or one in its place. */
let move: "push" | "pop" | "replace" = "push";
let unsaved: (() => boolean) | null = null;
let skipGuard = false;

/** A leave the person was asked about: where it went, and the entry it went to, if the history had it. */
export interface Leaving {
  target: string;
  place: number | null;
}
let leaving: Leaving | null = null;

const listeners = new Set<() => void>();
const emit = (): void => listeners.forEach((listener) => listener());
const subscribe = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

function commit(): void {
  const before = shownPlace();
  const place = historyPlace();
  move = place === null ? "push" : place === before ? "replace" : "pop";
  routed(location.hash);
  const next = location.hash;
  // The first page just shows; after it, a move to another screen is drawn as one.
  const changesPage = started && screenKey(parseRoute(address)) !== screenKey(parseRoute(next));
  started = true;
  movePage(move, changesPage, () => {
    address = next;
    leaving = null;
    emit();
  });
}

/** A page with changes not saved yet asks before it goes; called off, the address goes back to it. */
function moved(): void {
  // Back on the page shown, as after leaving was called off: it stays as it is.
  if (location.hash === shownAddress()) return;
  if (skipGuard) {
    skipGuard = false;
    commit();
    return;
  }
  if (unsaved?.()) {
    leaving = { target: location.hash, place: historyPlace() };
    stay();
    emit();
    return;
  }
  commit();
}

export function startRouting(): void {
  window.addEventListener("hashchange", moved);
  commit();
}

/** The page shown holds changes not saved yet while [check] says so; leaving it asks first. */
export function setUnsaved(check: (() => boolean) | null): void {
  unsaved = check;
}

export function hasUnsaved(): boolean {
  return unsaved?.() ?? false;
}

/** The person chose to drop their changes: the page goes where it was going. */
export function discardAndLeave(): void {
  const going = leaving;
  leaving = null;
  emit();
  if (!going) return;
  skipGuard = true;
  if (going.place !== null) {
    const steps = going.place - shownPlace();
    if (steps !== 0) history.go(steps);
    else skipGuard = false;
  } else {
    location.hash = going.target;
  }
}

/** The person chose to stay. */
export function keepEditing(): void {
  leaving = null;
  emit();
}

export const useAddress = (): string => useSyncExternalStore(subscribe, () => address);
export const useLeaving = (): Leaving | null => useSyncExternalStore(subscribe, () => leaving);
export const lastMove = (): "push" | "pop" | "replace" => move;
