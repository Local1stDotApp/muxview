# Muxview

Native and web UI for the coding agents in your terminal multiplexer.

Muxview shows a coding agent's session as a conversation you can follow and
answer from a phone, a browser or a chat app. It reads what is already
there: the agent's own session log, and what the multiplexer reports about
the agent's terminal. The agent keeps running in your multiplexer, as the same
CLI you use at your desk. Muxview starts it, sends your words and answers
its dialogs the way you would at the keyboard, and adds nothing to the
conversation. You can switch between the desk and Muxview at any moment,
or stop using Muxview, and nothing changes for the agent.

<p align="center">
  <img src="docs/images/hero.png" width="880" alt="One Claude Code session in three clients: the web page in a desktop browser and the iOS app both show Claude Code's question before an edit to TileCache.swift, and the Android app lists the session under Now as waiting for you.">
</p>

The screenshots on this page are real captures of the clients on
[`fixtures/agent-host`](fixtures/agent-host): made-up sessions and a
stand-in for Claude Code.

The recording below is one take of the real Claude Code on a demo project,
at its own speed: Herdr's pane on the left (its sidebar cropped out) and the
Android app on the right, on the same session. A message goes out from the
phone, Claude Code asks before an edit, the phone answers Yes, and the
terminal keeps working. The circle marks the tap, since Android leaves its
touch indicators out of screen recordings.

<p align="center">
  <img src="docs/images/desk-and-phone.webp" width="880" alt="Claude Code in a terminal beside the Android app on the same session. A message sent from the phone appears in the terminal, Claude Code asks on both screens whether to make an edit to preferences.ts, the phone answers Yes, and the terminal applies the edit before Claude Code's reply appears on both screens.">
</p>

