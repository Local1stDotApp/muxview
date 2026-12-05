package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.util.Locale

/**
 * How Grok Build's turns ended, as its screen closes each one under the answer: "Worked for
 * 7.3s", "Turn cancelled by user in 3.2s.", "Turn failed in 1m30s: … Try sending again.". Grok
 * writes them to the session's `updates.jsonl`, the stream its screen replays on `--resume`; its
 * `chat_history.jsonl`, the log the app reads, keeps neither the turns' ends nor any time. The
 * words are Grok Build 1.0.92's, read off its screen for every kind of end (2026-12-03). Mirrors
 * `GrokTurnEnds` on iOS.
 */
data class GrokTurnEnds(
    /**
     * By the prompt the turn answered (`prompt_index` in the chat log, `promptIndex` in the
     * updates), in the order they ended. A prompt may have more than one: a reply to a finished
     * background task is a turn of its own.
     */
    val byPrompt: Map<Int, List<End>> = emptyMap(),
) {
    data class End(
        /** Grok's words for it. */
        val text: String,
        /** When it ended (ms). */
        val atMillis: Long?,
        /** A failure, which Grok sets off with a bar. */
        val failed: Boolean,
    )

    /** What has been read of a session's updates file, which only grows. */
    data class Reading(
        /** How far it has been read: always the end of a line. */
        val offset: Long = 0,
        /** The prompt the turn under way answers. */
        val prompt: Int? = null,
        val ends: GrokTurnEnds = GrokTurnEnds(),
    )

    companion object {
        /** A turn that ended before it was done: cancelled, blocked by a hook, or failed. */
        fun isStop(text: String): Boolean =
            text.startsWith("Turn cancelled") || text.startsWith("Turn blocked") || text.startsWith("Turn failed")

        /** The updates file next to [logPath], the session's `chat_history.jsonl`. */
        fun updatesPath(logPath: String): String = logPath.substringBeforeLast('/', "") + "/updates.jsonl"

        private const val PROGRAM = $$"""/"sessionUpdate":"user_message_chunk"/ { if (match($0, /"promptIndex":[0-9]+/)) print "u " substr($0, RSTART + 14, RLENGTH - 14); next } { print }"""

        /**
         * Prints `xf-ends <from> <size>`; then, of the file's bytes from [offset], "u <index>" for
         * each of the person's prompts and each turn's end as Grok wrote it, and nothing else of a
         * file that holds every streamed piece of the conversation; then `xf-upto <bytes>`, how
         * many of those bytes were whole lines. A last line Grok is still writing waits for the
         * next reading: its start is looked for in the file's last 4 MB, and if it is not there
         * nothing is read this time. A file shorter than [offset] (written anew) is read from its
         * start; `xf-no-ends` where there is none. The first unescaped `"promptIndex":` of a line
         * is its key: in a message's text a quote is escaped.
         *
         * grep picks the lines: the file runs to tens of megabytes (63 MB for one
         * session seen, read in 0.6 s on macOS, where awk alone took 6 s). macOS's `tail -c +N` copies
         * a byte at a time, so the first reading goes through `head`, and BSD head takes no
         * `-c 0`. Checked with BSD (macOS), GNU with mawk (Debian) and BusyBox (Alpine) tools.
         */
        fun command(logPath: String, offset: Long): List<String> = listOf(
            "f=${AgentShell.quote(updatesPath(logPath))}; o=${maxOf(0L, offset)}",
            $$"""if [ -r "$f" ]; then s=$(wc -c < "$f" | tr -d ' '); [ "$s" -lt "$o" ] && o=0; echo "xf-ends $o $s"; n=$s;""" +
                $$""" if [ "$s" -gt "$o" ] && [ -n "$(tail -c +$s "$f" | head -c 1)" ]; then w=$((s - o)); [ "$w" -gt 4194304 ] && w=4194304;""" +
                $$""" p=$(tail -c +$((s - w + 1)) "$f" | head -c $w | tail -n 1 | wc -c | tr -d ' '); n=$((s - p)); [ "$p" -ge "$w" ] && n=$o; fi;""" +
                $$""" if [ "$n" -gt "$o" ]; then if [ "$o" -gt 0 ]; then tail -c +$((o + 1)) "$f" | head -c $((n - o)); else head -c $n "$f"; fi""" +
                $$""" | LC_ALL=C grep -E '"sessionUpdate":"(user_message_chunk|turn_completed)"' | LC_ALL=C awk $${AgentShell.quote(PROGRAM)}; fi;""" +
                $$""" echo "xf-upto $((n - o))"; else echo xf-no-ends; fi""",
        )

        /**
         * [reading] carried on with what the command printed. Null for a reply that is not the
         * command's, or one cut short on the way: the next reading asks again from where this one
         * stood.
         */
        fun read(output: ByteArray, reading: Reading): Reading? {
            val lines = splitLines(output)
            val header = lines.firstOrNull() ?: return null
            if (header == "xf-no-ends") return Reading()
            val fields = header.split(' ')
            if (fields.size != 3 || fields[0] != "xf-ends") return null
            val from = fields[1].toLongOrNull() ?: return null
            val start = if (from == reading.offset) reading else Reading()
            if (start.offset != from) return null
            var prompt = start.prompt
            val byPrompt = start.ends.byPrompt.mapValuesTo(LinkedHashMap()) { it.value.toMutableList() }
            var upto: Long? = null
            for (line in lines.drop(1)) {
                when {
                    line.startsWith("xf-upto ") -> upto = line.removePrefix("xf-upto ").trim().toLongOrNull()
                    line.startsWith("u ") -> prompt = line.removePrefix("u ").trim().toIntOrNull()
                    else -> {
                        val at = prompt ?: continue
                        val end = end(line) ?: continue
                        byPrompt.getOrPut(at) { mutableListOf() }.add(end)
                    }
                }
            }
            val done = upto ?: return null
            return Reading(offset = from + done, prompt = prompt, ends = GrokTurnEnds(byPrompt.mapValues { it.value.toList() }))
        }

        /** Lines split at line feeds only: a message may hold a raw U+2028. */
        private fun splitLines(output: ByteArray): List<String> =
            output.toString(Charsets.UTF_8).split('\n').filter { it.isNotEmpty() }

        /** A `turn_completed` line of the updates file. */
        internal fun end(line: String): End? {
            val root = runCatching { Json.parse(line) }.getOrNull() as? JsonVal.Obj ?: return null
            val params = root["params"] as? JsonVal.Obj ?: return null
            val update = params["update"] as? JsonVal.Obj ?: return null
            if ((update["sessionUpdate"] as? JsonVal.Str)?.value != "turn_completed") return null
            val meta = params["_meta"] as? JsonVal.Obj
            val at = (meta?.get("agentTimestampMs") as? JsonVal.Num)?.value?.toLong()
                ?: (root["timestamp"] as? JsonVal.Num)?.value?.let { (it * 1000).toLong() }
            val (text, failed) = words(
                stopReason = (update["stop_reason"] as? JsonVal.Str)?.value,
                elapsedMs = (update["elapsed_ms"] as? JsonVal.Num)?.value,
                category = (meta?.get("cancellationCategory") as? JsonVal.Str)?.value,
                trigger = (meta?.get("cancelTrigger") as? JsonVal.Str)?.value,
                result = (update["agent_result"] as? JsonVal.Str)?.value,
            )
            return End(text, at, failed)
        }

        /**
         * Grok's line for a turn that ended so, and whether it failed. A stop reason it does not
         * name (`max_tokens`, `refusal`, a new one) reads as a finished turn, as on its screen.
         */
        internal fun words(stopReason: String?, elapsedMs: Double?, category: String?, trigger: String?, result: String?): Pair<String, Boolean> {
            val took = elapsedMs?.let { " in " + duration(it) } ?: ""
            return when (stopReason) {
                "cancelled" -> (cancelled(category, trigger) + took + ".") to false
                "error" -> {
                    var message = result.orEmpty().trim()
                    if (message.endsWith(".")) message = message.dropLast(1)
                    if (message.isEmpty() || message == "Request failed") message = "Something went wrong"
                    ("Turn failed$took: $message. Try sending again.") to true
                }
                "interrupted" -> {
                    val message = result?.trim()?.takeIf { it.isNotEmpty() }
                        ?: "Grok stopped before this turn finished (the agent process exited or was restarted). Committed tool results were kept."
                    ("Turn failed$took: $message") to true
                }
                else -> (if (elapsedMs == null) "Turn completed." else "Worked for " + duration(elapsedMs)) to false
            }
        }

        /** Why a cancelled turn stopped: the kind of cancel, then the gesture that asked for it. */
        internal fun cancelled(category: String?, trigger: String?): String = when (category) {
            "PermissionCancelled" -> "Turn cancelled because a permission prompt was dismissed"
            "PermissionRejected" -> "Turn cancelled because a permission was denied"
            "HookStopped" -> "Turn cancelled by a hook"
            "HookDenied" -> "Turn blocked by a hook"
            "max_turns_reached" -> "Turn cancelled after reaching the turn limit"
            else -> when (trigger) {
                "ctrl_c", "esc", "mouse", "dashboard_stop" -> "Turn cancelled by user"
                "session_close", "session_delete" -> "Turn cancelled because the session closed"
                "shutdown" -> "Turn cancelled because the session shut down"
                else -> "Turn cancelled"
            }
        }

        /** How long, as Grok writes it: "9.9s" under ten seconds, then "12s", "1m5s", "1h0m"; each unit cut, not rounded. */
        internal fun duration(ms: Double): String {
            val value = maxOf(0.0, ms)
            if (value < 10_000) return String.format(Locale.ROOT, "%.1fs", value / 1000)
            val seconds = (value / 1000).toLong()
            if (seconds < 60) return "${seconds}s"
            if (seconds < 3600) return "${seconds / 60}m${seconds % 60}s"
            return "${seconds / 3600}h${seconds % 3600 / 60}m"
        }
    }
}
