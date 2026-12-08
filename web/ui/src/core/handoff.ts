// The message a new session was started for: the conversation sends it once
// the agent is at its prompt, as the apps do.

interface FirstMessage { target: string; text: string }

let pending: FirstMessage | null = null;

export function handOver(target: string, text: string): void {
  pending = text.trim() ? { target, text } : null;
}

/** The message for the conversation at [target], once. */
export function takeFirst(target: string): string | null {
  if (pending?.target !== target) return null;
  const text = pending.text;
  pending = null;
  return text;
}
