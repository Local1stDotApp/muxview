// Calls to the Muxview server. Every call sends the header a page on another
// site cannot send; a call that finds the person signed out shows sign-in.

import { t } from "./l10n";

export class ApiError extends Error {
  constructor(message: string, readonly status: number, readonly code?: string) {
    super(message);
  }
}

/** Failures the page words itself, by the code the server gives them. */
const codeWords: Record<string, string> = {
  wrong_token: "agent_web_token_wrong",
  locked_out: "agent_web_token_locked",
  not_running: "agent_web_not_running_error",
  no_dialog: "agent_web_no_dialog",
};

let signedOut: () => void = () => {};

export function onSignedOut(handler: () => void): void {
  signedOut = handler;
}

export async function api<T>(method: "GET" | "POST" | "PUT" | "DELETE", path: string, body?: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      credentials: "same-origin",
      // A form (files) sets its own type, with the boundary between its parts.
      headers: body === undefined || body instanceof FormData ? { "X-Muxview": "1" } : { "X-Muxview": "1", "Content-Type": "application/json" },
      body: body === undefined ? undefined : body instanceof FormData ? body : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(t("agent_web_server_unreachable"), 0);
  }
  const text = await response.text();
  let data: any = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = null;
  }
  if (!response.ok) {
    if (response.status === 401 && data?.code === "signed_out") signedOut();
    const code: string | undefined = data?.code ?? undefined;
    // What the page can word itself, in its language; the rest as the server put it.
    const words = code && codeWords[code] ? t(codeWords[code]) : data?.error ?? t("agent_web_server_answered", response.status);
    throw new ApiError(words, response.status, code);
  }
  return data as T;
}

export const path = (...parts: string[]): string => "/api/" + parts.map(encodeURIComponent).join("/");

export interface Host { id: string; name: string; herdr: boolean }
export interface Home { kind: string; name: string; path: string; installed: boolean }
export interface LiveAgent { id: string; kind: string | null; status: string; sessionId: string | null; cwd: string | null; title: string | null }
export interface HostAgents { host: Host; homes: Home[]; herdr: string; agents: LiveAgent[] }
/** [live] is the state of the agent running it, if one does; [background], how much that agent, at rest, still runs in the background. */
export interface Session { id: string; title: string | null; cwd: string | null; project: string | null; mtime: number; size: number; details: boolean; live: string | null; background?: number | null }

/** A running agent whose log the list doesn't hold, by the id its conversation opens with. */
export interface OtherAgent { id: string; title: string | null; folder: string | null; live: string | null; background?: number | null }

/** Who is working or waiting, as a session list looks at it again every few seconds. */
export interface ListLive {
  herdr: string;
  others: OtherAgent[];
  /** By session id, the sessions a running agent runs. */
  sessions?: Record<string, { live: string | null; background?: number | null }>;
}

export type Run = { text: string; s?: boolean; e?: boolean; c?: boolean; x?: boolean; href?: string };
export type Block =
  | { b: "h"; level: number; runs: Run[] }
  | { b: "p"; runs: Run[] }
  | { b: "li"; depth: number; marker?: string; checked?: boolean; runs: Run[] }
  | { b: "code"; lang: string | null; text: string }
  | { b: "quote"; runs: Run[] }
  | { b: "hr" }
  | { b: "table"; header: Run[][]; rows: Run[][][] };

export type Step =
  | { t: "call"; name: string; text: string }
  | { t: "result"; text: string; failed?: boolean };

export type Item =
  | { t: "user"; text: string; mark?: string }
  | { t: "assistant"; text: string; blocks: Block[]; at?: number; model?: string }
  | { t: "thinking"; text: string }
  | { t: "note"; text: string; mark?: string }
  | { t: "turn"; text: string; at?: number }
  | { t: "compacted"; text: string; automatic: boolean }
  | { t: "tools"; summary: string; failed: number; steps: Step[] };

/** A message typed on the page that the agent's log does not show yet. */
export interface OutboxEntry { id: number; nonce: string | null; text: string; state: "waiting" | "sending" | "sent" | "queued" }

/** What the session runs, by its log and its screen. */
export interface Runs {
  mode: string | null;
  /** As the agent names it: "Opus 5.5", "GPT-6-Luna". */
  model: string | null;
  /** The model as Claude Code's menu lists it (`opus`). */
  alias: string | null;
  effort: string | null;
  /** Codex is in Plan mode. */
  plan: boolean;
  /** Claude Code's Ultracode is on, whatever the effort; a server of the version before doesn't say. */
  ultracode?: boolean;
  /** Grok Build and the Antigravity CLI: the file each switch makes the agent save in. */
  saves?: { modes: Record<string, string | null>; picker: string | null };
}

