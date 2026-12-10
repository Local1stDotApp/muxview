#!/bin/sh
# Muxview web on this computer, in one go:
#
#   curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh
#
# It runs the published image (ghcr.io/local1stdotapp/muxview-web) with
# Docker, and lets it sign in to this computer over SSH with a key of its
# own. Everything it writes is in ~/.muxview, except one line it asks to add
# to ~/.ssh/authorized_keys. To open the page from your phone, see "Use it
# from elsewhere" in web/README.md.
#
# Run it again to update, or to apply changes to the hosts file. Options
# (after `sh -s --` when piped):
#   --uninstall   stop Muxview and remove what this script set up
#   --yes         answer yes to the script's questions
# Environment (before `sh` when piped: ... | MUXVIEW_PORT=9090 sh):
# MUXVIEW_DIR (default ~/.muxview), MUXVIEW_PORT (default 8080, or the next
# free one), MUXVIEW_SSH_PORT (default 22), MUXVIEW_IMAGE. The port, SSH port
# and image are remembered; give MUXVIEW_DIR again on every run.

set -eu

IMAGE_DEFAULT=ghcr.io/local1stdotapp/muxview-web:latest
INSTALL_URL=https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh
GUIDE=https://github.com/Local1stDotApp/muxview/blob/main/web/README.md#use-it-from-elsewhere
KEY_COMMENT=muxview-web
# The first line of the installer's .env, which marks a folder as its own.
ENV_HEADER="# Muxview web's settings, written by its installer."

if [ -t 1 ]; then
    BOLD=$(printf '\033[1m')
    DIM=$(printf '\033[2m')
    RED=$(printf '\033[31m')
    GREEN=$(printf '\033[32m')
    PLAIN=$(printf '\033[0m')
else
    BOLD='' DIM='' RED='' GREEN='' PLAIN=''
fi

say() { printf '%s\n' "$*"; }
step() { printf '%s\n' "${BOLD}$*${PLAIN}"; }
done_() { printf '  %s\n' "${GREEN}✓${PLAIN} $*"; }
fail() {
    printf '%s\n' "${RED}$*${PLAIN}" >&2
    exit 1
}

# Asks on the terminal even when the script itself comes through a pipe.
# $1 the question, $2 the answer Return gives (y or n).
ask() {
    if [ "$YES" = 1 ]; then
        return 0
    fi
    if ! (: </dev/tty) 2>/dev/null; then
        fail "This needs an answer, but there is no terminal to ask on. Run it in a terminal, or with --yes (sh -s -- --yes through a pipe)."
    fi
    if [ "$2" = y ]; then hint='[Y/n]'; else hint='[y/N]'; fi
    printf '%s %s ' "$1" "$hint"
    read -r answer </dev/tty || answer=
    case $answer in
        [Yy]*) return 0 ;;
        [Nn]*) return 1 ;;
        '') [ "$2" = y ] ;;
        *) return 1 ;;
    esac
}

# Whether this runs at the computer's own screen, where it may open a page,
# rather than over SSH or on a server without one.
at_desk() {
    [ -z "${SSH_CONNECTION:-}${SSH_TTY:-}" ] || return 1
    [ "$OS" = Darwin ] || [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]
}

# Opens a page in the browser, where there is one.
open_page() {
    at_desk || return 0
    if [ "$OS" = Darwin ]; then
        open "$1" 2>/dev/null || true
    elif command -v xdg-open >/dev/null 2>&1; then
        xdg-open "$1" >/dev/null 2>&1 || true
    fi
}

# Whether something answers on 127.0.0.1:$1. curl says 7 when nothing listens.
port_taken() {
    code=0
    curl -s -o /dev/null --max-time 2 "http://127.0.0.1:$1/" || code=$?
    [ "$code" != 7 ]
}

# Whether $DIR holds this installer's files.
ours() {
    [ -f "$DIR/.env" ] && [ "$(head -n 1 "$DIR/.env")" = "$ENV_HEADER" ]
}

# A value from this installer's .env, if it has one.
env_value() {
    [ -f "$DIR/.env" ] || return 0
    sed -n "s/^$1=//p" "$DIR/.env" | tail -n 1
}

