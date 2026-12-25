# Feishu bridge

Claude Code sessions in Herdr, driven from Feishu (Lark) topics. It runs on
the host where Herdr runs. It is not part of the iOS or Android apps, but it
follows their rules: it reads the agent's own log, and the person's words
reach the real CLI unchanged.

- The bot can be a plain member of any number of groups. It acts only on the
  owner's messages and card clicks (`owner_open_id` in the config); everyone
  else's do nothing. It reads other people's messages only as context the
  owner brings in: a message the owner quotes, or the discussion in a topic
  where the owner @-mentions the bot (see Use).
- Every @-mention of the bot opens a topic, and every topic is a Claude Code
  session of its own, started in a tab of the Herdr session `flow`. Its
  `.jsonl` log is what the topic shows, including what was typed at the
  desk or on the phone.
- An idle tab closes as it does on the phone, but not while a workflow, an
  agent or a shell command runs in the background, or while a scheduled task
  is waiting to run. Once the tab has closed, a message in the topic opens a
  new one and resumes the same session.
- Only a message that starts with `//` is for the bridge (`//stop`,
  `//help`). Everything else goes to Herdr as typed, so `/model`, `/new` and
  `/stop` do what they do at the desk. If the config sets `model`,
  `effort` or `ultracode`, changing that one with `/model` or `/effort` in
  a topic lasts until its tab closes; the session resumes with the config's
  value. Without `ultracode` in the config, Ultracode turned on in a topic
  ends with the tab too, as Claude Code does not save it.

## Use

```bash
../target/release/feishu-bridge run   # logs to stderr; RUST_LOG=debug for more
```

- `@bot <what to do>` in a group opens a topic and starts its session with
  those words. `@bot` alone, or `@bot //dir …`, opens the topic too; the
  session then starts with the next message written in it. Another `@bot`
  in the group is another topic and another session.
- Sessions start in the group's folder: the one `//dir` picked there, or
  `default_dir` from the config. With neither, the bot asks in the topic
  and starts once you answer `//dir /path`.
- If Claude Code does not start, the topic stays: send the message again
  in it to retry.
- In the topic, anything you write goes to Claude Code as typed, `/`
  commands included. An "on it" mark under your message says it was heard,
  and goes once its answer shows in the topic; there is no "done" mark,
  because the answer says that itself. A cross with a reply marks a message
  that did not arrive.
- A message that quotes another (Feishu's reply) takes the quoted words
  along, with the sender's name, as a Markdown quote above yours. That works in a topic, and in the
  group with an @ to the bot, which opens a topic. A quoted turn card goes
  as that turn's answers. A quote with no words of yours goes with your
  next message in the topic. A quote the bridge can't read (recalled, an
  image, a card it has no copy of) stops the message, and the reply says
  why. A `/` command can't take a quote, since Claude Code reads it only at
  the start of a message.
- `@bot` inside a topic someone else opened makes that topic the session,
  answered there. The first `@bot` brings the discussion so far, everyone's
  messages with their names. After that only your `@bot` messages there go
  to Claude Code, each with what was said since the last one, so you can
  go on talking with the people there. An image in the discussion shows as
  `[image]`.
- The topic is the conversation and nothing else: the session's log the
  way Claude Code's terminal shows it. That means answers, thinking, each
  run of tool calls folded with its full output (an edit as its diff), the
  notes the terminal prints (files read in, hooks, background tasks,
  messages from other sessions), the "✻ Cogitated for 1m 2s · done
  6:05 PM" line after each turn, and what was typed at the desk, quoted.
  The bridge says nothing of its own beyond answering `//` commands and
  saying why a message did not arrive. The reading is the apps' shared one
  (`spec/transcripts`); when it changes, topics already shown are
  not posted again.
- When the bridge starts again, a topic whose session went on while it
  was off (at the desk, or after a `/clear` there) shows only where the
  session stands: the last message and its turn, live if it is still
  under way. The turns in between are not posted; Claude Code keeps them
  in the session. If its log has been still for an hour and no turn is
  under way, not even the last turn is posted: a message in the topic
  picks the session up when it matters. A turn whose card was changing
  when the bridge stopped still ends in that card.
