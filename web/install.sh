#!/bin/sh
# Muxview web on this computer, in one go:
#
#   curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh
#
# It runs the published image (ghcr.io/local1stdotapp/muxview-web) with
# Docker, and lets it sign in to this computer over SSH with a key of its
# own. If they're missing, it offers to install Herdr and the coding agents
# on this computer itself (not in Docker), each with its own installer.
# Everything it writes is in ~/.muxview, except what it asks about first: a
# line in ~/.ssh/authorized_keys, a PATH line, and on a Mac a LaunchAgent
# that starts Herdr at login. The agents' installers write where they always
# do, and some add lines to your shell's startup files. To open the page
# from your phone, see "Use it from elsewhere" in web/README.md.
#
# Run it again to update, or to apply changes to the hosts file. Options
# (after `sh -s --` when piped):
#   --uninstall   stop Muxview and remove what this script set up
#   --yes         answer yes to the script's questions
# Environment (before `sh` when piped: ... | MUXVIEW_PORT=9090 sh):
# MUXVIEW_DIR (default ~/.muxview), MUXVIEW_PORT (default 8080, or the next
# free one), MUXVIEW_SSH_PORT (default 22), MUXVIEW_AGENTS (agents to install
# without asking, such as claude,codex; or all, or none), MUXVIEW_IMAGE. The port,
# SSH port and image are remembered; give MUXVIEW_DIR again on every run.

set -eu

IMAGE_DEFAULT=ghcr.io/local1stdotapp/muxview-web:latest
INSTALL_URL=https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh
GUIDE=https://github.com/Local1stDotApp/muxview/blob/main/web/README.md#use-it-from-elsewhere
KEY_COMMENT=muxview-web
HERDR_INSTALLER='curl -fsSL https://herdr.dev/install.sh | sh'
AGENTS='claude codex grok agy'
PATH_MARK="# Added by Muxview's installer: where Herdr and the agents are installed."
HERDR_LABEL=app.local1st.muxview.herdr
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
    need_tty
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

need_tty() {
    (: </dev/tty) 2>/dev/null ||
        fail "This needs an answer, but there is no terminal to ask on. Run it in a terminal, or with --yes (sh -s -- --yes through a pipe)."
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

# Where a command is, looking where Muxview looks for it over SSH (its
# AgentShell's PATH): a command found here is one the page can start.
found() {
    (
        PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"
        command -v "$1"
    ) 2>/dev/null || true
}

agent_name() {
    case $1 in
        claude) printf 'Claude Code' ;;
        codex) printf 'Codex' ;;
        grok) printf 'Grok Build' ;;
        agy) printf 'Antigravity CLI' ;;
    esac
}

# ", a, b, c" as "a, b and c".
and_list() {
    list=${1#, }
    case $list in
        *", "*) printf '%s and %s' "${list%, *}" "${list##*, }" ;;
        *) printf '%s' "$list" ;;
    esac
}

# Each agent's own installer, as its documentation gives it.
agent_installer() {
    case $1 in
        claude) printf '%s' 'curl -fsSL https://claude.ai/install.sh | bash' ;;
        codex) printf '%s' 'curl -fsSL https://chatgpt.com/codex/install.sh | sh' ;;
        grok) printf '%s' 'curl -fsSL https://x.ai/cli/install.sh | bash' ;;
        agy) printf '%s' 'curl -fsSL https://antigravity.google/cli/install.sh | bash' ;;
    esac
}

# Runs an installer as you. With ~/.local/bin on its PATH, each puts its
# command there, beside the others, where Muxview looks; Codex's asks
# nothing (it would offer to start Codex). Its input is not this script's:
# through curl | sh, that is the rest of this script.
run_installer() {
    say "${DIM}\$ $1${PLAIN}"
    mkdir -p "$HOME/.local/bin"
    env PATH="$HOME/.local/bin:$PATH" CODEX_NON_INTERACTIVE=1 sh -c "$1" </dev/null || true
}

