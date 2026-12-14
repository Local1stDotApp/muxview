# Muxview example (iOS)

The smallest app around Muxview's agent screens:

- [`Hosts.swift`](Sources/Hosts.swift): the hosts you add, kept in the app's
  defaults. A real app would keep the passwords in the Keychain.
- [`SSHHost.swift`](Sources/SSHHost.swift): the `AgentHost`, one SSH
  connection over Apple's [SwiftNIO SSH](https://github.com/apple/swift-nio-ssh),
  with a password sign-in and the host key the person trusted. Its blocking
  waits run on SwiftNIO's own threads, so they never hold up Swift's
  concurrency pool.
- [`ExampleAppHost.swift`](Sources/ExampleAppHost.swift): the `AgentAppHost`,
  with the agent's files as shell commands on the same connection. It has no
  file browser, file viewer, terminal or keep-sessions setting, so the
  screens leave those out.
- [`HostsViewController.swift`](Sources/HostsViewController.swift) and
  [`AgentsViewController.swift`](Sources/AgentsViewController.swift): the
  hosts list, the form, the host key question and the agents on a host, then
  `AgentApp`.

SwiftNIO SSH knows Ed25519 and ECDSA keys, not RSA: the host needs one of
those host keys (most have an Ed25519 one). The example signs in with a
password.

## Run it

From this folder, on a Mac with Apple silicon, with Docker, XcodeGen
(`brew install xcodegen`), Xcode 26 or later and Rust (rustup):

```bash
../../fixtures/agent-host/start.sh   # a throwaway host on 127.0.0.1:2223
../Scripts/build-ffi.sh              # builds Muxview's Rust core; rerun after the Rust code changes
xcodegen                             # makes MuxviewExample.xcodeproj
open MuxviewExample.xcodeproj        # run the MuxviewExample scheme on a simulator
```

`build-ffi.sh` builds `apple/MuxviewRust.xcframework`, which git doesn't keep
and Xcode needs before it can resolve the Swift package.

Add a host at `127.0.0.1`, port `2223`, user `xfiles`, password `xfiles`. The
app shows the host's key the first time; compare it with
`docker exec muxview-agent-host ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`
and tap Trust. On an iPhone, the host must be on your network (or reachable
otherwise), and iOS asks once for local network access.

The scheme's UI test walks it all against the fixture: add the host, trust
its key, open Claude Code, follow a session, send a message and answer the
dialog the stand-in asks.

```bash
xcodebuild test -project MuxviewExample.xcodeproj -scheme MuxviewExample \
  -destination 'platform=iOS Simulator,name=<an iPhone>'
```