# The first "key":"value" in the JSON read from stdin.
json_string() {
    tr ',' '\n' | sed -n "s/.*\"$1\": *\"\([^\"]*\)\".*/\1/p" | head -n 1
}

# This installer's command line, as the person can run it again.
again() {
    if [ "$DIR" = "$HOME/.muxview" ]; then
        printf 'curl -fsSL %s | sh%s' "$INSTALL_URL" "${1:+ -s -- $1}"
    else
        printf 'curl -fsSL %s | MUXVIEW_DIR="%s" sh%s' "$INSTALL_URL" "$DIR" "${1:+ -s -- $1}"
    fi
}

dc() {
    if [ -n "$SUDO" ]; then
        sudo docker compose --project-directory "$DIR" "$@"
    else
        docker compose --project-directory "$DIR" "$@"
    fi
}

docker_() {
    if [ -n "$SUDO" ]; then sudo docker "$@"; else docker "$@"; fi
}

find_docker() {
    if ! command -v docker >/dev/null 2>&1; then
        if [ "$OS" = Darwin ]; then
            fail "Muxview runs in Docker, which isn't on this Mac. Install OrbStack (https://orbstack.dev) or Docker Desktop (https://www.docker.com/products/docker-desktop/), start it, then run this again."
        fi
        say "Muxview runs in Docker, which isn't on this computer."
        if ask "Install it now with Docker's own script (get.docker.com, needs sudo)?" y; then
            curl -fsSL https://get.docker.com | sudo sh
        else
            fail "Install Docker (https://docs.docker.com/engine/install/), then run this again."
        fi
    fi
    SUDO=
    if ! docker info >/dev/null 2>&1; then
        if [ "$OS" = Linux ] && command -v sudo >/dev/null 2>&1 && sudo docker info >/dev/null 2>&1; then
            say "${DIM}Your account can't reach Docker by itself, so this uses sudo for it.${PLAIN}"
            SUDO=1
        elif [ "$OS" = Darwin ]; then
            fail "Docker isn't running. Start OrbStack or Docker Desktop, then run this again."
        else
            fail "Docker isn't running, or your account can't reach it. Start it (sudo systemctl start docker), then run this again."
        fi
    fi
    docker_ compose version >/dev/null 2>&1 ||
        fail "This needs Docker Compose v2 (docker compose). Update Docker, then run this again."
    done_ "Docker $(docker_ version --format '{{.Server.Version}}' 2>/dev/null)"
}

# The SSH server's ed25519 host key, which also tells whether one answers.
host_key() {
    ssh-keyscan -T 5 -t ed25519 -p "$SSH_PORT" 127.0.0.1 2>/dev/null |
        ssh-keygen -lf - 2>/dev/null | awk '{print $2}' | head -n 1
}

find_ssh() {
    if ! command -v ssh-keygen >/dev/null 2>&1 || ! command -v ssh-keyscan >/dev/null 2>&1; then
        fail "This needs OpenSSH's ssh-keygen and ssh-keyscan (the openssh-client package)."
    fi
    if [ -z "$(host_key)" ]; then
        if [ "$OS" = Darwin ]; then
            say "Muxview reaches this Mac over SSH, and Remote Login (this Mac's SSH server)"
            say "is off. Turn it on in System Settings → General → Sharing → Remote Login."
            say "It lets accounts on this Mac sign in over the network."
            open "x-apple.systempreferences:com.apple.Sharing-Settings.extension" 2>/dev/null || true
            printf '%s' "Waiting for Remote Login (Ctrl-C to stop)…"
            tries=0
            while [ -z "$(host_key)" ]; do
                tries=$((tries + 1))
                [ "$tries" -lt 150 ] || fail " still off. Turn on Remote Login, then run this again."
                sleep 2
            done
            say " on."
        elif [ -x /usr/sbin/sshd ] || command -v sshd >/dev/null 2>&1; then
            ask "Muxview reaches this computer over SSH, and OpenSSH's server doesn't answer on port $SSH_PORT. Start it (sudo systemctl enable --now ssh)?" y ||
                fail "Start OpenSSH's server, then run this again."
            sudo systemctl enable --now ssh 2>/dev/null || sudo systemctl enable --now sshd 2>/dev/null || true
        elif command -v apt-get >/dev/null 2>&1 &&
            ask "Muxview reaches this computer over SSH, and no SSH server answers on port $SSH_PORT. Install OpenSSH's server (sudo apt-get install openssh-server)?" y; then
            sudo apt-get update -qq && sudo apt-get install -y -qq openssh-server
            sudo systemctl enable --now ssh 2>/dev/null || sudo systemctl enable --now sshd 2>/dev/null || true
        elif command -v dnf >/dev/null 2>&1 &&
            ask "Muxview reaches this computer over SSH, and no SSH server answers on port $SSH_PORT. Install OpenSSH's server (sudo dnf install openssh-server)?" y; then
            sudo dnf install -y -q openssh-server
            sudo systemctl enable --now sshd
        else
            fail "Muxview reaches this computer over SSH, and no SSH server answers on port $SSH_PORT. Install and start OpenSSH's server, then run this again."
        fi
        [ -n "$(host_key)" ] ||
            fail "The SSH server still doesn't answer on port $SSH_PORT. If it listens on another port, give that with MUXVIEW_SSH_PORT."
    fi
    HOST_KEY=$(host_key)
    done_ "SSH on port $SSH_PORT (host key $HOST_KEY)"
}

