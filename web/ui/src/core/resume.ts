// Going back to an earlier session with the agent's own `/resume`: what a
// message asks for, as the core's AgentResume reads it (core/src/agent_resume.rs).
// Its picker is drawn over its box and never reaches the log, so the page
// shows a list of its own instead of sending the command.

const commands: Record<string, string[]> = { claude: ["/resume", "/continue"], codex: ["/resume"], grok: ["/resume"], agy: ["/resume"] };

/** The session it names by its whole id, in lower case, else the words to look for among the sessions. */
export interface ResumeAsked {
  session: string | null;
  words: string;
}

/** What [text] asks for, where it is [kind]'s command: its first word, on a message of one line. Null for any other message. */
export function resumeAsked(text: string, kind: string): ResumeAsked | null {
  const [, command, rest] = /^([^ \t\r\n]*)([^\r\n]*)$/.exec(text.trim()) ?? [];
  if (!command || !commands[kind]?.includes(command)) return null;
  const words = rest.trim();
  return /^[0-9a-f-]{36}$/i.test(words) ? { session: words.toLowerCase(), words: "" } : { session: null, words };
}
