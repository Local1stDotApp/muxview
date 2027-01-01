# Muxview web

The coding agents on your hosts, in a browser. A small server reaches your
hosts over SSH and serves one page that follows a session as it happens,
the way XFiles' phone apps do: the agent's log as a conversation, and what
its terminal shows live.

It runs in a Docker container (or as one Rust program) and installs nothing
on the hosts. The agents keep running in Herdr or herdr-core, as the same
CLIs you use at your desk.

## What it does

- Lists your hosts, the agents found on each (Claude Code, Codex, Grok Build,
  the Antigravity CLI), and each agent's sessions as the apps lay them out.
  Sessions an agent is running come first, under Now, each marked working,
  waiting for you, finished or ready; an agent at rest also shows a count of
  the work it still runs in the background. A running agent whose session
  isn't in the list yet shows there too. The rest follow by day, 50 at a
  time as you scroll. While the list is open, the page checks who is working
  or waiting every 3 seconds. A Codex session waiting at one of its pickers
  shows as waiting for you, even though Herdr reports it as idle.
- Groups an agent's sessions by the folder they ran in, on the Projects tab
  next to Sessions and Setup, as the apps do. The folder with the newest
  session comes first, and each shows how many sessions ran there. Opening
  one lists its sessions and offers New session in that folder.
- Shows a session as a conversation. A run of tool calls is one line, worded
  as Claude Code folds it; a click opens it, with every call and its output
  whole (a long output opens to its full length). Thinking shows in full.
- Follows the session live through the multiplexer: new entries as the agent
  writes them, the working line off its screen
  ("✻ Cooking… (3s · ↓ 120 tokens · esc to interrupt)"), messages it has
  queued, and the model, effort and mode. Above the working line, the page
  shows the steps Claude Code has under way as its terminal draws them,
  each until its result is in the log (not under herdr-core, which reports
  the screen without the colours that mark them). Clicking a running
  session's title opens a panel with what the terminal shows around the
  agent's input box, such as Claude Code's status line and mode or Codex's
  footer, as in the apps, or with the terminal's last lines while a dialog
  or a menu is in the box's place. While the panel is open, the page
  refreshes it every 2 seconds, and says why if it can't read the terminal.
- Shows the terminal's screen in place of the conversation while the page
  can't tell which log a running session writes to, as the apps do; a
  Codex session started from the page, for one, shows its screen until its
  first message is logged. Messages you send while the screen shows appear
  there. When Herdr's integration hook for Claude Code or Codex isn't
  installed or is out of date, the page offers it on that screen (Show
  Whole Conversation…); once installed, it tells Herdr which log each
  session writes to when it starts or resumes. Nothing is installed until
  you have seen the host, the command, every file it changes and how to
  undo it, and picked Install. A Codex session started from the page isn't
  offered the hook in its first minute, while the page waits for its log to
  appear.
- Lists what the agent is still running in the background, under the
  conversation, as the apps do: the agents, dynamic workflows and count of
  shell commands Claude Code shows under its footer, with each command's
  description from its log, and Codex's background terminals (only a count
  until you send `/ps` from the page to name them). An agent shows what it
  is doing, its time and its tokens. A workflow shows a progress bar, how
  many of its agents are done, its time and its tokens; the bar turns green
  with a check mark once it has finished, or red with an exclamation mark if
  it failed, was stopped, or something in it failed.
- Shows what Codex's own slash commands print when you send one from the
  page, such as `/status` or `/ps`. Codex prints the output only on its
  screen and never writes it to its log, so the page reads it there and
  shows it under the command, as the apps do. It stays until you leave the
  conversation or reload the page.
- Shows Claude Code's side question panel (`/btw`) in place of the message
  box, as the apps do: your questions, Claude Code's answer and buttons for
  the keys the panel offers. Claude Code draws the panel only on its screen
  and never writes it to its log. The page's copy button puts the answer on
  the clipboard of the computer you're browsing on rather than the host's.