make_key() {
    if [ ! -f "$DIR/config/id_ed25519" ]; then
        ssh-keygen -q -t ed25519 -N '' -C "$KEY_COMMENT" -f "$DIR/config/id_ed25519"
    elif [ ! -f "$DIR/config/id_ed25519.pub" ]; then
        ssh-keygen -y -f "$DIR/config/id_ed25519" >"$DIR/config/id_ed25519.pub"
    fi
    PUBLIC_KEY=$(cat "$DIR/config/id_ed25519.pub")
    KEY_BLOB=$(printf '%s\n' "$PUBLIC_KEY" | awk '{print $2}')
}

authorize_key() {
    keys="$HOME/.ssh/authorized_keys"
    if [ -f "$keys" ] && grep -qF "$KEY_BLOB" "$keys"; then
        done_ "Muxview's key is in $keys"
        return
    fi
    line="restrict $PUBLIC_KEY"
    say ""
    say "Muxview signs in to this computer over SSH as $USER_NAME, with a key made"
    say "for it in $DIR/config. To let it, this adds one line to $keys:"
    say ""
    say "  ${DIM}$line${PLAIN}"
    say ""
    say "(restrict: commands and file transfers only, no terminal or forwarding.)"
    say "To undo it, run this installer with --uninstall, or delete that line."
    if ! ask "Add it?" y; then
        if [ "$FRESH" = 1 ]; then
            rm -f "$DIR/.env" "$DIR/config/id_ed25519" "$DIR/config/id_ed25519.pub"
            rmdir "$DIR/config" 2>/dev/null || true
            [ "$MADE_DIR" = 0 ] || rmdir "$DIR" 2>/dev/null || true
        fi
        fail "Muxview can't reach this computer without that line, so it isn't started. $keys wasn't changed."
    fi
    if [ ! -d "$HOME/.ssh" ]; then
        mkdir -m 700 "$HOME/.ssh"
    fi
    if [ ! -e "$keys" ]; then
        (umask 077 && : >"$keys")
    elif [ -s "$keys" ] && [ -n "$(tail -c 1 "$keys")" ]; then
        printf '\n' >>"$keys"
    fi
    printf '%s\n' "$line" >>"$keys"
    done_ "Added Muxview's key to $keys"
}

