#!/usr/bin/env bash
# Puts Herdr (or herdr-core, or Rex), the demo agent homes and the stand-in
# CLIs into a running agent host: any container with sshd, bash, curl and a
# user `xfiles` whose home is /home/xfiles (this folder's Dockerfile builds
# one).
#
#   fixtures/agent-host/install.sh <container> [--mux herdr|core|rex]
#       [--herdr-binary PATH] [--standins "grok agy codex"]
#
# --mux core installs herdr-core (`hc`) the way the Herdr desktop app does,
# with no `herdr` command. --mux rex installs Rex's server and CLI (`rex`),
# with no Herdr, and starts the login's own Rex server, as Rex for Mac keeps
# one running. --herdr-binary copies a local Linux build of herdr instead of
# downloading a release. --standins adds stand-ins for those CLIs beside the
# stand-in `claude`, so the clients offer New Session and Continue for them
# too. HERDR_VERSION, HC_VERSION and REX_COMMIT pick the releases; the
# defaults are the versions the clients' commands were last checked against
# (REX_COMMIT is the commit of a Rex release: 1.0.1's by default).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
NAME="${1:?usage: install.sh <container> [--mux herdr|core|rex] [--herdr-binary PATH] [--standins LIST]}"
shift
MUX=herdr
HERDR_BINARY=""
STANDINS=""
while [ $# -gt 0 ]; do
  case "$1" in
    --mux) MUX="$2"; shift 2 ;;
    --herdr-binary) HERDR_BINARY="$2"; shift 2 ;;
    --standins) STANDINS="$2"; shift 2 ;;
    *) echo "install.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
HERDR_VERSION="${HERDR_VERSION:-0.9.5}"
HC_VERSION="${HC_VERSION:-0.1.23}"
REX_COMMIT="${REX_COMMIT:-fd6318a2a8b1aeb29f554dc25d55aaaa8febbdb0}"

case "$MUX" in
  core)
    docker exec "$NAME" sh -c "rm -f /usr/local/bin/herdr && curl -fsSL https://releases.herdr.dev/core/install.sh | HC_VERSION=${HC_VERSION} HC_INSTALL_DIR=/usr/local/bin sh && hc --version"
    ;;
  rex)
    # The musl build, for the Alpine host; its glibc twin is rex-linux-<arch>.tar.gz.
    docker exec "$NAME" sh -c "rm -f /usr/local/bin/herdr && case \$(uname -m) in x86_64) a=amd64 ;; *) a=arm64 ;; esac && curl -fsSL https://blob.superlogical.com/download/rex/stable/${REX_COMMIT}/rex-linux-\$a-musl.tar.gz | tar -xzf - -C /usr/local/bin rex && chmod +x /usr/local/bin/rex && rex version | head -1"
    ;;
  herdr)
    if [ -n "$HERDR_BINARY" ]; then
      docker cp "$HERDR_BINARY" "$NAME:/usr/local/bin/herdr"
      docker exec "$NAME" sh -c "chmod +x /usr/local/bin/herdr && herdr --version"
    else
      docker exec "$NAME" sh -c "curl -fsSL https://github.com/herdrdev/herdr/releases/download/v${HERDR_VERSION}/herdr-linux-\$(uname -m) -o /usr/local/bin/herdr.new && chmod +x /usr/local/bin/herdr.new && mv /usr/local/bin/herdr.new /usr/local/bin/herdr && herdr --version"
    fi
    ;;
  *) echo "install.sh: --mux takes herdr, core or rex, not $MUX" >&2; exit 2 ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
python3 "$HERE/seed.py" "$TMP/home" > "$TMP/times"
docker cp "$TMP/home/." "$NAME:/home/xfiles/"
docker cp "$HERE/claude" "$NAME:/usr/local/bin/claude"
while read -r path stamp; do
  docker exec "$NAME" touch -d "@$stamp" "/home/xfiles/$path"
done < "$TMP/times"
docker exec "$NAME" sh -c 'chmod +x /usr/local/bin/claude && chown -R xfiles:xfiles /home/xfiles'
for kind in $STANDINS; do
  case "$kind" in grok|agy|codex) ;; *) echo "install.sh: no stand-in for $kind" >&2; exit 1 ;; esac
  docker cp "$HERE/standin" "$NAME:/usr/local/bin/$kind"
  docker exec "$NAME" chmod +x "/usr/local/bin/$kind"
done
if [ "$MUX" = rex ]; then
  # The login's own server, kept running as Rex for Mac keeps its own (an
  # autostarted one stops once nothing uses it). It holds no session yet.
  docker exec -u xfiles "$NAME" sh -lc 'cd && rex server start >/dev/null && rex server status | head -1'
fi