- Sends your words to the agent unchanged, answers a dialog with that
  dialog's own keys, stops a turn, and continues a session in a new Herdr
  tab. While the agent works and the message box is empty, Send becomes
  Stop, which presses the key the agent takes to stop a turn, as in the
  apps: Esc, or Ctrl+C for Grok Build, whose Esc never stops a turn. When
  you stop a turn before Claude Code answers and it puts your message back
  in its input box, the page puts the message back in its own box to edit
  and send again, and hides it from the conversation in the meantime, as
  Claude Code's screen does. A session whose Herdr tab the server closed
  after it sat idle keeps its message box rather than offering "Continue
  this session": a message sent there continues the session in a new tab
  with your saved start options, then goes to the agent once it is ready.
  A message appears at the end of the conversation as soon as you send it,
  marked "Sending…", "Sent" or "Queued" until the agent writes it into its
  log. The page stays at the end as new entries arrive, unless you scroll
  up to read; a button then takes you back. A long log is read from its
  end; when you scroll to the top of what has loaded, the page loads
  earlier entries by itself and keeps your place.
- Saves unsent text from a session's message box on the server, so it is
  still there after you leave the conversation, reload the page or open the
  session in another browser. Each browser keeps a copy too, which holds what
  you type while the server can't be reached. The server keeps the 40 most
  recent drafts.
- Adds images and other files to a message, as the apps do: choose them
  with the paperclip beside the message box (or under the message on the
  New session page), paste them into the box, or drop them on the page.
  Each file goes to the host's `/tmp` (the home folder on a host without
  one) as `xfiles-<token>-<name>`, readable only by the SSH login.
  Muxview doesn't delete it: a file in `/tmp` stays until the host clears
  `/tmp`, one in the home folder until you remove it. Each file's path goes
  into the message at the caret, so you see it before sending: `@/tmp/…`
  for Claude Code, which then reads the file, an image included; the plain
  path for the other agents. Up to 10 files at a time, 32 MB each. While
  they upload, Send (Start on the New session page) is off.
- Starts a new session in a new Herdr tab. Pick a folder the agent has
  worked in, the home folder, or any folder on the host via "Other
  folder…" (where you can also make a new folder), plus the permissions,
  model and effort options available for that agent. For Claude Code there
  is also Ultracode, which has it plan a dynamic workflow for each
  substantive task. The browser remembers your picks for each host and
  agent, and "Continue this session" uses them too. Any starting message is
  sent once the agent is at its prompt.
  Because Codex is not given a session id when it starts, the page follows
  the new terminal until Codex's log file appears, then switches to that
  session.
- Moves to the new conversation when you start one from the page in the
  same Herdr tab, as the apps do: Claude Code's `/new`, `/clear` or
  `/reset`, Grok Build's `/new`, the Antigravity CLI's `/new` or `/clear`,
  and Codex's `/new`, `/clear`, `/fork` or "Yes, clear context and
  implement" at the end of a plan. Codex writes no log for the new
  conversation until its first message, so the page follows the terminal
  until then. The previous conversation stays in the list. When you type
  `/new` or `/clear` in Claude Code at the desk and Herdr's integration hook
  isn't set up, the server finds the new conversation in the logs and tells
  Herdr, so the old one no longer shows as running.
- Lists the folder's other sessions when you send `/resume` (or Claude
  Code's `/continue`), the newest first, with a search box; words after the
  command search at once, and a whole session id goes straight there. The
  one you pick opens in the same Herdr tab, with the agent's own
  `/resume <id>`. The page opens it by itself instead when the agent is
  working or agents it started still are, or when that session already runs
  in another tab, so no turn is cut off.
