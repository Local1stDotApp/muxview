import Foundation

/// A coding agent whose home folder XFiles opens as an app instead of a tree
/// of files.
public enum AgentKind: String, CaseIterable, Sendable, Codable {
    case claude
    case codex
    /// xAI's Grok Build CLI (`grok`).
    case grok
    /// Google's Antigravity CLI (`agy`).
    case agy

    /// The agent's own folder, relative to the login's home directory. The
    /// Antigravity CLI keeps its own inside `~/.gemini`, which it shares
    /// with Google's other tools.
    public var folderName: String {
        switch self {
        case .claude: return ".claude"
        case .codex: return ".codex"
        case .grok: return ".grok"
        case .agy: return ".gemini/antigravity-cli"
        }
    }

    /// The folder's own name, the last part of `folderName`.
    public var folderLeafName: String { (folderName as NSString).lastPathComponent }

    /// Product name; not translated.
    public var displayName: String {
        switch self {
        case .claude: return "Claude Code"
        case .codex: return "Codex"
        case .grok: return "Grok Build"
        case .agy: return "Antigravity CLI"
        }
    }

    /// Who speaks in a conversation; not translated.
    public var speakerName: String {
        switch self {
        case .claude: return "Claude"
        case .codex: return "Codex"
        case .grok: return "Grok"
        case .agy: return "Antigravity"
        }
    }

    /// `herdr agent start --kind`, and the label Herdr reports for a pane.
    public var herdrKind: String { rawValue }

    /// The source name the agent's Herdr integration hook reports a session
    /// under; Herdr takes a session only from it.
    public var herdrSource: String {
        self == .agy ? "herdr:antigravity_cli" : "herdr:" + herdrKind
    }

    /// The command that starts the agent.
    public var binaryName: String { rawValue }

    /// Folders that hold session logs, as a glob under the home folder.
    /// Claude Code keeps one folder per project; Codex one per day; Grok one
    /// per session inside one per working folder; the Antigravity CLI one
    /// per conversation.
    var sessionDirGlob: String {
        switch self {
        case .claude: return "projects/*/"
        case .codex: return "sessions/*/*/*/"
        case .grok: return "sessions/*/*/"
        case .agy: return "brain/*/.system_generated/logs/"
        }
    }

    /// The log file in each of those folders, as a glob: every `.jsonl` for
    /// Claude Code and Codex, the one conversation file for Grok and the
    /// Antigravity CLI (their folders also hold event logs).
    var sessionFileGlob: String {
        switch self {
        case .claude, .codex: return "*.jsonl"
        case .grok: return "chat_history.jsonl"
        case .agy: return "transcript_full.jsonl"
        }
    }

    /// The agent's own instructions file in its home folder.
    public var instructionsFileName: String {
        switch self {
        case .claude: return "CLAUDE.md"
        case .codex, .grok: return "AGENTS.md"
        case .agy: return "GEMINI.md"
        }
    }

    /// Where the instructions file is, for the agent at `home`. The
    /// Antigravity CLI reads `~/.gemini/GEMINI.md`, next to its folder, as
    /// the Antigravity app does.
    public func instructionsPath(home: String) -> String {
        let folder = self == .agy ? (home as NSString).deletingLastPathComponent : home
        return (folder as NSString).appendingPathComponent(instructionsFileName)
    }

    public var settingsFileName: String {
        switch self {
        case .claude, .agy: return "settings.json"
        case .codex, .grok: return "config.toml"
        }
    }

    /// Whether a new session takes its id from XFiles at start
    /// (`--session-id`), so its log is known before it is written. Codex and
    /// the Antigravity CLI pick their own.
    public var takesSessionId: Bool { self == .claude || self == .grok }

    /// The kind whose folder is named `name`, the folder's own name (not a
    /// path). A cheap first check; `AgentAppStore.kind(ofFolder:conn:)` says
    /// whether the folder at that path is the agent's.
    public static func kind(forFolderName name: String) -> AgentKind? {
        allCases.first { $0.folderLeafName == name }
    }
}

/// Where an agent lives on one server.
public struct AgentHome: Equatable, Sendable, Hashable {
    public let kind: AgentKind
    /// Absolute path of the folder, e.g. `/home/dev/.claude`.
    public let path: String
    /// Whether the agent's command is on PATH, so a new session can start.
    public let binaryInstalled: Bool

    public init(kind: AgentKind, path: String, binaryInstalled: Bool) {
        self.kind = kind
        self.path = path
        self.binaryInstalled = binaryInstalled
    }
}

/// What the agent check found on a server.
public struct AgentServer: Equatable, Sendable {
    /// The agents' folders.
    public let homes: [AgentHome]
    /// Rex is installed, so its terminals' agents can be reached without
    /// Herdr.
    public let rex: Bool

