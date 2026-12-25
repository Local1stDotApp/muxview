# Feishu bridge: notes for changes

`README.md` is the bridge's specification: what it posts, when, and how each
card behaves. Keep it in step with the code. [PRINCIPLES.md](../PRINCIPLES.md)
applies in full.

- The bridge reaches Claude Code only through Herdr's CLI: `herdr agent
  start --kind claude` (with only `--session-id` or `--resume`, the
  config's `--model`, `--effort` and Ultracode (`--settings`), and the first
  message), `herdr agent prompt`, and `herdr agent send-keys` when the owner
  presses a dialog's button.
- The bot needs no group-owner rights and is bound to no group. Each group
  has a Herdr workspace of its own in the bridge's session. A tab opened at
  the desk in that session can be taken over by a group.
- There is no Continue button: a message in the topic resumes the session
  in a new tab.
- There is no command to close or unbind a topic: `//resume` in a new topic
  takes the session over, and the old topic goes silent rather than saying
  where the session went. A refused takeover leaves the session where it
  was.
- Buttons are the small kind, so the card's room goes to the turn.
- The card rules come from mistakes: early versions posted a turn as a run
  of messages, loaded every fold into the card and crowded out the turn's
  words, opened every fold on one tap, used large buttons, and added a
  "done" mark under each answered message.
- Accepted limits: a `//resume` card stops paging once Feishu's 14 days to
  change a card have passed, and since an unknown `//` word is answered
  rather than passed on, text that really starts with `//` can't reach the
  agent.