- Switches a running session's permissions, model and effort from the More
  menu (⋯) with the agent's own keys and pickers, as you would at the desk:
  Shift+Tab, `/model` and `/effort` in Claude Code, Grok Build and the
  Antigravity CLI; `/permissions`, `/model` and Shift+Tab for Plan mode in
  Codex. Claude Code's Ultracode is a switch of its own under the effort
  levels. Claude Code takes these switches while it works too, but not while
  it is asking you something. The pickers of Codex, Grok Build and the
  Antigravity CLI show one step at a time, in the agent's own words. In
  Claude Code and Codex, the page keeps each switch to that session. Grok
  Build saves every switch to `~/.grok/config.toml`, and the Antigravity CLI
  saves the model and effort to `~/.gemini/antigravity-cli/settings.json`,
  so the page asks before the first such switch in a conversation and names
  the file. A question the agent asks during a switch, such as Claude Code's
  "Switch model?", shows with the agent's own answers. When Shift+Tab can't
  reach Bypass permissions in Claude Code, the page offers to restart Claude
  Code in that mode, and shows the host and the exact command first; for
  that, Claude Code must be at its prompt, with nothing running in the
  background. For a session that is not running, the same menu sets the
  options "Continue this session" uses.
- Keeps the sessions you open open, so you can move between a few without
  going back to the list. Each shows where you left it, with its unsent
  message. From the second one on, a phone shows dots under the title, one
  for each open session: a long one for the one on screen, blue for one that
  is working, orange for one waiting for you. Swipe sideways on the message
  box, while you aren't typing in it, to move to the one before or after. In
  a wide window (1024 px or more), they are tabs above the page. Tap the
  dots, or the grid button at the end of the tabs, to see them all; pick one
  to go to it, or close it. Closing a session only takes it off the page:
  the agent keeps running. Each browser tab keeps its own list, even when
  you reload it.
