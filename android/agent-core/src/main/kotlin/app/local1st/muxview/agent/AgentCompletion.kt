package app.local1st.muxview.agent

import app.local1st.muxview.ffi.FfiAgentKind
import app.local1st.muxview.ffi.completionApply
import app.local1st.muxview.ffi.completionCommandItems
import app.local1st.muxview.ffi.completionFileItems
import app.local1st.muxview.ffi.completionFilesNarrowed
import app.local1st.muxview.ffi.completionLimit
import app.local1st.muxview.ffi.completionToken
import app.local1st.muxview.ffi.AgentCommand as FfiAgentCommand
import app.local1st.muxview.ffi.AgentCommandSource as FfiAgentCommandSource
import app.local1st.muxview.ffi.AgentCompletionItem as FfiAgentCompletionItem
import app.local1st.muxview.ffi.AgentCompletionItemKind as FfiAgentCompletionItemKind
import app.local1st.muxview.ffi.AgentCompletionKind as FfiAgentCompletionKind
import app.local1st.muxview.ffi.AgentCompletionToken as FfiAgentCompletionToken

/**
 * Completion in the message box, as the CLIs complete what is typed into
 * their own: `/` at the start of a message offers the agent's commands, and
 * `@` before a word offers files and folders in the session's folder.
 * spec/completion/cases.json holds the samples every client runs.
 *
 * The CLI's own box is never typed into to ask it: the person's half-typed
 * words would show at the desk, and every key would cost a round trip. The
 * candidates come from where the CLI takes them: its built-in list
 * (spec/completion/commands.json) and the files on the server.
 *
 * Positions are UTF-16 offsets, as Android's text fields, iOS's `NSRange`
 * and the web page count them. The completing is Muxview's Rust core
 * (`AgentCompletion`).
 */
object AgentCompletion {
    /** The most rows a list shows; a longer word narrows it. */
    val LIMIT: Int by lazy { completionLimit() }

    /**
     * The word at [cursor] that would complete, or null. A command is the
     * first word of a message that starts with `/`, while the cursor is in
     * it; a file is a word that starts with `@`, from just after the `@`.
     */
    fun token(text: String, cursor: Int): AgentCompletionToken? = completionToken(text, cursor)?.toToken()

