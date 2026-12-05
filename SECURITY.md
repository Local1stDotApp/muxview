# Security

Muxview drives coding agents that can run commands on your machines. Treat
a weakness in it as seriously as one in an SSH client.

## Reporting

Report a vulnerability privately with GitHub's **Report a vulnerability**
button on this repository's Security tab. Please don't open a public issue,
and give us a reasonable time to fix it before you publish.

## What we are most interested in

- Text from a message, a file name or a log reaching a shell on the host
  unquoted.
- A client acting on a dialog that is no longer on screen, or pressing keys
  other than the one the person chose.
- Host key checks that can be skipped, and credentials kept where other apps
  can read them.
- A bridge acting for anyone but its configured owner.
- The web client: anything that reaches it without signing in, requests
  another site can make on a signed-in person's behalf, and anything that
  gets past its Content-Security-Policy.

## Supported versions

Fixes go into the latest release and `main`.
