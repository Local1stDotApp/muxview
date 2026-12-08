# Contributing

Thanks for helping. Issues and pull requests are welcome. Muxview is
maintained by a very small team, so replies can take a while.

## Before you start

- Read [PRINCIPLES.md](PRINCIPLES.md). A change that adds context to what
  the agent sees, writes to the host without asking, or hides part of the
  conversation will not be merged.
- For anything larger than a fix, open an issue first and say what you want
  to change.
- Report security problems privately, as [SECURITY.md](SECURITY.md) says,
  not in an issue.

## Building and testing

| Part | Commands |
| --- | --- |
| Transcript rules | `python3 spec/transcripts/generate.py` after editing `rules.json`: it rewrites the generated readers (`--check` only says whether they are current) |
| The screens' strings | `python3 spec/l10n/generate.py` after editing `spec/l10n/strings.json` (`--check` only says whether the generated files are current) |
| Android | `cd android && ./gradlew :muxview-agent-core:test :muxview-agent-ssh:test :muxview-agent-ui:testDebugUnitTest :muxview-example:assembleDebug` (JDK 17+, Android SDK platform 37.2) |
| iOS | `swift test`, then `xcodebuild -scheme MuxviewUI -destination 'generic/platform=iOS Simulator' build` (Xcode 26 or later) |
| Web and the Rust core | `(cd web/ui && npm ci && npm run build)`, then `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` (Node 20.19+ or 22.12+; the Rust toolchain is pinned in `rust-toolchain.toml`) |
| Feishu bridge | `cd feishu-bridge && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (the toolchain is pinned in `rust-toolchain.toml`) |
| A host to test against | `fixtures/agent-host/start.sh` (Docker; Herdr, made-up sessions and stand-in CLIs) |

When a CLI starts writing a new kind of line, add a case with made-up words
to `spec/transcripts/cases.json`. Every reader runs those cases, so the
clients stay in step.

Tests and samples use made-up words only. Never paste a real session, a
real path from your machine, a host name or a token into a test, a sample or
an issue.

## Commits

- One change per commit. The subject is a sentence-case imperative with no
  type prefix ("Show Codex's reasoning summary while it streams"). The body
  says what changes for the person using Muxview, or why.
- Sign off every commit (`git commit -s`). The sign-off states that you may
  contribute the change under the project's license, as the
  [Developer Certificate of Origin](https://developercertificate.org/)
  describes. There is no CLA.

## License

Muxview is under the [Mozilla Public License 2.0](LICENSE). Your
contribution is licensed the same way.