- Moves between open sessions from the keyboard. Hold Control on a Mac or Alt
  on other systems, and press 1 to 9 for a tab, `[` or `]` for the previous
  or next one, J for the next one waiting for you, `\` to see them all, or W
  to close the one on screen. Browsers keep ⌘1 and Ctrl+Tab for their own
  tabs.
- Searches an agent's sessions from the field above the list. Titles the
  page has already read match as you type; once you pause, the server
  searches the logs on the host in batches, newest first, and matching
  sessions appear with the words around the match as each batch finishes. As
  in the apps, a log hit counts only when the conversation shows the matched
  line. A result opens the session with Find already running on the same
  words.
- Finds words in a conversation, ignoring case: in the title, the messages,
  tool calls and their output, and the summaries of compacted parts. Open
  Find from the More menu or with ⌘F (Ctrl+F on other systems). Every match
  is tinted and the current one is marked; Return and the up-arrow button go
  to older matches, Shift+Return, the down-arrow button and ⌘G (Ctrl+G) to
  newer ones. A folded tool run, compacted summary or long output opens when
  it holds the current match. Since the page first reads only the end of a
  long log, Find reads further back to the newest earlier match when nothing
  read so far matches, or when you go up from the oldest match read.
- Shows each agent's Setup, as the apps do: its global instructions file,
  memory notes, rules, skills, subagents, commands and plugins, its model
  and permissions (approvals and sandbox for Codex), and its settings file.
  Picking a model, Codex's approvals or sandbox, or switching a Claude Code
  plugin on or off writes the agent's settings file at once. A form (a
  skill, subagent, command, note or rule, or Claude Code's permissions) and
  a whole file are written when you save them. For settings and forms, the
  server reads the file again before it writes and changes only what you
  changed; a whole file is written back whole, and not at all if it changed
  on the host after the page read it. Skills and subagents can be made and
  renamed, and skills, subagents, commands and rules deleted; a delete asks
  first, since there is no Recycle Bin here. Synced skills are read only.
  Grok Build and the Antigravity CLI have no settings forms: their settings
  file opens to edit as it is.
- Comes in the apps' 18 languages: it shows its words in the first of the
  browser's languages it has, and in English if none matches. Dates and
  times follow the browser's region for the page's language. Arabic reads
  right to left, while commands, code, terminal output and paths stay left
  to right.
- Closes the tabs it opened once their agents have sat idle past the prompt
  cache, looking every few minutes, as XFiles does while it is open. They
  are named the way XFiles names its tabs (`xf-…`), so each tidies up after
  the other. A session open on a page is left alone, and a tab it did not
  open is never closed.

Not here yet: following a Codex `/new` under herdr-core, and a terminal
view.

## Run it

### With the installer

On the computer where your agents run, macOS or Linux (it needs curl; on a
Debian or Ubuntu without it, `sudo apt install curl` first):

```bash
curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh
```

It runs the published image, `ghcr.io/local1stdotapp/muxview-web` (amd64
and arm64), with Docker, so nothing is built, and sets up this computer so
that you only sign in to the agents:

1. Docker: on Linux it offers to install it with Docker's own script
   (get.docker.com); on a Mac, install and start OrbStack or Docker Desktop
   first.
2. SSH: the server reaches this computer over SSH. If no SSH server
   answers, it opens Remote Login in System Settings on a Mac; on Linux it
   offers to start OpenSSH's server, now and at every boot, or to install
   it with apt-get or dnf.
3. Herdr and the agents, which run on this computer itself, as you, not in
   Docker: if no Herdr (or herdr-core, or Rex) is here, it offers to install
   Herdr, and if no coding agent is, it asks which to install: Claude Code,
   Codex, Grok Build or the Antigravity CLI. Each comes from its own
   installer, as its documentation gives it; Grok Build's and the
   Antigravity CLI's also add lines to your shell's startup files. If your
   terminal doesn't search `~/.local/bin`, where their commands go, it
   shows the two lines that add it to your PATH and asks first.
4. A key: it makes one for Muxview in `~/.muxview/config`, then asks before
   adding it to `~/.ssh/authorized_keys` with `restrict`, which allows
   commands and file transfers but no terminal and no forwarding.
5. It writes the hosts file for this computer, pinned to its host key, a
   sign-in token and `compose.yaml` to `~/.muxview`, starts the container,
   and checks that the server can sign in to this computer.
6. On a Mac where Herdr is installed but isn't running, it asks to start
   Herdr in your login session, now and at every login, with a LaunchAgent
   (`~/Library/LaunchAgents/app.local1st.muxview.herdr.plist`). Otherwise
   the page starts Herdr over SSH, and agents in a Herdr started that way
   can't reach the sign-ins kept in your keychain, such as Claude Code's.
7. It prints the address and the token. At the computer's own screen it
   also opens the page, and on a Mac puts the token on the clipboard.

Then sign in to each agent once, in a new terminal (`claude`, `codex`,
`grok`, `agy`). The page lists an agent once its folder is there; the
Antigravity CLI makes its folder on its first run. Without Herdr, the page
shows the agents' history only. The page is on this computer only; to open
it from your phone, see [Use it from elsewhere](#use-it-from-elsewhere).

Run the installer again to update to the newest image, or to apply changes
to the hosts file; it keeps the token, the ports and the hosts.
`--uninstall` removes what it set up: the container and its image, the
key's line in `authorized_keys`, the Mac's LaunchAgent, and its folders in
`~/.muxview`, with the hosts file and any keys you put in `config`. Docker,
the SSH server, Herdr, the agents and the lines in your shell's startup
files stay. Through a pipe, options go after `sh -s --` and variables
before `sh`:

```bash
curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh -s -- --uninstall
curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | MUXVIEW_PORT=9090 sh
```

| Option | |
| --- | --- |
| `--yes` | Answers yes to the installer's questions, and installs Claude Code if no agent is here (set `MUXVIEW_AGENTS` for others); `sudo` may still ask for your password. |
| `--uninstall` | Removes what the installer set up. |

| Variable | |
| --- | --- |
| `MUXVIEW_DIR` | Where its files go; `~/.muxview` if not set. Give it again on every run. |
| `MUXVIEW_PORT` | The port on this computer; 8080, or the next free one. Kept for later runs. |
| `MUXVIEW_SSH_PORT` | This computer's SSH port; 22 if not set. Kept for later runs. |
| `MUXVIEW_AGENTS` | Agents to install without asking, such as `claude,codex`: any of `claude`, `codex`, `grok` and `agy`, or `all`, or `none`. |

To reach more hosts, add them to `~/.muxview/config/muxview.json` (the
fields are below) and run the installer again. To change the token, delete
the `MUXVIEW_TOKEN` line from `~/.muxview/.env` and run the installer again.

### By hand

In a clone of this repository, in its `web/` folder:

1. Write the hosts file. Copy [`muxview.example.json`](muxview.example.json)
   to `config/muxview.json` beside `compose.yaml`, and put the SSH keys it
   names in `config/` too:

   | Field | |
   | --- | --- |
   | `id` | A short key for URLs: letters, digits, `-`, `_`. |
   | `name` | What the page calls the host. |
   | `address`, `port` | Where SSH listens (port 22 if left out). For the computer Docker runs on, `host.docker.internal`. |
   | `user` | The account the agents run as. |
   | `privateKey` | A key file as the server sees it (`/config/…` in the container), OpenSSH or PEM; `passphrase` if it has one. Or `password`. |
   | `hostKey` | The host key's `SHA256:…` fingerprint: the second field of what `ssh-keyscan -t ed25519 <address> \| ssh-keygen -lf -` prints (with `-p` for another port, and `127.0.0.1` for `host.docker.internal`). Without it, the first key seen is kept and a different one later is refused. |
   | `herdr` | `false` for a host without a multiplexer: history only. |

2. Start it. It downloads the published image;
   `docker compose up -d --build` builds it from this checkout instead.
   Compose reads the token from `.env` on every start.

   ```bash
   token=$(openssl rand -hex 16)
   (umask 077 && echo "MUXVIEW_TOKEN=$token" > .env)
   echo "$token"                               # sign in with this
   docker compose up -d
   ```

3. Open <http://127.0.0.1:8080> and sign in with the token.

Without Docker, with `127.0.0.1` as this computer's address in the hosts
file, and its key paths as this computer sees them:

```bash
(cd ui && npm ci && npm run build)            # Node 20.19+ or 22.12+
cargo build --release -p muxview-web          # Rust 1.100 (../rust-toolchain.toml)
MUXVIEW_BIND=127.0.0.1 MUXVIEW_CONFIG=config/muxview.json MUXVIEW_DATA=data ../target/release/muxview-web
```

| Variable | Default | |
| --- | --- | --- |
| `MUXVIEW_CONFIG` | `/config/muxview.json` | The hosts file. |
| `MUXVIEW_TOKEN` | a new one each start, printed | The sign-in token. |
| `MUXVIEW_BIND` | `0.0.0.0` | The address to listen on. |
| `MUXVIEW_PORT` | `8080` | |
| `MUXVIEW_DATA` | `/data` | Where host keys met for the first time (`known_hosts`), sign-ins (`sessions`) and unsent drafts (`drafts.json`) are kept. The server writes nowhere else. |

## Use it from elsewhere

The page listens on the computer it runs on only. To open it from your
phone, or away from home, put it on your tailnet with
[Tailscale](https://tailscale.com): only your own devices reach it, over
HTTPS, and nothing is opened to the internet.

1. Install [Tailscale](https://tailscale.com/download) on the computer
   Muxview runs on, and sign in.
2. Install the Tailscale app on your phone and sign in to the same account.
3. On the computer, serve the page to your tailnet (with the installer's
   port, if it picked another one):

   ```bash
   tailscale serve --bg 8080
   ```

   It prints the page's address, `https://<computer>.<tailnet>.ts.net`. If
   HTTPS isn't on for your tailnet yet, it first prints a link to turn it
   on. On a Mac, the Standalone Tailscale app installs the `tailscale`
   command from Settings → CLI integration; with the Mac App Store app,
   type `/Applications/Tailscale.app/Contents/MacOS/Tailscale` in its place
   ([Tailscale's CLI](https://tailscale.com/kb/1080/cli)).
4. Open that address on your phone and sign in with the same token.

The address keeps working after restarts; `tailscale serve --https=443 off`
stops it. Don't use `tailscale funnel`, which puts the page on the open
internet.

## Put it on your home screen

Muxview can sit on your phone's home screen and open in a window of its
own, without the browser's bars.

- **iPhone and iPad:** in Safari, open Share (if it isn't in the address
  bar, look under •••) and choose Add to Home Screen. If that isn't in the
  list, tap View More.
- **Android:** in Chrome's menu, tap Add to Home screen (or Install app)
  and confirm. A plain `http://` address works the same way.

It is the same page, not a copy of it: it needs the server just as the
browser does, and may ask for the token once more.

## Keep it private

The server holds SSH keys to your machines and types into agents that run
commands. Treat its address like an SSH port.

- `compose.yaml` listens on this machine only. To reach it from elsewhere,
  use a VPN (WireGuard, or Tailscale as
  [above](#use-it-from-elsewhere)) or a reverse proxy that ends TLS. Don't
  put it on the open internet as it is.
- One token signs in. Signing in gives a cookie that only this site sends
  (`HttpOnly`, `SameSite=Strict`, `Secure` over https, also behind a proxy
  that sends `X-Forwarded-Proto`). It lasts 30 days, across restarts too
  while the token stays the same: the data folder holds only a hash of it
  keyed with the token, never the cookie or the token. Signing out revokes
  it, and a new token signs everyone out. After ten wrong tokens in ten
  minutes from one address, that address waits ten minutes.
- Every change also needs the `X-Muxview: 1` header, which a page on another
  site cannot send. The page loads nothing from elsewhere.
- Scripts can use the token as a bearer:
  `curl -H "Authorization: Bearer $MUXVIEW_TOKEN" http://127.0.0.1:8080/api/hosts`.

On a host it runs what XFiles' apps run: it reads the agents' files, and
asks Herdr (`herdr agent …`) or herdr-core (`hc …`) about their terminals. It
changes nothing there beyond what you do on the page.

## Develop

```bash
(cd ui && npm ci && npm run build)            # the page: React, TypeScript, Vite
cargo test --workspace                        # the server and the agent core: Rust, hyper, russh
docker build -f Dockerfile -t muxview-web ..      # the image; its build context is the repository's root
```

The server is built on the agent core in [`../core`](../core), as the
Android and iOS clients are. To try it without an account, start the
[fixture host](../fixtures/agent-host) and point a hosts file at it:

```json
{"hosts": [{"id": "fixture", "name": "Fixture", "address": "127.0.0.1", "port": 2223, "user": "xfiles", "password": "xfiles"}]}
```

Run the server on the same machine for that (inside a container,
`127.0.0.1` is the container itself; use `host.docker.internal` where your
Docker offers it).

The page talks to the server over a small JSON API and one event stream per
open session. It changes as the page needs; it is not a stable interface yet.

| | |
| --- | --- |
| `POST /api/login`, `/api/logout`, `GET /api/me` | Signing in and out. |
| `GET /api/hosts` | The hosts. |
| `GET /api/hosts/{host}/agents` | The agents' folders on a host, and whether Herdr runs there. |
| `GET …/agents/{kind}/sessions`, `POST …/sessions/details` | Sessions and whether a new one can start; titles for more sessions. |
| `GET …/agents/{kind}/projects`, `GET …/agents/{kind}/project?key=` | The folders the sessions ran in, the one with the newest session first, each with its session count; one folder with its sessions. |
| `GET …/agents/{kind}/new`, `POST …/agents/{kind}/start` | Options for a new session (folders, permissions, models, effort levels, and whether Ultracode is an option; `?project=` adds a folder that is not among the newest 30); starting one, in any folder of the host given by its full path. In the paths below, a session the page has no id for yet is written as `agent:<agent id>`. |
| `GET …/agents/{kind}/folders?path=`, `POST …/agents/{kind}/folders` | The folders in `path` on the host, or in the home folder if no path is given; making the folder `name` in `parent`. |
| `GET …/agents/{kind}/search?q=` | A search of the sessions' logs: one JSON line per batch (`hits`, each a session id and the words around the match, plus `searched` and `total`), then `done` or `error`. Closing the request stops it. |
| `GET …/sessions/{id}/events` | Server-sent events: `transcript` (rows from a given position onward, plus pending messages), `live` (the terminal's state, including what runs in the background), `runs` (the mode, model and effort the session runs, whether Ultracode is on, and the file the agent saves a switch in, where it saves one), `session` (the session id of a terminal started from the page, once it is known), `moved` (the new conversation started by `/new` or a similar command sent from the page), `earlier` (whether a read further back found anything, or why it failed), `takeBack` (the message the agent put back in its input box after a Stop), `missing`, `problem`. A browser that reconnects within five minutes resumes the same stream. |
| `POST /api/streams/{stream}/earlier` | Earlier entries of a long log; with `{"matching": words}`, back to the newest earlier entry that holds them (for Find). |
| `POST …/sessions/{id}/send`, `/keys`, `/stop`, `/continue` | A message (it appears at once on the page whose `stream` id comes with it), a dialog's key, the agent's own key to stop a turn, a new tab for the session. |
| `POST …/sessions/{id}/took-back`, `GET …/sessions/{id}/status-lines` | That the page put a stopped message back in its own box (the server then leaves it out of the conversation and stops showing it as on its way); what the terminal shows around the agent's input box, or its last lines while a dialog or a menu is in the box's place. |
| `POST …/sessions/{id}/integration` | Installing Herdr's integration hook for Claude Code or Codex, after the page has shown what it changes. |
| `GET …/agents/{kind}/choices` | The permissions, models and effort levels "Continue this session" can use, and whether Ultracode is one of its options. |
| `GET …/sessions/{id}/settings` | The modes a running session can switch to, and for Claude Code its models, effort levels and Ultracode too. The server also reads the terminal again, and sends the pages open on the session a new `runs` if something was switched there. |
| `POST …/sessions/{id}/switch`, `/answer`, `/restart` | A switch of mode, model, effort, Claude Code's Ultracode or Codex's Plan mode (these two `on` or `off`), with the page's `stream` id; the answer to a question the agent asks during a switch; restarting Claude Code in Bypass permissions. |
| `POST …/sessions/{id}/picker`, `/picker/pick`, `/picker/close` | Opening the agent's own picker, picking a row from the current step, closing the picker. |
| `GET …/agents/{kind}/setup` | What Setup shows: document counts, the instructions and settings files; Claude Code's model, its models, permissions mode and plugins; Codex's model, approvals, sandbox, plugins and model list. |
| `GET …/agents/{kind}/documents/{doc}`, `…/documents/{doc}/one?path=` | The skills, subagents, commands, memory notes or rules; one of them as a form (description and text). |
| `POST`, `PUT`, `DELETE …/agents/{kind}/documents/{doc}` | Making a skill or subagent; saving a document (a skill's folder or a subagent's file follows a new name); deleting a skill, subagent, command or rule for good. |
| `GET …/agents/{kind}/file?path=`, `PUT …/agents/{kind}/file` | One of the agent's text files, whole, with its modification time; writing it back, refused with `file_changed` when the file changed on the host since. Only files in the agent's folder, plus the Antigravity CLI's instructions file beside its folder. |
| `PUT …/agents/{kind}/settings/{setting}` | Claude Code's `model` or a `plugin`'s switch; Codex's `model`, `approval_policy` or `sandbox_mode`. |
| `GET`, `PUT …/agents/{kind}/permissions` | Claude Code's default mode and its allow and deny rules. |
| `GET /api/drafts`, `PUT /api/drafts/{host}/{kind}/{session}` | Every saved draft (unsent text from a message box), each with the time the server saved it; `PUT` saves one session's draft from `{"text": …}` (blank text removes it). |
| `POST …/agents/{kind}/attachments` | Files for a message, as the file parts of a `multipart/form-data` body (at most 10, 32 MB each). They are written to the host with mode 0600, all of them or none. Returns each file's path (`paths`) and the text to put in the message (`references`). |