    /** The commands that match [query], best first. */
    fun commandItems(commands: List<AgentCommand>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> =
        completionCommandItems(commands.map { it.toFfi() }, query, kind.toFfi(), limit).map { it.toItem() }

    /** The files and folders that match [query], best first. */
    fun fileItems(paths: List<String>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> =
        completionFileItems(paths, query, kind.toFfi(), limit).map { it.toItem() }

    /** The text with [item] in place of [token], and where the cursor goes. */
    fun apply(text: String, token: AgentCompletionToken, item: AgentCompletionItem): AgentCompletionEdit =
        completionApply(text, token.toFfi(), item.toFfi()).let { AgentCompletionEdit(it.text, it.cursor) }
}

/** Where a slash command comes from. */
enum class AgentCommandSource { BUILT_IN, PROJECT, USER, PLUGIN }

/** One slash command an agent's CLI offers. */
data class AgentCommand(
    /** Without the `/`; a plugin's carries its name (`cloudflare:cf-cli`). */
    val name: String,
    val description: String,
    /** What follows the command, as the CLI shows it (`<question>`); null when nothing does. */
    val hint: String? = null,
    /** Other names the CLI also takes (Claude Code's `/review` for `/code-review`). */
    val aliases: List<String> = emptyList(),
    val source: AgentCommandSource = AgentCommandSource.BUILT_IN,
    /** The plugin that adds it. */
    val plugin: String? = null,
)

enum class AgentCompletionKind { COMMAND, FILE }

/** The word that would complete: `[start, end)` in the text, and what is typed of it before the cursor. */
data class AgentCompletionToken(
    val kind: AgentCompletionKind,
    val start: Int,
    val end: Int,
    val query: String,
)

/** One row of the list. */
data class AgentCompletionItem(
    /** `/model`, `src/app.ts`, `src/` */
    val label: String,
    /** A command's description; empty for a file. */
    val detail: String,
    /** What replaces the word. */
    val insert: String,
    val kind: Kind,
    /** Who added a command: `user`, `project` or a plugin's name; null for the CLI's own. */
    val tag: String? = null,
    /** What follows a command, as the CLI shows it (`[name]`, `<path>`). */
    val hint: String? = null,
) {
    enum class Kind { COMMAND, FILE, FOLDER }

    /**
     * Enter on this row sends the message as well, as Claude Code and Codex
     * run a command picked from their menus with Enter; on a file Enter only
     * completes.
     */
    val enterSends: Boolean get() = kind == Kind.COMMAND
}

data class AgentCompletionEdit(val text: String, val cursor: Int)

/**
 * The files `@` offers, from the session's folder on the server: Git's list
 * where the folder is in a repository (tracked files and new ones it doesn't
 * ignore), else ripgrep's, else `find`, filtered there by the letters typed
 * so only a short list comes back. An empty word lists the folder itself.
 */
object AgentFileSearch {
    /**
     * The paths for [query] out of what the server listed for [listedFor], or
     * null when that listing can't tell and the server is asked again.
     */
    fun narrowed(listedFor: String, paths: List<String>, query: String): List<String>? =
        completionFilesNarrowed(listedFor, paths, query)
}

// The completion records as they cross to the Rust core and back.

internal fun AgentKind.toFfi(): FfiAgentKind = when (this) {
    AgentKind.CLAUDE -> FfiAgentKind.CLAUDE
    AgentKind.CODEX -> FfiAgentKind.CODEX
    AgentKind.GROK -> FfiAgentKind.GROK
    AgentKind.AGY -> FfiAgentKind.AGY
}

private fun AgentCommand.toFfi() = FfiAgentCommand(
    name = name,
    description = description,
    hint = hint,
    aliases = aliases,
    source = when (source) {
        AgentCommandSource.BUILT_IN -> FfiAgentCommandSource.BUILT_IN
        AgentCommandSource.PROJECT -> FfiAgentCommandSource.PROJECT
        AgentCommandSource.USER -> FfiAgentCommandSource.USER
        AgentCommandSource.PLUGIN -> FfiAgentCommandSource.PLUGIN
    },
    plugin = plugin,
)

internal fun FfiAgentCommand.toCommand() = AgentCommand(
    name = name,
    description = description,
    hint = hint,
    aliases = aliases,
    source = when (source) {
        FfiAgentCommandSource.BUILT_IN -> AgentCommandSource.BUILT_IN
        FfiAgentCommandSource.PROJECT -> AgentCommandSource.PROJECT
        FfiAgentCommandSource.USER -> AgentCommandSource.USER
        FfiAgentCommandSource.PLUGIN -> AgentCommandSource.PLUGIN
    },
    plugin = plugin,
)

private fun AgentCompletionToken.toFfi() = FfiAgentCompletionToken(
    kind = if (kind == AgentCompletionKind.COMMAND) FfiAgentCompletionKind.COMMAND else FfiAgentCompletionKind.FILE,
    start = start,
    end = end,
    query = query,
)

private fun FfiAgentCompletionToken.toToken() = AgentCompletionToken(
    kind = if (kind == FfiAgentCompletionKind.COMMAND) AgentCompletionKind.COMMAND else AgentCompletionKind.FILE,
    start = start,
    end = end,
    query = query,
)

private fun AgentCompletionItem.toFfi() = FfiAgentCompletionItem(
    label = label,
    detail = detail,
    insert = insert,
    kind = when (kind) {
        AgentCompletionItem.Kind.COMMAND -> FfiAgentCompletionItemKind.COMMAND
        AgentCompletionItem.Kind.FILE -> FfiAgentCompletionItemKind.FILE
        AgentCompletionItem.Kind.FOLDER -> FfiAgentCompletionItemKind.FOLDER
    },
    tag = tag,
    hint = hint,
)

private fun FfiAgentCompletionItem.toItem() = AgentCompletionItem(
    label = label,
    detail = detail,
    insert = insert,
    kind = when (kind) {
        FfiAgentCompletionItemKind.COMMAND -> AgentCompletionItem.Kind.COMMAND
        FfiAgentCompletionItemKind.FILE -> AgentCompletionItem.Kind.FILE
        FfiAgentCompletionItemKind.FOLDER -> AgentCompletionItem.Kind.FOLDER
    },
    tag = tag,
    hint = hint,
)
