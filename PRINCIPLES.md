# Principles

These rules decide what Muxview does when the code or an issue leaves the
question open. Changes to them are discussed before code that depends on
them.

## Read and parse what is there

- Muxview reads the agent's own files and what the multiplexer reports, and
  talks to the real CLIs running there, the same programs you use at the
  desk: no `claude -p`, no headless or relay mode, no wrapper.
- It is an add-on, not a place to move to. The agent lives in the
  multiplexer, so you can switch between the desk and Muxview at any moment,
  lose nothing by dropping it, and are never asked to move your sessions or
  tools into it.

## Nothing between you and the agent

- Your words reach the CLI unchanged. Muxview adds no system prompt, no
  appended instructions, no text around your message, and no hooks, MCP
  servers or settings that inject anything. The model is unpredictable
  enough; every added layer makes it harder to tell why it did what it did.
- Start flags are only the ones you picked, plus a session id flag where the
  CLI takes one.

## Everything the terminal shows

- Whatever the CLI displays at the desk, in its main or detailed view, shows
  in every client: thinking and reasoning summaries, and what never reaches
  the log, such as the working line read off the pane ("✽ Processing… (2m
  5s · ↓ 9.2k tokens)"). At most it is folded behind a tap, never cut, and
  what the CLI shows whole, such as a thought, is shown whole. Leaving
  something out needs a stated reason, such as the CLI hiding it or the log
  keeping it encrypted. A person once stopped an agent over a thought their
  phone hadn't shown.
- Whatever the CLI can do, the clients do too where they can, such as
  switching a running session's mode, model or effort, and what you do at
  the desk keeps working, such as typing `/new`, instead of becoming a
  button. When the CLI's way also writes a file (Claude Code's `/model`
  saves to `settings.json`), the client says so as "Your files" asks, rather
  than leaving the feature out.

## Sessions and tabs

- Every device uses the same multiplexer session (Herdr's default), so the
  desk and every client see the same agents. A bridge may use a named
  session of its own (the Feishu bridge's is `flow` by default).
- Tabs Muxview opened close by themselves once the agent has sat idle past
  its prompt cache; that is tidying, not a change to your host. Muxview
  closes no other tab, except a desk tab that a bridge's owner hands to the
  bridge.

## Bridges

- A bridge to a chat app follows all of these principles. It acts only for
  its owner, whose identity comes from its configuration, never from a
  message.
- It reaches the agent only through the multiplexer's CLI. It never runs the
  agent itself, never answers a dialog on its own, never posts as the
  person, and writes only its own configuration and state.
- A message the person quotes, or a discussion they bring the bridge into,
  goes along with their words, marked with who wrote it: they chose it, as
  they chose their words.
- Its own words are only answers to its commands, the folder a new session
  starts in, and a note that a message did not reach the agent. An early
  version posted "Starting Claude Code…" and "Typed in the terminal:";
  every such line is noise in the conversation.

## Your files

- Muxview defaults to read-only. What you do on purpose is your own change:
  sending a message, answering a question, starting or continuing a session,
  saving or deleting in settings. Any other change to your files (a hook, a
  config change, a script, a log written by a second process) is a last
  resort, for when no read-only way works, such as reading the terminal
  screen, even if that shows less; Muxview then asks first, at the moment
  the feature needs it. Today the one such change is Herdr's integration
  hook, for a session Herdr can't tie to its log; it prints nothing and only
  reports the session id to Herdr.
- When Muxview asks, it says plainly that your files will change, and names
  the host, the command, every file and folder, and how to undo it. No
  standing card nudges you to allow a change.
- Only an irreversible delete asks; one that can be undone offers Undo
  instead.

## Interface

- Every tap shows feedback at once. A tap that goes over the network shows a
  spinner straight away, never blocks other taps, and ends with a reason.
- A feature that is hard to find gets a hint, not a new permanent entry
  point.
- Bars and composers float over the content, which runs under them and
  under the system bars, blurred and faded, never behind a block of solid
  colour.
- A bar that gets out of the way moves exactly as far as the content
  scrolls, with the platform's own behaviour (on Android, Material's
  `enterAlwaysScrollBehavior`). A hand-tuned bar once moved faster than the
  list.
- Floating controls sit one safe area from the screen's edge, with no margin
  added to it; only an edge without a safe area, such as the keyboard's,
  gets an extra gap. Removing the extra gaps once took the one above the
  keyboard with them.

## Third-party content

- No logos or other assets of third-party products are fetched from the web
  or included as image files. An agent's mark is redrawn from the characters
  its CLI prints in the terminal, in the same colours, and follows the CLI
  when that changes.