export interface Head {
  title: string | null;
  /** Messages the agent holds in its queue that were not typed on this page. */
  queued: string[];
  earlier: boolean;
  /** When the log was last written, in seconds. */
  mtime?: number | null;
  outbox?: OutboxEntry[];
  /** Counts the changes to the outbox; a send's reply names the first that holds its message. */
  rev?: number;
}

export interface TranscriptEvent { from: number; total: number; reset: boolean; head: Head; items: Item[] }

/** One row of Claude Code's dialog: picked by its place in the list, which the server turns into its keys. */
export interface DialogChoice {
  /** The digit that picks it; null for a row the arrows reach (a multi-select question's "Next"). */
  key: string | null;
  label: string;
  note: string | null;
  /** The key its line names last, "shift+tab" for "(shift+tab)". */
  hint: string | null;
  detail: string | null;
  /** The terminal's marker is on it: Enter picks it. */
  marked: boolean;
  /** A multi-select box, ticked or not; null without one. */
  checked: boolean | null;
  /** A rule sets it apart from the rows above ("Chat about this"). */
  setApart: boolean;
  position: number;
}

export type DialogPart =
  | { type: "tabs"; text: string }
  | { type: "title"; text: string; note: string | null }
  | { type: "text"; text: string }
  | { type: "code"; lines: { change: "plain" | "added" | "removed"; text: string }[] }
  | { type: "question"; text: string };

/** Claude Code's dialog sorted for a native card, as the apps draw it; every line of the terminal's is in one part. */
export interface DialogLayout {
  parts: DialogPart[];
  choices: DialogChoice[];
  footer: string | null;
}

export interface Live {
  herdr: "running" | "stopped" | "missing" | "unreachable" | "off";
  error?: string;
  agent?: string;
  status?: string;
  /**
   * What the agent waits at, with the keys that answer it. Claude Code's
   * side-question panel (`/btw`) comes as one too, with its answer for the
   * copy key, which the page handles itself.
   */
  dialog?: { text: string; keys: { label: string; key: string }[]; answer?: string; layout?: DialogLayout | null } | null;
  working?: Working | null;
  background?: Background | null;
  /** A terminal with no log, nor a session to look for: its screen, as the apps mirror it. */
  screen?: string | null;
  /** Herdr's hook would tie it to its log, and isn't installed (or is out of date). */
  offerHook?: boolean;
  /** Not running: this server closed its idle tab, and a message resumes it. */
  resumes?: boolean;
}

/**
 * What the agent still runs in the background. Claude Code: the agents, the
 * workflows and the count of shell commands its screen lists, with the log's
 * words for the commands. Codex: its count of background terminals, and the
 * commands a `/ps` sent from the page named (null when they no longer hold).
 */
export interface Background {
  shells: number;
  /** [stats] is how long it has run and at what cost ("33m 25s · ↓ 31.2k tokens"); a server of the version before sends only the time, as [elapsed]. */
  agents?: { name: string; activity: string | null; stats?: string | null; elapsed?: string | null }[];
  /** Agents Claude Code's list keeps out of sight ("↓ 5 more"). */
  moreAgents?: number;
  workflows?: Workflow[];
  titles?: string[];
  commands?: string[] | null;
}

/** Many agents run by one script, which Claude Code lists as one row. */
export interface Workflow {
  name: string;
  /** "failed" may still be under way: Claude Code marks one that failed or was stopped, and one with a failed agent, alike. */
  state: "running" | "completed" | "failed";
  /** How far its bar goes, 0 to 100. */
  percent: number;
  /** "8/9 · 49m06s · ↓ 2.2m tokens" */
  stats: string | null;
}

/** The line the agent draws over its box while it works, in parts so its time can count on. */
export interface Working {
  line: string;
  verb?: string;
  /** The time it showed when read, in seconds. */
  elapsed?: number | null;
  details?: string[];
  codex?: boolean;
  trailing?: string | null;
  notes: string[];
  progress: string[];
  /** Claude Code's steps under way over its working line, top first, each with the lines under it. */
  steps?: { title: string; under: string[] }[];
}
