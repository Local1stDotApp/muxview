# Muxview example (Android)

The smallest app around Muxview's agent screens, in three files:

- [`Hosts.kt`](src/main/kotlin/app/local1st/muxview/example/Hosts.kt): the hosts
  you add, kept in the app's private preferences. A real app would keep
  passwords and keys in the Android Keystore.
- [`ExampleAppHost.kt`](src/main/kotlin/app/local1st/muxview/example/ExampleAppHost.kt):
  the `AgentAppHost`, with the agent's files over SFTP. It has no file browser,
  terminal or Herdr guide, so the screens leave those out.
- [`MainActivity.kt`](src/main/kotlin/app/local1st/muxview/example/MainActivity.kt):
  the hosts list, the form, the host key question and the agents on a host,
  then `AgentApp`.

## Run it

From `android/`, with an emulator running:

```bash
../fixtures/agent-host/start.sh                 # a throwaway host on 127.0.0.1:2223 (Docker)
./gradlew :muxview-example:installDebug         # JDK 17+, Android SDK platform 37.2, Rust (rustup)
```

Gradle builds Muxview's Rust core with rustup's cargo and the Android NDK; if
the NDK is missing and Android SDK licenses are accepted, the first build
installs it.

Add a host at `10.0.2.2`, port `2223`, user `xfiles`, password `xfiles`. The
app shows the host's key the first time; compare it with
`docker exec muxview-agent-host ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`
and tap Trust. On Android 17 the app first asks for Nearby devices: without
it, hosts on your own network never answer.

To skip the build, install the APK from the
[`android-example` prerelease](https://github.com/Local1stDotApp/muxview/releases/tag/android-example).
It is signed with the project's own key and rebuilt from `main` when the
Android code or its strings change.