    public init(homes: [AgentHome], rex: Bool) {
        self.homes = homes
        self.rex = rex
    }
}

/// One `exec` that finds the agents' folders on a server, and Rex.
public enum AgentProbe {
    public static let doneMarker = "xf-done"
    static let rexMarker = "xf-rex"

    public static func command() -> String {
        // `kind:folder` pairs; a folder never holds a colon or a space.
        let pairs = AgentKind.allCases.map { "\($0.rawValue):\($0.folderName)" }.joined(separator: " ")
        // A new session starts in a Herdr pane, which runs the person's
        // interactive shell. Tools installed through nvm or a line in .zshrc
        // are only on that shell's PATH, so it is asked too (for at most a
        // few seconds: an rc file may start something that never returns).
        let has = #"has() { command -v "$1" >/dev/null 2>&1 && return 0; "#
            + #"${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; "#
            + #"(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; "#
            + #"wait $p; r=$?; kill $k 2>/dev/null; return $r; }"#
        return AgentShell.login([
            has,
            #"for p in \#(pairs); do a=${p%%:*}; d=${p#*:}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done"#,
            Rex.resolve,
            #"[ -n "$rx" ] && echo \#(rexMarker)"#,
            "echo \(doneMarker)",
        ])
    }

    /// The folders and Rex, or nil as `parse` says.
    public static func parseServer(_ output: String) -> AgentServer? {
        guard let homes = parse(output) else { return nil }
        let rex = output.split(whereSeparator: \.isNewline).contains { $0.trimmingCharacters(in: .whitespaces) == rexMarker }
        return AgentServer(homes: homes, rex: rex)
    }

    /// Nil when the output never reached the end marker (a failed exec must
    /// not read as "no agents here").
    public static func parse(_ output: String) -> [AgentHome]? {
        var paths: [AgentKind: String] = [:]
        var binaries: Set<AgentKind> = []
        var complete = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line == doneMarker {
                complete = true
            } else if line.hasPrefix("xf-agent ") {
                let rest = line.dropFirst("xf-agent ".count)
                guard let space = rest.firstIndex(of: " "),
                      let kind = AgentKind(rawValue: String(rest[..<space]))
                else { continue }
                let path = rest[rest.index(after: space)...].trimmingCharacters(in: .whitespaces)
                if path.hasPrefix("/") { paths[kind] = path }
            } else if line.hasPrefix("xf-bin ") {
                if let kind = AgentKind(rawValue: String(line.dropFirst("xf-bin ".count))) {
                    binaries.insert(kind)
                }
            }
        }
        guard complete else { return nil }
        return AgentKind.allCases.compactMap { kind in
            paths[kind].map { AgentHome(kind: kind, path: $0, binaryInstalled: binaries.contains(kind)) }
        }
    }
}

/// How the agent screens show a path.
public enum AgentDisplay {
    /// The path between Unicode left-to-right isolate marks. A path reads left
    /// to right in every language; without them, an Arabic or Hebrew line
    /// moves the leading "~/." to its far end ("claude./~").
    public static func path(_ path: String) -> String {
        "\u{2066}" + path + "\u{2069}"
    }
}

/// Wraps a script for SSH `exec` the way the terminal attach does: the login
/// shell with the same PATH, so "found" here means the terminal finds it too.
public enum AgentShell {
    /// The PATH a login shell gets before an agent command runs; a client's
    /// terminal uses the same one, so both find the same programs. Homebrew
    /// and `~/bin` go first. The per-user install dirs go last: Herdr's
    /// installer and the Zellij release tarball land in `~/.local/bin`,
    /// `cargo install` in `~/.cargo/bin`, and a login shell often adds those
    /// only from `.bashrc`, which `sh -lc` never reads. Appending fills that
    /// gap without shadowing what the profile set up.
    public static let pathExport =
        #"export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin""#

    static func quote(_ text: String) -> String {
        // Literal: by default Foundation compares composed characters, and an
        // apostrophe followed by a combining mark would not match, ending the quote early.
        "'" + text.replacingOccurrences(of: "'", with: "'\\''", options: .literal) + "'"
    }

    static func login(_ lines: [String]) -> String {
        let script = ([pathExport] + lines).joined(separator: "; ")
        return "exec ${SHELL:-/bin/sh} -lc \(quote(script))"
    }

    /// For scripts that only read files with `find`, `awk` and `head`: plain
    /// POSIX `sh`, whatever the login shell. zsh, a common login shell, stops
    /// a whole script when a `for` loop's glob matches nothing.
    static func posix(_ lines: [String]) -> String {
        "exec /bin/sh -c \(quote(lines.joined(separator: "; ")))"
    }
}