**Status: pre-release.** Every client below is in this repository, and the
iOS and Android code is in daily use in the agent apps of
[XFiles](https://xfiles.local1st.app) (see [Built with Muxview](#built-with-muxview)).
The interfaces for other apps may still change.

## What it works with

| | |
| --- | --- |
| Multiplexers | [Herdr](https://github.com/herdrdev/herdr) (checked with 0.9.5) and [herdr-core](https://github.com/herdrdev/herdr-core) (0.1.23); in the iOS and Android code also [Rex](https://superlogical.com/rex) (1.0.1), Superlogical's terminal, whose server keeps the terminals running. More may follow. |
| Agents | Claude Code (`~/.claude`), Codex (`~/.codex`), Grok Build (`~/.grok`), Antigravity CLI (`~/.gemini/antigravity-cli`) |
| Hosts | Any machine you can reach over SSH, with the multiplexer installed. The phone and web clients install nothing there; the Feishu / Lark bridge runs on the host itself. |

## Clients

| Client | Folder | Contents |
| --- | --- | --- |
| iOS (UIKit) | `apple/` | one Swift package: the core ([`MuxviewCore`](apple/Sources/MuxviewCore)) and the screens ([`MuxviewUI`](apple/Sources/MuxviewUI)), and an [example app](apple/Example/README.md) |
| Android (Jetpack Compose) | `android/` | the core ([`agent-core`](android/agent-core)), the screens ([`agent-ui`](android/agent-ui)), SSH ([`agent-ssh`](android/agent-ssh)) and an [example app](android/example/README.md) |
| Feishu / Lark bridge | [`feishu-bridge/`](feishu-bridge/README.md) | a Rust service that runs on the Herdr host |
| Web, in a Docker container | [`web/`](web/README.md) | a Rust server that reaches your hosts over SSH, and a TypeScript page: follow, answer and continue sessions |

<table>
  <tr>
    <th>iOS</th>
    <th>Android</th>
    <th>Web (Chrome on Android)</th>
  </tr>
  <tr>
    <td><img src="docs/images/ios.png" width="260" alt="The iOS app showing a session as a conversation: the first request, each run of tool calls folded into one line, Claude's replies, a follow-up asking to raise the cache cap to 500 MB and Claude's reply that the cap is now 500 MB."></td>
    <td><img src="docs/images/android.png" width="260" alt="The Android app showing Claude Code's question before an edit: the diff, three choices and keys for Esc and Enter."></td>
    <td><img src="docs/images/web.png" width="260" alt="The web page in Chrome on Android listing Claude Code's sessions: under Now, one waiting for you, one working and one ready."></td>
  </tr>
</table>

## Run the web client

On the computer where your agents run, with Docker (macOS or Linux):

```bash
curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh
```

The installer runs the published image, so nothing is built, sets Muxview
up for that computer and prints the address and the sign-in token. If
Herdr isn't there, it offers to install it, and if no coding agent is, it
asks which to install (Claude Code, Codex, Grok Build, the Antigravity
CLI): on the computer itself, each with its own installer, so you only
sign in to them. It keeps its own files in `~/.muxview` and asks before
each step; the agents' installers may also add lines to your shell's
startup files.
[`web/README.md`](web/README.md#run-it) goes through it step by step, shows
how to set it up by hand, and how to
[open the page from your phone](web/README.md#use-it-from-elsewhere) with
Tailscale.

## Built with Muxview

[XFiles](https://xfiles.local1st.app) is a dual-pane file manager for
iPhone, iPad and Android. XFiles Pro (an in-app purchase on iOS, a separate
app on Android) opens the coding agents' folders on your servers
(`~/.claude`, `~/.codex` and more) as apps, where you follow, answer and
continue the sessions running in Herdr or herdr-core. Those apps are built on
Muxview's iOS and Android code. Muxview grew out of XFiles, and XFiles uses
it every day.

[App Store](https://apps.apple.com/app/id6796674895) ·
[Google Play (XFiles Pro)](https://play.google.com/store/apps/details?id=app.local1st.files.pro)

## How it works

- **History** comes from the agent's own files: Claude Code's and Codex's
  session logs, Grok Build's and the Antigravity CLI's records. The rules
  that tell a person's words from text the CLI inserted, and the samples
  every client is tested against, are in
  [`spec/transcripts`](spec/transcripts/README.md).
- **The live side** goes through the multiplexer: which agents run and
  what they are doing, their screen (for the dialogs and the working line
  that never reach the log), sending a message, pressing a dialog's key,
  starting or continuing a session. With Herdr that is its CLI (`herdr
  agent list|read|prompt|send-keys|start`). With herdr-core it is `hc` and
  the status agents report through OSC 7501. With Rex it is `rex` (`rex
  do` against its server's API, `rex capture` and `rex send-key`) and the
  same OSC 7501 status.
- **The phone clients** run those same commands over an SSH exec channel,
  and so does **the web server** for Herdr and herdr-core (its Rex side is
  not checked yet). The Feishu bridge runs Herdr's on the host itself.

## The Android screens in your app

`agent-ui` is the whole agent app as Compose screens: the sessions, a
session's conversation with its dialogs and composer, New Session, and Setup
(instructions, memory, skills, subagents, plugins, model, permissions). Your
app hands it an agent folder, a server and an `AgentAppHost`:

```kotlin
val ssh = SshHost(id, name, address, port, SshLogin.Password(user, password), HostKeys.pinned(fingerprint))
val remote = AgentRemote(ssh)
val home = remote.probe().first()          // the agent folders on the host
AgentApp(home, remote, object : AgentAppHost {
    override val appName = "My App"         // where the copy names the app
    override val memory = AgentMemory.InMemory()
    override val files: AgentFiles = MyFiles(ssh, home.path)
    override fun close() = goBack()
})
```

The host's optional parts (a file browser, a terminal, a Herdr setup guide)
add rows and menu entries when you provide them; without them the screens
leave those out, and open the agent's text files on a page of their own. The
[example app](android/example/README.md) is a complete host in three files.

## The iOS screens in your app

`MuxviewUI` is the same agent app in UIKit. Add this repository as a Swift
package, then hand the screens an agent folder and an `AgentAppHost`. Its
`remote` wraps your `AgentHost`, which runs commands over an SSH exec channel:

```swift
import MuxviewCore
import MuxviewUI

final class MyAgentApp: AgentAppHost {
    let appName = "My App"                       // where the copy names the app
    let remote: AgentRemote?
    let memory: any AgentMemory = InMemoryAgentMemory()
    let files: any AgentFiles                    // the agent's text files on the host
    weak var presenter: UIViewController?

    init(remote: AgentRemote, files: any AgentFiles) {
        self.remote = remote
        self.files = files
    }

    func close() { presenter?.dismiss(animated: true) }
}

let remote = AgentRemote(host: myHost)            // your AgentHost
let home = try remote.probe().first!              // blocking: call it off the main thread
let app = MyAgentApp(remote: remote, files: MyFiles(myHost))
app.presenter = self
present(AgentApp.viewController(home: home, host: app), animated: true)
```

As on Android, the optional parts (`showFiles`, `openFile`, `openTerminal`,
`keepSessions`) add rows and menu entries only when you provide them. The
[example app](apple/Example/README.md) is a complete host with SSH. The
`MuxviewUI` product carries its own copy of the core: if your app also links
`MuxviewCore` into a framework of its own, build `apple/Sources/MuxviewUI` as
a framework in your project instead, so the core is there once.

## Principles

The short version: read and parse what is there; change nothing on the
host unless you asked for it; talk to the real CLI, never a headless or
wrapped one; never add context to what the agent sees; show everything the
terminal shows. The long version is [PRINCIPLES.md](PRINCIPLES.md).

## Try it without an account

[`fixtures/agent-host`](fixtures/agent-host) starts a throwaway SSH host
with Herdr, made-up sessions for all four agents, and stand-in CLIs that
need no account and no network:

```bash
fixtures/agent-host/start.sh                 # 127.0.0.1:2223, user xfiles, password xfiles
```

The Android example app reaches it from an emulator at `10.0.2.2:2223`.

To try the Android example app without building it, install its APK from
the [`android-example` prerelease](https://github.com/Local1stDotApp/muxview/releases/tag/android-example).
The APK is signed with the project's own key, rebuilt from `main` when the
Android code or its strings change, and needs Android 8.0 or later.

## License

[Mozilla Public License 2.0](LICENSE). You may use Muxview in a larger work
under another license, closed source included; changes to Muxview's own
files stay under the MPL.

## Trademarks

Claude Code, Codex, Grok, Antigravity, Herdr and Rex are names of their
owners' products. Muxview is not affiliated with or endorsed by Anthropic,
OpenAI, xAI, Google, the Herdr project or Superlogical, and uses those names
only to say what it
works with. Where a client shows an agent's mark, it draws it from the
characters that agent's CLI prints in its own terminal; no logo files are
included.