# Which agents to install: MUXVIEW_AGENTS when set; otherwise, when none is
# here yet, asked (Return takes Claude Code).
choose_agents() {
    WANTED=
    if [ -n "${MUXVIEW_AGENTS:-}" ]; then
        picks=$MUXVIEW_AGENTS
    elif [ -n "$HAVE_AGENT" ]; then
        return 0
    elif [ "$YES" = 1 ]; then
        picks=claude
    else
        need_tty
        say ""
        say "No coding agent is installed here yet. Which should this install? Each one"
        say "comes from its own installer and runs on this computer, as you. Some of"
        say "those installers also add lines to your shell's startup files."
        say "  1  Claude Code    2  Codex    3  Grok Build    4  Antigravity CLI"
        printf '%s' "Numbers, separated by spaces, or 0 for none [1]: "
        read -r picks </dev/tty || picks=
        picks=${picks:-1}
    fi
    for pick in $(printf '%s' "$picks" | tr ',' ' '); do
        case $pick in
            all) ids=$AGENTS ;;
            1 | claude) ids=claude ;;
            2 | codex) ids=codex ;;
            3 | grok) ids=grok ;;
            4 | agy) ids=agy ;;
            *) ids= ;;
        esac
        for id in $ids; do
            case " $WANTED " in *" $id "*) continue ;; esac
            if [ -z "$(found "$id")" ]; then
                WANTED="$WANTED $id"
            fi
        done
    done
}

# The file a new terminal reads for PATH, split by shell as Homebrew's and
# Codex's installers split it.
profile_file() {
    case "$OS:${SHELL##*/}" in
        Darwin:zsh) printf '%s' "$HOME/.zprofile" ;;
        Darwin:bash) printf '%s' "$HOME/.bash_profile" ;;
        Linux:zsh) printf '%s' "$HOME/.zshrc" ;;
        Linux:bash) printf '%s' "$HOME/.bashrc" ;;
        *) printf '%s' "$HOME/.profile" ;;
    esac
}

# Whether the profile already puts ~/.local/bin on the PATH: this
# installer's line, yours, or an agent installer's.
path_in_profile() {
    grep -Eqs "^[^#]*PATH=.*(\\\$HOME|\\\$\\{HOME\\}|~|$HOME)/\\.local/bin" "$(profile_file)"
}

