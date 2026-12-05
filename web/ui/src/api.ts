// Calls to the Muxview server. Every call sends the header a page on another
// site cannot send; a call that finds the person signed out shows sign-in.

export class ApiError extends Error {
  constructor(message: string, readonly status: number, readonly code?: string) {
    super(message);
  }
}

let signedOut: () => void = () => {};

export function onSignedOut(handler: () => void): void {
  signedOut = handler;
}

export async function api<T>(method: "GET" | "POST", path: string, body?: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      credentials: "same-origin",
      headers: body === undefined ? { "X-Muxview": "1" } : { "X-Muxview": "1", "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError("Couldn't reach the Muxview server", 0);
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
    throw new ApiError(data?.error ?? `The server answered ${response.status}`, response.status, data?.code ?? undefined);
  }
  return data as T;
}

export const path = (...parts: string[]): string => "/api/" + parts.map(encodeURIComponent).join("/");

export interface Host { id: string; name: string; herdr: boolean }
export interface Home { kind: string; name: string; path: string; installed: boolean }
export interface LiveAgent { id: string; kind: string | null; status: string; sessionId: string | null; cwd: string | null; title: string | null }
export interface HostAgents { host: Host; homes: Home[]; herdr: string; agents: LiveAgent[] }
export interface Session { id: string; title: string | null; cwd: string | null; mtime: number; size: number; details: boolean; live: string | null }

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

export interface Head {
  title: string | null;
  run: { model: string | null; effort: string | null; mode: string | null; label: string | null } | null;
  queued: string[];
  earlier: boolean;
}

export interface TranscriptEvent { from: number; total: number; reset: boolean; head: Head; items: Item[] }

export interface Live {
  herdr: "running" | "stopped" | "missing" | "unreachable" | "off";
  error?: string;
  agent?: string;
  status?: string;
  dialog?: { text: string; keys: { label: string; key: string }[] } | null;
  working?: { line: string; notes: string[]; progress: string[] } | null;
}