- Each turn is one card, however long, that changes in place while it
  runs: its entries so far, the step under way, and the line Claude Code
  keeps over its input box ("✽ Processing… (2m 5s · ↓ 9.2k tokens)"). The
  last two are read off the screen. Claude Code writes some calls to its
  log only when they end (2.1.333 did so for all, 2.1.334 logs some as
  they start), so while such a call runs the screen alone has it
  ("● Downloading four screenshots · 6s", "⎿ $ curl …"); the grey dot
  Claude Code draws before it tells it from what has ended. Calls made
  together run side by side, each step behind its own dot (a page being
  fetched beside a shell command), and the card shows each of them. A
  call that has ended stays the step, as the terminal keeps it, until
  words or another step follow. When
  the turn ends, the same card holds the finished turn. Its words show
  whole. Each run of tools is one line ("Read 3 files, ran 2 shell
  commands ›"). A call the terminal draws on a line of its own stays on
  its own, even when made together with others: a skill, a page read
  by Claude Code's web-fetch agent ("● Fetch(https://…) ⎿ Received
  5.5KB ›"), or a workflow ("● Workflow(Draft the release notes) ⎿ Running
  in background ›"), whose script opens under it when tapped. The turn's
  calls and their output are not in the card: a tap on
  the line opens that run, and only that one, under its line, as ctrl+o
  shows it at the desk, and a tap on the open line ("∨") folds it again,
  leaving the card as it was. Long output pages under the line (Previous,
  Next, Fold). One run is open at a time, so opening another folds the
  first. When the turn's words leave no room in the card, the run opens on
  its own between "⋯" marks, and folding it brings the turn back. A run
  opened under its line while the turn is still going folds itself once
  the turn's words fill the card, so the turn stays in view. So a
  card's 30 KB goes to the turn's words, and far fewer turns need their
  middle folded. A dialog the turn stops at shows at the foot of the card,
  with its buttons, and so does "Switch model?", which Claude Code may ask
  in the middle of a turn when someone picks another model.
- A turn that leaves a workflow or an agent running in the background is
  not over. Its card shows Claude Code's waiting line ("✻ Waiting for 1
  dynamic workflow to finish"), lists the rows Claude Code draws under its
  input box ("◯ release-notes ▰▰▰▰▰▱▱▱▱▱ 4/8 · 36s · ↓ 4.0k tokens"), and
  goes on with the turn Claude Code starts by itself once the work reports
  back.
- A dialog (a permission, a question, trusting a new folder) comes as a
  card with a button per choice. A button only presses its key if the same
  dialog is still on screen. Once the dialog is answered or gone, the card
  keeps the words and loses the buttons.
- `/btw` (a side question, typed in the topic or at the desk) comes as a
  card of its own, read off the screen: Claude Code keeps none of it in
  its log. The card follows Claude Code's panel in the terminal as the
  answer comes, with a button for each thing the panel's footer offers
  (scroll, browse, fork, clear, Esc). Once Esc closes the panel, the card
  keeps the words and loses the buttons.
- A message in the topic first closes what is open over the input box, a
  `/btw` panel or a menu left open at the desk (`/model`, `/workflows`,
  `/config`), as that would otherwise take what is typed. Where the terminal
  shows one of the session's subagents, the bridge goes back to the session
  itself before it sends a message or `//stop`, which would otherwise reach
  the subagent. If it can't, it sends nothing and says so in the topic.
- `//stop` sends Esc and `//help` lists the commands. `//dir` sets the
  folder for new topics in the group, and for this topic while its session
  has not started; a started session stays in its folder, because Claude
  Code resumes a session only from there.
- `//resume` in a new topic lists the folder's earlier sessions to pick
  from; `//resume <id>` (or enough of the id) takes one directly. The topic
  then carries that session on. Its conversation so far comes as one card:
  the first exchange and the last, with a fold between them that opens one
  exchange at a time in place (◀ ▶ step through exchanges, "Next page"
  through one exchange's pages). A run of tools is one line there too,
  and it opens under its line and folds again the same way. A session
  another topic has moves
  to the new one, and the old topic is left alone from then on: nothing is
  posted in it, its cards stay as they are, their buttons do nothing, and
  messages and @-mentions there are not answered. A session running in a
  desk tab is carried on in that tab. Herdr learns a desk tab's session from Claude
  Code only through its Herdr hook, so without the hook the bridge finds the
  tab itself, reading only: Claude Code's own record of its running
  processes (`~/.claude/sessions`) names the process with the session
  open, that process's environment names the pane Herdr started it in
  (`HERDR_PANE_ID`), and `herdr pane process-info` must then say the
  process is the one in front in that pane. A session open in a Claude
  Code the bridge can't reach that way (one outside Herdr, or suspended
  in its pane) is refused, and the bridge never starts a second one on
  the same log.
- `/clear` (or `/new`, `/reset`), typed in the topic or at the desk in its
  tab, carries the topic on into the session it begins: the topic shows
  that session from its start, and your next message goes to it. Turn
  cards and the earlier-conversation card from before keep showing the
  session they showed, and their buttons and quotes of them still work.
  Herdr hears of the new session from Claude Code only through its Herdr
  hook, so the bridge follows the logs as the apps do: the new log names
  the session it was cleared from, and the bridge tells Herdr. Without the
  hook, a `/clear` at the desk can take about 20 seconds to show, since
  the bridge looks for such moves at most that often; it looks every 2
  seconds while a `/clear`, `/new`, `/reset`, `/resume` or `/continue`
  sent from a topic waits to show in the log. A tab that left the topic's
  session some other way, such as with `/resume` in the topic or at the
  desk, is no longer the topic's (Claude Code ends the log it left): a
  message in the topic resumes the topic's session in a new tab rather
  than typing into that one. `//resume` in a new topic is how a topic
  takes up another session.

Not here yet: a folder picker card (the bot asks for `//dir` instead) and a
systemd unit for the bridge itself.

## Build

The toolchain is pinned in `../rust-toolchain.toml`. With mise:
`mise install rust@1.100.0`. If mise's `cargo` shim says no version is set,
put `mise x rust@1.100.0 --` in front of each command below.

```bash
cargo test
cargo clippy --all-targets
cargo build --release      # ../target/release/feishu-bridge
```

## Feishu app

No console work is needed. `feishu-bridge setup` uses Feishu's own
scan-to-create flow, the one `lark-cli config init --new` and the official
SDKs use:

```bash
../target/release/feishu-bridge setup
```

1. It prints a QR code. Scan it with Feishu and confirm.
2. Feishu creates a PersonalAgent (bot) app that asks for what the bridge
   uses:
   - scopes: `im:message.group_at_msg:readonly`, `im:message:send_as_bot`,
     `im:message.reactions:write_only`, `im:message.group_msg`,
     `cardkit:card:write`, `im:chat.members:read`;
   - the event `im.message.receive_v1`;
   - the callback `card.action.trigger`.
3. Setup writes `~/.config/xfiles-feishu-bridge/config.toml` with mode 600.
   The person who scanned becomes `owner_open_id`, taken from Feishu's
   sign-in and never from a message.

Setup never overwrites an existing config. If the app was made before the
bridge needed something, `feishu-bridge grant` shows a QR code that adds
what is missing and leaves the rest alone. Feishu may want the change
published or approved first.

`cardkit:card:write` lets a turn's card be a card entity (CardKit): it
streams while the turn runs and takes as many changes as a turn needs, where
an edited message reportedly stops taking them after a few dozen. Without it
the bridge sends the card as a message and edits it, leaving out the rows
that show what runs in the background, which count up for as long as the work
runs.

`im:chat.members:read` gives the names of a group's people, so a quoted
message or a topic's discussion reaches Claude Code saying who wrote each
part. Without it they read "Member 1", "Member 2"; an app made without it
gets it with `feishu-bridge grant`.

`im:message.group_msg` is needed because a reply inside a topic carries no
@-mention. With only the @ scope, Feishu pushes the first message and none
of the replies. With it, every group message reaches the bot, and everyone
else's messages do nothing unless the owner brings them in, as above.

To set an app up by hand instead:
1. Create a custom app (企业自建应用) with the Bot capability.
2. Grant the scopes above.
3. Under Events & Callbacks (事件与回调), choose the long connection
   (使用长连接) and add the event and the callback.
4. Publish the app.
5. Write `~/.config/xfiles-feishu-bridge/config.toml` yourself (see below).

## Config

```toml
app_id = "cli_..."
app_secret = "..."
owner_open_id = "ou_..."
domain = "https://open.feishu.cn"   # https://open.larksuite.com for Lark
# herdr_session = "flow"
# default_dir = "~/src/project"     # where sessions start until a group picks one with //dir
# model = "opus"                    # opus, sonnet, haiku, fable or opusplan
# effort = "xhigh"                  # low, medium, high, xhigh or max
# ultracode = true                  # true or false
```

The file must be readable only by you (`chmod 600`), or the bridge refuses
it. `default_dir` must name an existing folder, or the bridge refuses to
start. `model`, `effort` and `ultracode` go to Claude Code each time the
bridge starts or resumes a session (`claude --model opus --effort xhigh
--settings '{"ultracode":true}'`), so a new model's own default never takes
over and Ultracode stays on; without them, Claude Code's settings decide. A
value not listed above makes the bridge refuse to start. `ultracode = false`
is the same as leaving the line out. Where Claude Code has no Ultracode (with
an older model such as Haiku 4.5, or with dynamic workflows turned off),
sessions start without it, whatever the config says. `run`
refuses to start without `owner_open_id`; with it empty,
`feishu-bridge spike` logs each sender's `open_id` and does nothing else,
which is one way to find yours.

Only one bridge runs per app. Feishu is taken to hand each push to only one
of an app's connections (not verified), so a second copy could take some of
the messages. A lock in `~/.local/state/xfiles-feishu-bridge/` stops a
second copy from starting.

## Checking a new app

`feishu-bridge spike` connects to Feishu and answers the owner without
touching Herdr or any agent. Use it to check that a new app gets what the
bridge relies on:

1. @-mention the bot with a line of text. Expect a thumbs-up reaction and a
   card in a new topic.
2. In that topic, reply without @. Expect `owner message …` in the log.
3. Press the card's button. Expect a toast and `card click from …`.
4. Have someone else @-mention the bot and press the button. Expect
   `dropped a message from …`, and an "Only the bridge's owner can use this"
   toast.
5. Send `//help` and `/model` in the topic. The first is answered by the
   bridge, and the second is reported as going to the agent.