write_files() {
    mkdir -p "$DIR/config" "$DIR/data"
    if [ ! -f "$DIR/config/muxview.json" ]; then
        if [ "$OS" = Darwin ]; then
            name=$(scutil --get ComputerName 2>/dev/null || hostname)
        else
            name=$(hostname)
        fi
        # Quotes, backslashes and control characters out, so the name sits
        # in JSON as it is.
        name=$(printf '%s' "$name" | sed 's/[\\"]//g' | tr -d '\000-\037')
        cat >"$DIR/config/muxview.json" <<EOF
{
  "hosts": [
    {
      "id": "this",
      "name": "$name",
      "address": "host.docker.internal",
      "port": $SSH_PORT,
      "user": "$USER_NAME",
      "privateKey": "/config/id_ed25519",
      "hostKey": "$HOST_KEY"
    }
  ]
}
EOF
    fi

    TOKEN=$(env_value MUXVIEW_TOKEN)
    if [ -z "$TOKEN" ]; then
        # Easy to type on a phone: lowercase letters and digits without
        # look-alikes, in five groups of four (about 99 bits).
        TOKEN=$(LC_ALL=C tr -dc 'abcdefghjkmnpqrstuvwxyz23456789' </dev/urandom |
            head -c 20 | sed 's/..../&-/g; s/-$//')
    fi
    PORT=${MUXVIEW_PORT:-$(env_value MUXVIEW_PORT)}
    if [ -z "$PORT" ]; then
        PORT=8080
        while port_taken "$PORT"; do
            PORT=$((PORT + 1))
            [ "$PORT" -le 8099 ] || fail "Ports 8080 to 8099 are all taken here. Pick one with MUXVIEW_PORT, such as: curl -fsSL $INSTALL_URL | MUXVIEW_PORT=9090 sh"
        done
    fi
    # The server must read the key and write its data folder. On a Linux
    # Docker it runs as you. A Mac's Docker, Docker Desktop on Linux and
    # rootless Docker share the folder as you whatever the container's user
    # is, and Docker Desktop may show the files as root's inside, so there it
    # runs as the container's root, which is not this computer's.
    run_as="$(id -u):$(id -g)"
    if [ "$OS" = Darwin ]; then
        run_as=0:0
    else
        case "$(docker_ info --format '{{.SecurityOptions}} {{.OperatingSystem}}' 2>/dev/null)" in
            *rootless* | *"Docker Desktop"*) run_as=0:0 ;;
        esac
    fi
    IMAGE=${MUXVIEW_IMAGE:-$(env_value MUXVIEW_IMAGE)}
    IMAGE=${IMAGE:-$IMAGE_DEFAULT}
    (
        umask 077
        cat >"$DIR/.env" <<EOF
$ENV_HEADER
MUXVIEW_IMAGE=$IMAGE
MUXVIEW_TOKEN=$TOKEN
MUXVIEW_PORT=$PORT
MUXVIEW_SSH_PORT=$SSH_PORT
MUXVIEW_USER=$run_as
EOF
    )
    cat >"$DIR/compose.yaml" <<'EOF'
# Muxview web, written by its installer
# (https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh):
# run it again to update, or with --uninstall to remove Muxview. The
# settings are in .env, the hosts in config/muxview.json.
name: muxview
services:
  web:
    image: ${MUXVIEW_IMAGE}
    user: ${MUXVIEW_USER}
    environment:
      MUXVIEW_TOKEN: ${MUXVIEW_TOKEN}
    volumes:
      - ./config:/config:ro
      - ./data:/data
    ports:
      # This computer only. For your phone, see "Use it from elsewhere" in
      # Muxview's web/README.md.
      - 127.0.0.1:${MUXVIEW_PORT}:8080
    extra_hosts:
      # This computer, which the server reaches over SSH.
      - host.docker.internal:host-gateway
    restart: unless-stopped
EOF
}

start() {
    step "Starting Muxview…"
    if ! dc pull; then
        docker_ image inspect "$IMAGE" >/dev/null 2>&1 ||
            fail "Couldn't download Muxview's image ($IMAGE); Docker's words are above. Check the connection, then run this again."
        say "${DIM}Couldn't download the newest image; starting the one already here.${PLAIN}"
    fi
    # A new container each run: the server reads the hosts file as it starts.
    dc up -d --force-recreate --remove-orphans || fail "Muxview didn't start; Docker's words are above."
    tries=0
    until curl -fs -o /dev/null --max-time 2 "http://127.0.0.1:$PORT/api/me"; do
        tries=$((tries + 1))
        if [ "$tries" -ge 30 ]; then
            dc logs --tail 30 web >&2 || true
            fail "Muxview didn't answer on port $PORT. Its log is above."
        fi
        sleep 1
    done
    done_ "Muxview answers on http://127.0.0.1:$PORT"
}

