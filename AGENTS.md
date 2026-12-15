# AGENTS.md

Guidance for coding agents (and people) working in this repository.

## What this is

Muxview is the native and web UI for coding agents (Claude Code, Codex,
Grok Build and the Antigravity CLI) running in a terminal multiplexer:
Herdr and herdr-core today, and Rex in the iOS and Android code. Read
[PRINCIPLES.md](PRINCIPLES.md) before changing behaviour; it decides what
the clients may and may not do.

## Layout

| Folder | What |
| --- | --- |
| `spec/transcripts/` | Rules for telling a person's words from text the CLI inserted (`rules.json`), log samples and what the screen shows for them (`cases.json`, run by the tests of `core/`, the Kotlin and Swift libraries and the Feishu bridge), the generator for the core's compiled lists, and a drift check against real logs. |
| `fixtures/agent-host/` | A throwaway SSH host: Herdr, herdr-core or Rex, made-up sessions for all four agents (`seed.py`), stand-in CLIs (`claude`, `standin`). |
| `feishu-bridge/` | Rust. Claude Code sessions in Herdr, driven from Feishu / Lark topics. Runs on the Herdr host. |
| `core/` | Rust, the `muxview-core` crate every client is built on: finds the agents on a server, reads their logs, follows a conversation, and drives the agents through Herdr, herdr-core or Rex. Reaches a server only through the `AgentHost` trait. |
| `ffi/` | Rust, the bridge that gives the core to Kotlin and Swift, made with UniFFI. `ffi/generate.sh` writes both bindings (the package `app.local1st.muxview.ffi` in `android/agent-core/`, and `apple/Sources/MuxviewFFI/`). |
| `android/agent-core/` | Kotlin on the plain JVM, package `app.local1st.muxview.agent`: the core in Kotlin's own types, and what only an app can do. On Android it loads the Rust library `android/agent-native/` builds. Reaches a server only through `AgentHost`, which each client implements. |
| `android/agent-ui/` | The agent app's Compose screens, package `app.local1st.muxview.ui`, entry point `AgentApp`. Reaches the app around it only through `AgentAppHost` (memory, files, and the optional file browser, terminal, Herdr guide and rating moments). `Chrome*.kt` are copies of XFiles' floating bars; keep them in step. |
| `android/agent-ssh/` | Plain JVM: `SshHost`, an `AgentHost` over one sshj connection, with host keys pinned, asked about (`UnknownHostKey`) or kept in a `known_hosts` file. The example uses it. |
| `android/example/` | A minimal Android app around `agent-ui`: add a host, trust its key, open an agent. |
| `spec/l10n/` | The screens' strings in 18 languages (`strings.json`, iOS format specifiers) and the generator that writes them for each platform. |
| `apple/Sources/MuxviewCore/` | Swift, the `MuxviewCore` library of `Package.swift` (at the repository's root; used from a checkout, after `apple/Scripts/build-ffi.sh` builds the Rust core it links): the same as `agent-core`, for iOS. Reaches a server only through `AgentHost`. Words its failures in English with a code; a client puts them in its own language. |
| `apple/Sources/MuxviewUI/` | Swift, the `MuxviewUI` library: the agent app's UIKit screens, entry point `AgentApp.viewController(home:host:)`. Reaches the app around it only through `AgentAppHost` (memory, files, and the optional file browser, file opener, terminal, keep-sessions setting and rating moments). `Support/VisualTokens.swift`, `Support/FloatingGlassChrome.swift` and `Attachments/AgentPasteboard.swift` are copies of XFiles' code; keep them in step. Its files are empty outside iOS. |
| `apple/Example/` | A minimal iOS app around `MuxviewUI`: add a host, trust its key, open an agent. SSH over Apple's SwiftNIO SSH; its own XcodeGen project, with a UI test that walks it against the fixture. |
| `web/` | The web client: a Rust server (hyper, russh) built on `core/` (its Rex side is not checked yet), with an SSH `AgentHost`, and one TypeScript page in `web/ui`. Ships as a Docker image (`web/Dockerfile`, built from the repository's root). |

## Commands

```bash
python3 spec/transcripts/generate.py           # after editing rules.json
python3 spec/transcripts/generate.py --check   # CI: generated readers are current
spec/transcripts/drift-check.py --refs         # what real logs hold that rules.json doesn't (read-only)

cd feishu-bridge && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test

python3 spec/l10n/generate.py                  # after editing strings.json
python3 spec/l10n/generate.py --check          # CI: generated strings are current

ffi/generate.sh                                # after changing what ffi/src exports (Kotlin and Swift bindings)
ffi/generate.sh --check                        # CI: the bindings are current

cd android && ./gradlew :muxview-agent-core:test   # JDK 17+ and Rust (rustup): Gradle builds the core
cd android && ./gradlew :muxview-agent-ssh:test :muxview-agent-ui:testDebugUnitTest :muxview-example:assembleDebug
                                               # plus the Android SDK with platform 37.2 (ANDROID_HOME)

apple/Scripts/build-ffi.sh                     # the Rust core for iOS and the Mac, before swift test or Xcode
swift test                                     # MuxviewCore, on macOS (Xcode 16+)
xcodebuild -scheme MuxviewUI -destination 'generic/platform=iOS Simulator' build
                                               # the iOS screens
cd apple/Example && xcodegen && xcodebuild -scheme MuxviewExample -destination 'generic/platform=iOS Simulator' build
                                               # the iOS example (XcodeGen)

python3 web/ui/icons.py                        # after changing Muxview's mark or its colours
python3 web/ui/icons.py --check                # CI: the web page's icons are current

cd web/ui && npm ci && npm run build           # the web page (Node 20.19+ or 22.12+)
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
                                               # the Rust core and the web server
docker build -f web/Dockerfile -t muxview-web .   # the image, from this folder

fixtures/agent-host/start.sh                   # Docker host on 127.0.0.1:2223, xfiles / xfiles
PORT=2251 NAME=agent-host-rex fixtures/agent-host/start.sh --mux rex   # the same on 127.0.0.1:2251, with Rex instead of Herdr
```

## Rules for changes

- Test commands that change settings (`/model`, `/effort`, `/config`,
  `herdr integration install`) on the fixture or a throwaway
  `CLAUDE_CONFIG_DIR` / `CODEX_HOME`, not on a real `~/.claude` or
  `~/.codex`; if a real one must be touched, back the files up, diff them
  and restore them. Don't copy `~/.codex/auth.json` into a throwaway home:
  its refresh token rotates, so the copy signs the original out.
- Tests, samples and docs use made-up words only. No real sessions, paths,
  host names, people or tokens: before Muxview went public, its tests still
  held session ids copied from a real machine.
- When a CLI changes what it writes or draws, add a case to
  `spec/transcripts/cases.json` and fix the core, which reads for every
  client. To see what a CLI draws for a log, resume a made-up log in a
  throwaway `CLAUDE_CONFIG_DIR` or `CODEX_HOME` and read the pane.
- Commit subjects are sentence-case imperatives with no type prefix; sign off
  with `git commit -s`.
- The Android modules also build inside an app's own Gradle build under the
  same project names (`:muxview-agent-core`), with that app's version catalog.
  XFiles builds them that way, so maintainers keep
  `android/gradle/libs.versions.toml` in step with XFiles' catalog. Give a
  module only the dependencies it really needs.
- The screens' strings live in `spec/l10n/strings.json`; never edit the
  generated `res/values*/strings.xml` or `apple/Sources/MuxviewUI/Resources`.
  A new string comes in all 18 languages. Copy that names the app says
  `{app}`, filled in from `AgentAppHost.appName`. Every name starts with
  `agent_`, so it never collides with one of the host app's own
  (`nonTransitiveRClass` would let the app's win). `generate.py --check` also fails on an `agent_`
  key the Swift screens use that `strings.json` lacks.
- Android test tags keep their `xfiles_agent_` names and the iOS
  accessibility identifiers theirs: XFiles' UI tests and smoke find the
  screens by them.
- Rows and menu entries for a part of the host an app may not have
  (`showFiles`, `openFile`, `openTerminal`, `installHerdr`, `keepSessions`)
  are hidden when it is null. Never leave a control that does nothing when
  tapped.
- The web page loads nothing from elsewhere and sets no inline styles or
  scripts: the server's Content-Security-Policy refuses them. Every API call
  that changes something needs the `X-Muxview: 1` header.
- `MuxviewCore` depends on Foundation and the Rust core alone and builds for
  macOS too, so `swift test` runs without a simulator. Keep it free of UIKit
  and of other packages.
- The `MuxviewUI` product carries its own copy of the core. An app that also
  links `MuxviewCore` into a framework of its own builds the screens' sources
  as a framework itself (XFiles does), so `MuxviewUI` finds its strings
  through `MuxviewL10n.resources`: `Bundle.module` under SwiftPM, else the
  framework that holds the code. Never use `Bundle.module` directly.
