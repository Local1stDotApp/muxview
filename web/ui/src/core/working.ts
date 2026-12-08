// The line an agent draws over its box while it works, as its terminal
// shows it: its own spinner, its verb, and a time that counts on between
// the server's looks.

import type { Working } from "./api";

/** The agent's own spinner, as its terminal draws it, and the time between frames. */
const claudeFrames = ["·", "✢", "✳︎", "✶", "✻", "✽"];
export const spinners: Record<string, { frames: string[]; ms: number }> = {
  claude: { frames: [...claudeFrames, ...[...claudeFrames].reverse()], ms: 120 },
  codex: { frames: ["•", "◦"], ms: 600 },
  grok: { frames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"], ms: 80 },
  agy: { frames: ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"], ms: 80 },
};

/** The marks a working line read off the screen starts with; the page draws its own, moving. */
export function withoutMark(verb: string): string {
  return verb.replace(/^[·✢*✳✶✻✽•◦∗⠀-⣿︎️\s]+/u, "");
}

/** Claude Code's way of writing a time: "42s", "3m 5s", "1h 2m 3s". */
export function claudeDuration(seconds: number): string {
  const ms = seconds * 1000;
  if (ms < 60_000) return ms <= 0 ? "0s" : `${Math.floor(ms / 1000)}s`;
  let days = Math.floor(ms / 86_400_000);
  let hours = Math.floor((ms % 86_400_000) / 3_600_000);
  let minutes = Math.floor((ms % 3_600_000) / 60_000);
  let secs = Math.round((ms % 60_000) / 1000);
  if (secs === 60) { secs = 0; minutes++; }
  if (minutes === 60) { minutes = 0; hours++; }
  if (hours === 24) { hours = 0; days++; }
  if (days > 0) return `${days}d ${hours}h ${minutes}m`;
  if (hours > 0) return `${hours}h ${minutes}m ${secs}s`;
  return `${minutes}m ${secs}s`;
}

/** Codex's: "42s", "1m 05s", "1h 02m 03s". */
export function codexDuration(seconds: number): string {
  const pad = (n: number): string => String(n).padStart(2, "0");
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${pad(seconds % 60)}s`;
  return `${Math.floor(seconds / 3600)}h ${pad(Math.floor((seconds % 3600) / 60))}m ${pad(seconds % 60)}s`;
}

/** The working line as the terminal shows it, [later] seconds after it was read. */
export function workingText(working: Working, later: number): string {
  const verb = withoutMark(working.verb ?? working.line);
  if (working.verb === undefined) return verb;
  const parts: string[] = [];
  if (working.elapsed != null) {
    const shown = working.elapsed + Math.max(0, later);
    parts.push(working.codex ? codexDuration(shown) : claudeDuration(shown));
  }
  parts.push(...(working.details ?? []));
  const tail = parts.length === 0
    ? working.trailing ?? null
    : `(${parts.join(working.codex ? " • " : " · ")})` + (working.trailing ? ` · ${working.trailing}` : "");
  return tail ? `${verb} ${tail}` : verb;
}