# Asks the server to reach this computer, as the page does when it opens.
check_host() {
    grep -q '"id": *"this"' "$DIR/config/muxview.json" || return 0
    reply=$(curl -s --max-time 60 -H "Authorization: Bearer $TOKEN" \
        "http://127.0.0.1:$PORT/api/hosts/this/agents" || true)
    case $reply in
        *'"homes"'*)
            done_ "Muxview signed in to this computer over SSH"
            HERDR=$(printf '%s' "$reply" | json_string herdr)
            AGENTS=$(printf '%s' "$reply" | tr '{' '\n' |
                sed -n 's/.*"name":"\([^"]*\)".*"path".*/\1/p' | paste -sd, - | sed 's/,/, /g')
            ;;
        *)
            message=$(printf '%s' "$reply" | json_string error)
            say "${RED}Muxview couldn't reach this computer over SSH: ${message:-no answer}${PLAIN}"
            if [ "$OS" = Darwin ]; then
                say "Check that Remote Login lets your account in: System Settings → General → Sharing → Remote Login (ⓘ)."
            else
                subnet=$(docker_ network inspect muxview_default \
                    --format '{{range .IPAM.Config}}{{.Subnet}} {{end}}' 2>/dev/null | awk '{print $1}')
                say "A firewall may keep Muxview's container away from port $SSH_PORT. Allow"
                say "port $SSH_PORT from its Docker network${subnet:+ ($subnet)}; with ufw:"
                say "  sudo ufw allow from ${subnet:-<that network>} to any port $SSH_PORT proto tcp"
                say "then run this installer again."
            fi
            ;;
    esac
}

summary() {
    say ""
    step "Muxview is running."
    say ""
    say "  Open:           ${BOLD}http://127.0.0.1:$PORT${PLAIN}"
    say "  Sign-in token:  ${BOLD}$TOKEN${PLAIN}"
    say ""
    if [ -n "${AGENTS:-}" ]; then
        say "  Agents found here: $AGENTS"
    elif [ -n "${HERDR:-}" ]; then
        say "  No agents' folders here yet (~/.claude, ~/.codex, ~/.grok, ~/.gemini/antigravity-cli)."
    fi
    case ${HERDR:-} in
        missing)
            say "  Herdr isn't installed here. Without it the page shows the agents' history;"
            say "  to follow, answer and start sessions, install Herdr: https://github.com/herdrdev/herdr"
            ;;
        stopped)
            say "  Herdr is installed but not running; start it to follow and answer sessions."
            ;;
    esac
    say ""
    say "  The page is on this computer only. To open it from your phone or away"
    say "  from home, put it on your tailnet with Tailscale: $GUIDE"
    say ""
    say "  ${DIM}Files: $DIR (hosts in config/muxview.json, settings in .env)${PLAIN}"
    say "  ${DIM}Update, or apply changes to the hosts: $(again)${PLAIN}"
    say "  ${DIM}Remove: $(again --uninstall)${PLAIN}"
    if at_desk && { [ "$OS" = Darwin ] || command -v xdg-open >/dev/null 2>&1; }; then
        say ""
        if [ "$OS" = Darwin ] && printf '%s' "$TOKEN" | pbcopy 2>/dev/null; then
            say "  Opening the page; the token is on the clipboard, ready to paste."
        else
            say "  Opening the page."
        fi
        open_page "http://127.0.0.1:$PORT"
    fi
}

