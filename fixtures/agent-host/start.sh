#!/usr/bin/env bash
# Builds and starts a disposable agent host: an SSH server with Herdr (or
# herdr-core or Rex, with --mux core|rex), demo
# Claude Code, Codex, Grok Build and Antigravity CLI homes (made-up sessions
# from seed.py) and stand-in CLIs that need no account and no network.
#
#   fixtures/agent-host/start.sh                     # 127.0.0.1:2223, xfiles / xfiles
#   PORT=2224 NAME=agent-host-2 fixtures/agent-host/start.sh --mux core --standins "grok agy codex"
#   docker rm -f muxview-agent-host                  # remove it
#
# Options after the name go to install.sh. The port listens on 127.0.0.1
# only; BIND=0.0.0.0 opens it to the network (to reach it from a phone), with
# the well-known password above.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
NAME="${NAME:-muxview-agent-host}"
PORT="${PORT:-2223}"
BIND="${BIND:-127.0.0.1}"
docker build -q -t muxview-agent-host "$HERE" >/dev/null
docker rm -f "$NAME" >/dev/null 2>&1 || true
docker run -d --name "$NAME" -p "$BIND:$PORT:22" muxview-agent-host >/dev/null
"$HERE/install.sh" "$NAME" "$@"
echo "agent host ready on $BIND:$PORT (xfiles / xfiles)"
