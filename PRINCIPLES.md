# Principles

These rules decide what Muxview does when the code or an issue leaves the
question open. Changes to them are discussed before code that depends on
them.

## Read and parse what is there

- Muxview reads the agent's own files and what the multiplexer reports. It
  changes nothing on the host unless there is no other way, and then it asks
  first (see "Your files").
- It talks to the real CLIs running in the multiplexer, the same programs
  you use at the desk. No `claude -p`, no headless or relay mode, no wrapper.
- Muxview is an add-on, never a place to move to. You keep your own setup
  and may use Muxview or not, switching between the desk and Muxview at any
  moment. The agent lives in the multiplexer, so dropping Muxview changes
  nothing. Muxview never asks anyone to move their sessions or tools into it.

## Nothing between you and the agent

- Muxview never adds context to the agent: no system prompt, no appended
  instructions, no text around your message, and no hooks, MCP servers or
  settings that inject anything. Your words reach the CLI unchanged.
- Start flags are only the ones you picked, plus a session id flag where the
  CLI takes one, which only names the session.
- A hook that can't be avoided adds nothing to the conversation either.
- What you do on purpose is your own change and doesn't count: sending a
  message, answering a question, starting or continuing a session, saving a
  settings form, deleting from settings.
- Anything else that writes to the host (a hook, a config change, a script,
  a log written by a second process) is a last resort. Otherwise Muxview
  falls back to the read-only way, the terminal screen, even if it shows
  less.

## Everything the terminal shows

- Everything the CLI can display at the desk, in its main view or its
  detailed view, shows in every client. That includes what lives only on
  the screen and never reaches the log, such as the working line
  ("✽ Processing… (2m 5s · ↓ 9.2k tokens)"), which is read off the pane.
- Nothing is cut without a way to open the rest; at most it is folded behind
  a tap. What the CLI shows whole is shown whole. Leaving something out
  needs a stated reason, such as the CLI itself hiding it or the log keeping
  it encrypted.
- Whatever the CLI can do, the clients do too wherever they can, such as
  switching the permission mode, effort or model inside a running session.
  When the CLI's own way also writes a file, the client says so (see "Your
  files") rather than leaving the feature out.
- The CLI's own habits keep working, such as `/new` in a running session,
  instead of being replaced by a button.

## Sessions and tabs

- Every device uses the same multiplexer session (Herdr's default session),
  so the desk and every client see the same agents. A bridge may use a named
  session of its own; the Feishu bridge's is `flow` unless configured.
- Tabs Muxview opened close by themselves once the agent has sat idle past
  its prompt cache. Muxview never closes a tab it did not open.

## Bridges

- A bridge to a chat app follows the same rules: it reads the agent's log,
  and the person's words reach the real CLI through the multiplexer
  unchanged. A message the person quotes, or a discussion they bring the
  bridge into, goes along with their words, marked with who wrote it: they
  chose it, as they chose their words.
- It acts only for its owner, whose identity comes from its configuration,
  never from a message.
- It adds words only to answer its own commands and to say that a message
  did not reach the agent. Everything else it posts is the conversation.

## Your files

- Muxview defaults to read-only. When it has to create or change something
  beyond the action you took, it asks first, at the moment the feature needs
  it. It never writes silently and never shows a standing card that nudges
  you to allow a change.
- The question says plainly that your files will change. It names the host,
  the command, every file and folder, and how to undo the change.
- A delete that can be undone doesn't ask and offers Undo. Only an
  irreversible delete asks.
- Tests never run commands that change settings (`/model`, `/effort`,
  `/config`, `herdr integration install`) against a real `~/.claude` or
  `~/.codex`. Use the fixture, or back the files up, diff them and restore
  them.

## Interface

- Every tap shows feedback at once. A tap that goes over the network shows a
  spinner straight away, never blocks other taps, and ends with a reason.
- A feature that is hard to find gets a hint, not a new permanent entry
  point.
- Bars and composers float over the content instead of taking fixed rows.
  Content runs under them and under the system bars, blurred and faded,
  never behind a block of solid colour. A bar that gets out of the way moves
  with the content, never ahead of it.

## Third-party content

- No logos or other assets of third-party products are fetched from the web
  or included as image files. An agent's mark is redrawn from the characters
  its CLI prints in the terminal, and follows the CLI when that changes.