uninstall() {
    ours || fail "$DIR doesn't hold Muxview's installer files, so nothing was removed."
    step "Removing Muxview web"
    say "This stops Muxview and removes its container and image, takes its key out"
    say "of ~/.ssh/authorized_keys, and deletes its files in $DIR:"
    say "the hosts file, its key, settings, sign-ins and saved drafts."
    extra=
    for file in "$DIR"/config/* "$DIR"/config/.[!.]*; do
        [ -e "$file" ] || continue
        case ${file##*/} in
            id_ed25519 | id_ed25519.pub | muxview.json) ;;
            *) extra="$extra ${file##*/}" ;;
        esac
    done
    if [ -n "$extra" ]; then
        say "It also deletes what you added to $DIR/config:$extra"
    fi
    ask "Go on?" n || fail "Nothing was removed."
    if [ -f "$DIR/compose.yaml" ]; then
        if ! command -v docker >/dev/null 2>&1; then
            say "Docker isn't on this computer any more, so there is no container to stop."
        elif dc down --volumes --rmi all 2>/dev/null; then
            done_ "Stopped Muxview and removed its container and image"
        elif dc down --volumes; then
            done_ "Stopped Muxview and removed its container; its image is still in Docker"
        else
            fail "Couldn't reach Docker to stop Muxview. Start Docker, then run this again; nothing was removed."
        fi
    fi
    keys="$HOME/.ssh/authorized_keys"
    if [ -f "$DIR/config/id_ed25519.pub" ] && [ -f "$keys" ]; then
        blob=$(awk '{print $2}' "$DIR/config/id_ed25519.pub")
        if [ -n "$blob" ] && grep -qF "$blob" "$keys"; then
            kept=$(mktemp)
            grep -vF "$blob" "$keys" >"$kept" || true
            # Written back in place, so the file keeps its owner and mode.
            cat "$kept" >"$keys"
            rm -f "$kept"
            done_ "Took Muxview's key out of $keys"
        fi
    fi
    rm -f "$DIR/compose.yaml" "$DIR/.env"
    rm -rf "$DIR/config" "$DIR/data"
    if rmdir "$DIR" 2>/dev/null; then
        done_ "Deleted $DIR"
    else
        done_ "Deleted Muxview's files from $DIR, and left the files it didn't write"
    fi
}

main() {
    YES=0
    UNINSTALL=0
    for arg in "$@"; do
        case $arg in
            --uninstall) UNINSTALL=1 ;;
            --yes | -y) YES=1 ;;
            --help | -h)
                if [ -f "$0" ]; then
                    sed -n '2,/^$/p' "$0" | sed 's/^# \{0,1\}//'
                else
                    say "See https://github.com/Local1stDotApp/muxview/blob/main/web/README.md#run-it"
                fi
                exit 0
                ;;
            *) fail "Unknown option: $arg (try --help)" ;;
        esac
    done
    OS=$(uname -s)
    case $OS in
        Darwin | Linux) ;;
        *) fail "This installer runs on macOS and Linux." ;;
    esac
    [ -n "${HOME:-}" ] || fail "HOME isn't set."
    DIR=${MUXVIEW_DIR:-$HOME/.muxview}
    USER_NAME=$(id -un)
    command -v curl >/dev/null 2>&1 || fail "This needs curl."

    if [ "$UNINSTALL" = 1 ]; then
        SUDO=
        if command -v docker >/dev/null 2>&1 && ! docker info >/dev/null 2>&1 &&
            [ "$OS" = Linux ] && command -v sudo >/dev/null 2>&1; then
            SUDO=1
        fi
        uninstall
        return
    fi

    if [ -d "$DIR" ] && ! ours && [ -n "$(ls -A "$DIR" 2>/dev/null)" ]; then
        fail "$DIR already holds other files. Set MUXVIEW_DIR to a new or empty folder."
    fi
    SSH_PORT=${MUXVIEW_SSH_PORT:-$(env_value MUXVIEW_SSH_PORT)}
    SSH_PORT=${SSH_PORT:-22}

    step "Muxview web"
    say "${DIM}The coding agents on this computer, in a browser. Files go to $DIR.${PLAIN}"
    say ""
    find_docker
    find_ssh
    # The .env's first line marks the folder as this installer's from here
    # on, so a run that stops halfway can be run again or removed.
    FRESH=0
    ours || FRESH=1
    MADE_DIR=0
    [ -d "$DIR" ] || MADE_DIR=1
    mkdir -p "$DIR/config"
    chmod 700 "$DIR"
    if [ "$FRESH" = 1 ]; then
        (umask 077 && printf '%s\n' "$ENV_HEADER" >"$DIR/.env")
    fi
    make_key
    authorize_key
    write_files
    start
    check_host
    summary
}

main "$@"