# How a new terminal runs a command: by its name when its folder is on the
# PATH there, else by its path.
command_word() {
    where=$(found "$1")
    case ":$ORIG_PATH:" in
        *":${where%/*}:"*)
            printf '%s' "$1"
            return 0
            ;;
    esac
    if [ "${where%/*}" = "$HOME/.local/bin" ] && path_in_profile; then
        printf '%s' "$1"
        return 0
    fi
    case $where in
        "$HOME"/*) printf '%s' "~${where#"$HOME"}" ;;
        *) printf '%s' "$where" ;;
    esac
}

# A terminal finds what the installers put in ~/.local/bin only if that
# folder is on its PATH; Muxview looks there either way.
add_path_line() {
    case ":$ORIG_PATH:" in *":$HOME/.local/bin:"*) return 0 ;; esac
    there=
    for command in herdr $AGENTS; do
        if [ -e "$HOME/.local/bin/$command" ]; then there="$there, $command"; fi
    done
    [ -n "$there" ] || return 0
    profile=$(profile_file)
    if path_in_profile; then return 0; fi
    say ""
    say "Your terminal doesn't search ~/.local/bin, which holds ${there#, }."
    say "For new terminals to find them, this adds two lines to $profile:"
    say "  $PATH_MARK"
    # Shown as written: the terminal expands it.
    # shellcheck disable=SC2016
    say '  export PATH="$HOME/.local/bin:$PATH"'
    say "To undo it, delete those lines; --uninstall leaves them."
    if ask "Add them?" y; then
        if [ -s "$profile" ] && [ -n "$(tail -c 1 "$profile")" ]; then
            printf '\n' >>"$profile"
        fi
        # Written as it is: the terminal expands it.
        # shellcheck disable=SC2016
        printf '%s\n%s\n' "$PATH_MARK" 'export PATH="$HOME/.local/bin:$PATH"' >>"$profile"
        done_ "Added ~/.local/bin to your PATH in $profile"
    fi
}

# Herdr and the agents' CLIs run on this computer itself, as you, where the
# page reaches them over SSH; not in Docker.
find_tools() {
    MUX=
    if [ -n "$(found herdr)" ]; then
        MUX=Herdr
    elif [ -n "$(found hc)" ]; then
        MUX='herdr-core'
    elif [ -n "$(found rex)" ] || [ -d /Applications/Rex.app ]; then
        MUX=Rex
    fi
    if [ -n "$MUX" ]; then
        done_ "$MUX"
    else
        say ""
        say "The agents run in Herdr, a terminal that keeps them going between your desk"
        say "and the page. Without it the page shows their history only."
        if ask "Install Herdr with its own installer ($HERDR_INSTALLER)?" y; then
            run_installer "$HERDR_INSTALLER"
            if [ -n "$(found herdr)" ]; then
                MUX=Herdr
                done_ "Installed Herdr"
            else
                say "${RED}Herdr didn't install; its installer's words are above.${PLAIN}"
            fi
        fi
    fi
    HAVE_AGENT=
    for id in $AGENTS; do
        if [ -n "$(found "$id")" ]; then
            HAVE_AGENT=1
            done_ "$(agent_name "$id")"
        fi
    done
    choose_agents
    NEW_AGENTS=
    for id in $WANTED; do
        installer=$(agent_installer "$id")
        say ""
        step "Installing $(agent_name "$id")…"
        case $installer in
            *'| bash')
                if ! command -v bash >/dev/null 2>&1; then
                    say "${RED}Its installer needs bash, which isn't here.${PLAIN}"
                    continue
                fi
                ;;
        esac
        run_installer "$installer"
        if [ -n "$(found "$id")" ]; then
            NEW_AGENTS="$NEW_AGENTS $id"
            done_ "Installed $(agent_name "$id")"
        else
            say "${RED}$(agent_name "$id") didn't install; its installer's words are above.${PLAIN}"
        fi
    done
    add_path_line
}

# On a Mac an agent reaches the sign-ins kept in the keychain (Claude Code
# keeps its there) only in your login session, and a Herdr the page starts
# runs over SSH, outside it: its agents are asked to sign in again. A
# LaunchAgent starts Herdr in your session, now and at every login.
herdr_at_login() {
    if [ "$OS" != Darwin ] || [ "${HERDR:-}" != stopped ]; then
        return 0
    fi
    herdr=$(found herdr)
    plist="$HOME/Library/LaunchAgents/$HERDR_LABEL.plist"
    if [ -z "$herdr" ] || [ -e "$plist" ]; then
        return 0
    fi
    say ""
    say "On a Mac, agents reach the sign-ins in your keychain, such as Claude Code's,"
    say "only when Herdr started in your login session; the page starts it over SSH,"
    say "outside it. To start Herdr in your session now and at every login, this adds"
    say "$plist, which runs \`herdr server\`."
    say "To undo it, run this installer with --uninstall, or delete that file."
    ask "Start Herdr at login?" y || return 0
    login_shell=$(dscl . -read "/Users/$USER_NAME" UserShell 2>/dev/null | awk '{print $2}')
    login_shell=${login_shell:-/bin/zsh}
    # The login shell gives the server, and so its terminals, your PATH, as
    # at your desk; a running server is left alone.
    script=$(printf '%s' "export PATH=\"\$HOME/bin:/opt/homebrew/bin:/usr/local/bin:\$PATH:\$HOME/.local/bin\"; '$herdr' agent list >/dev/null 2>&1 || exec '$herdr' server" |
        sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g')
    mkdir -p "$HOME/Library/LaunchAgents"
    cat >"$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$HERDR_LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>$login_shell</string>
    <string>-lc</string>
    <string>$script</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
EOF
    if launchctl bootstrap "gui/$(id -u)" "$plist" 2>/dev/null; then
        tries=0
        while [ "$tries" -lt 20 ]; do
            check_host quiet
            [ "${HERDR:-}" = running ] && break
            tries=$((tries + 1))
            sleep 0.5
        done
        if [ "${HERDR:-}" = running ]; then
            done_ "Herdr runs in your login session, and starts at every login"
        else
            done_ "Herdr starts at every login; it didn't answer just now"
        fi
    else
        done_ "Herdr starts at your next login"
    fi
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

# Whether OpenSSH's own tools are here: the key and the host key need them.
ssh_tools() {
    command -v ssh-keygen >/dev/null 2>&1 && command -v ssh-keyscan >/dev/null 2>&1
}

find_ssh() {
    if ssh_tools; then
        why="no SSH server answers on port $SSH_PORT"
    elif [ "$OS" = Linux ]; then
        # Installing the server brings them along.
        why="OpenSSH isn't installed here"
    else
        fail "This needs OpenSSH's ssh-keygen and ssh-keyscan."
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
        else
            say "Muxview reaches this computer over SSH, and $why."
            say "An SSH server lets the accounts on this computer sign in over the network;"
            say "it starts now and at every boot. To undo that: sudo systemctl disable --now ssh"
            say "(sshd on Fedora)."
            if ssh_tools && { [ -x /usr/sbin/sshd ] || command -v sshd >/dev/null 2>&1; }; then
                ask "Start OpenSSH's server (sudo systemctl enable --now ssh)?" y ||
                    fail "Start OpenSSH's server, then run this again."
                sudo systemctl enable --now ssh 2>/dev/null || sudo systemctl enable --now sshd 2>/dev/null || true
            elif command -v apt-get >/dev/null 2>&1 &&
                ask "Install and start OpenSSH's server (sudo apt-get install openssh-server)?" y; then
                sudo apt-get update -qq && sudo apt-get install -y -qq openssh-server
                sudo systemctl enable --now ssh 2>/dev/null || sudo systemctl enable --now sshd 2>/dev/null || true
            elif command -v dnf >/dev/null 2>&1 &&
                ask "Install and start OpenSSH (sudo dnf install openssh-clients openssh-server)?" y; then
                sudo dnf install -y -q openssh-clients openssh-server
                sudo systemctl enable --now sshd
            else
                fail "Install and start OpenSSH's server, then run this again."
            fi
        fi
        ssh_tools || fail "This needs OpenSSH's ssh-keygen and ssh-keyscan (the openssh-client package)."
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
# With "quiet", only reads what it found: Herdr's state, the agents ready.
check_host() {
    grep -qs '"id": *"this"' "$DIR/config/muxview.json" || return 0
    reply=$(curl -s --max-time 60 -H "Authorization: Bearer $TOKEN" \
        "http://127.0.0.1:$PORT/api/hosts/this/agents" || true)
    case $reply in
        *'"homes"'*)
            [ "${1:-}" = quiet ] || done_ "Muxview signed in to this computer over SSH"
            HOST_OK=1
            HERDR=$(printf '%s' "$reply" | json_string herdr)
            # The agents the page lists: those whose folder is here.
            LISTED=$(printf '%s' "$reply" | tr '{' '\n' |
                sed -n 's/.*"kind":"\([^"]*\)".*"path".*/\1/p' | tr '\n' ' ')
            # An agent whose folder is here and whose command the page finds.
            READY=$(printf '%s' "$reply" | tr '{' '\n' |
                sed -n 's/.*"name":"\([^"]*\)".*"installed":true.*/\1/p' | paste -sd, - | sed 's/,/, /g')
            UNSEEN=$(printf '%s' "$reply" | tr '{' '\n' |
                sed -n 's/.*"kind":"\([^"]*\)".*"installed":false.*/\1/p' | tr '\n' ' ')
            ;;
        *)
            [ "${1:-}" != quiet ] || return 0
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
    if [ "${HOST_OK:-0}" = 1 ]; then
        step "Muxview is running."
    else
        step "Muxview is running, but can't reach this computer yet; see above."
    fi
    say ""
    say "  Open:           ${BOLD}http://127.0.0.1:$PORT${PLAIN}"
    say "  Sign-in token:  ${BOLD}$TOKEN${PLAIN}"
    say ""
    if [ -n "${READY:-}" ]; then
        say "  Agents ready:   $READY"
    fi
    # Each agent asks you to sign in on its first run, at a terminal. The
    # page lists one once its folder is there, which some make only then.
    first=
    later=
    for id in $AGENTS; do
        if [ -n "$(found "$id")" ]; then
            first="$first, $(command_word "$id")"
            case " ${LISTED:-} " in
                *" $id "*) ;;
                *) [ "${HOST_OK:-0}" != 1 ] || later="$later, $(agent_name "$id")" ;;
            esac
        fi
    done
    if [ -n "$first" ]; then
        say "  Sign in once:   run ${BOLD}${first#, }${PLAIN} in a new terminal,"
        say "                  if you haven't yet."
        case $later in
            "") ;;
            *", "*", "*) say "                  The page lists $(and_list "$later") after their first run." ;;
            *) say "                  The page lists $(and_list "$later") after its first run." ;;
        esac
    elif [ -z "$(found claude)$(found codex)$(found grok)$(found agy)" ]; then
        say "  No coding agent is installed here; Muxview shows Claude Code, Codex,"
        say "  Grok Build and the Antigravity CLI."
    fi
    # Here, but not where the page looks over SSH (its login shell's PATH,
    # ~/.local/bin, /opt/homebrew/bin and the like): a link puts it there.
    for id in ${UNSEEN:-}; do
        where=$(found "$id")
        if [ -n "$where" ]; then
            say "  The page doesn't find $(agent_name "$id") at $where. To link it where it looks:"
            say "    mkdir -p ~/.local/bin && ln -s '$where' ~/.local/bin/"
        fi
    done
    herdr_word=
    if [ -n "$(found herdr)" ]; then
        herdr_word=$(command_word herdr)
    fi
    case ${HERDR:-} in
        missing)
            say "  Without Herdr the page shows the agents' history only. To add it:"
            say "    $HERDR_INSTALLER"
            ;;
        stopped)
            if [ "$OS" = Darwin ] && [ -n "$herdr_word" ]; then
                say "  Start Herdr at your desk first: run ${BOLD}$herdr_word${PLAIN} in a new terminal. Agents"
                say "  in a Herdr the page starts over SSH can't use the sign-ins in your keychain."
            else
                say "  Herdr starts when you start a session on the page."
            fi
            ;;
    esac
    if [ -n "$herdr_word" ] && { [ "${HERDR:-}" = running ] || { [ "${HERDR:-}" = stopped ] && [ "$OS" != Darwin ]; }; }; then
        say "  At your desk, run ${BOLD}$herdr_word${PLAIN} in a new terminal to see the same agents."
    fi
    say ""
    say "  The page is on this computer only. To open it from your phone or away"
    say "  from home, put it on your tailnet with Tailscale: $GUIDE"
    say ""
    say "  ${DIM}Files: $DIR (hosts in config/muxview.json, settings in .env)${PLAIN}"
    say "  ${DIM}Update, or apply changes to the hosts: $(again)${PLAIN}"
    say "  ${DIM}Remove: $(again --uninstall)${PLAIN}"
    if [ "${HOST_OK:-0}" = 1 ] && at_desk && { [ "$OS" = Darwin ] || command -v xdg-open >/dev/null 2>&1; }; then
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
    plist="$HOME/Library/LaunchAgents/$HERDR_LABEL.plist"
    say "This stops Muxview and removes its container and image, takes its key out"
    say "of ~/.ssh/authorized_keys, and deletes its files in $DIR:"
    say "the hosts file, its key, settings, sign-ins and saved drafts."
    if [ -e "$plist" ]; then
        say "It also removes $plist, so Herdr no longer starts at login."
    fi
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
    if [ -e "$plist" ]; then
        # Not booted out: that would stop Herdr and every agent in it now.
        rm -f "$plist"
        done_ "Herdr no longer starts at login; a Herdr running now keeps running"
    fi
    rm -f "$DIR/compose.yaml" "$DIR/.env"
    rm -rf "$DIR/config" "$DIR/data"
    if rmdir "$DIR" 2>/dev/null; then
        done_ "Deleted $DIR"
    else
        done_ "Deleted Muxview's files from $DIR, and left the files it didn't write"
    fi
    left=
    for command in herdr $AGENTS; do
        if [ -n "$(found "$command")" ]; then
            if [ "$command" = herdr ]; then left="$left, Herdr"; else left="$left, $(agent_name "$command")"; fi
        fi
    done
    if [ -z "$left" ]; then
        return 0
    fi
    case $left in
        *", "*", "*) verb=stay ;;
        *) verb=stays ;;
    esac
    if grep -qsF "$PATH_MARK" "$(profile_file)"; then
        say "$(and_list "$left") $verb installed, and so do the PATH lines in $(profile_file)."
    else
        say "$(and_list "$left") $verb installed."
    fi
}

main() {
    ORIG_PATH=$PATH
    YES=0
    UNINSTALL=0
    for arg in "$@"; do
        case $arg in
            --uninstall) UNINSTALL=1 ;;
            --yes | -y) YES=1 ;;
            --help | -h)
                if [ -f "$0" ] && sed -n 2p "$0" 2>/dev/null | grep -q '^# Muxview web on this computer'; then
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
    command -v curl >/dev/null 2>&1 || fail "This needs curl (on Debian or Ubuntu: sudo apt install curl)."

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
    find_tools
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
    HOST_OK=0
    check_host
    herdr_at_login
    summary
}

main "$@"
