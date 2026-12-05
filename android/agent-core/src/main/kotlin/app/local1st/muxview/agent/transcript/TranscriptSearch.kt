package app.local1st.muxview.agent.transcript

import java.text.Normalizer
import java.util.Locale

/**
 * Find in a session's conversation: every place a word turns up, in the
 * title, the messages, the tool calls and their output, and the summaries
 * that replaced compacted parts. Matching ignores case, accents and
 * full/half width, as Find in Safari does. Mirrors `TranscriptSearch` on iOS.
 */
object TranscriptSearch {
    /** Where a match is. */
    sealed interface Place {
        data object Title : Place

        /** `SessionTranscript.entries[index]`. */
        data class Entry(val index: Int) : Place

        /** A message sent from here that the log does not have yet. */
        data class Outgoing(val index: Int) : Place
    }

    data class Match(
        val place: Place,
        /** The match's number within its place, from 0, in reading order. */
        val occurrence: Int,
    )

    /** The text a place is searched in, as the conversation shows it: a tool call by its name and argument. */
    fun text(entry: SessionTranscript.Entry): String {
        val tool = entry.kind as? SessionTranscript.Entry.Kind.Tool ?: return entry.text
        return if (entry.text.isEmpty()) tool.name else tool.name + "  " + entry.text
    }

    /** Every match, in reading order. An empty or blank query finds nothing. */
    fun matches(query: String, transcript: SessionTranscript, outgoing: List<String> = emptyList()): List<Match> =
        matches(query, transcript.title, transcript.entries, outgoing)

    /** The same, over the entries a screen shows. */
    fun matches(
        query: String,
        title: String?,
        entries: List<SessionTranscript.Entry>,
        outgoing: List<String> = emptyList(),
    ): List<Match> {
        val needle = fold(query.trim()).text
        if (needle.isEmpty()) return emptyList()
        val found = ArrayList<Match>()
        fun add(place: Place, text: String) {
            repeat(foldedRanges(needle, text).size) { found += Match(place, it) }
        }
        title?.let { add(Place.Title, it) }
        entries.forEachIndexed { index, entry -> add(Place.Entry(index), text(entry)) }
        outgoing.forEachIndexed { index, text -> add(Place.Outgoing(index), text) }
        return found
    }

    fun count(needle: String, text: String): Int = ranges(needle, text).size

    /** Where [needle] sits in [text], for highlighting what a row shows: start inclusive, end exclusive. */
    fun ranges(needle: String, text: String): List<IntRange> {
        val folded = fold(needle.trim()).text
        if (folded.isEmpty() || text.isEmpty()) return emptyList()
        return foldedRanges(folded, text)
    }

    /**
     * The match to show first: the last one at or before [place], so Find
     * opens near what the reader was looking at, or else the newest.
     */
    fun startIndex(matches: List<Match>, near: Place?): Int? {
        if (matches.isEmpty()) return null
        if (near == null) return matches.size - 1
        val limit = order(near)
        return matches.indexOfLast { order(it.place) <= limit }.takeIf { it >= 0 } ?: 0
    }

    /** The match after (or before) [current], wrapping around the ends. */
    fun step(current: Int, delta: Int, count: Int): Int {
        if (count <= 0) return 0
        return ((current + delta) % count + count) % count
    }

    private fun order(place: Place): Long = when (place) {
        Place.Title -> -1L
        is Place.Entry -> place.index.toLong()
        is Place.Outgoing -> 1_000_000_000L + place.index
    }

    // ---- Folding ----

    /**
     * A text with case, accents and width taken out, and for each of its
     * characters the span of the original it came from.
     */
    private class Folded(val text: String, val starts: IntArray, val ends: IntArray)

    /** [needle] is already folded. Matches do not overlap, as Find's do not. */
    private fun foldedRanges(needle: String, text: String): List<IntRange> {
        if (needle.isEmpty() || text.isEmpty()) return emptyList()
        val haystack = fold(text)
        val found = ArrayList<IntRange>()
        var from = 0
        while (true) {
            val at = haystack.text.indexOf(needle, from)
            if (at < 0) break
            val end = at + needle.length
            found += haystack.starts[at] until haystack.ends[end - 1]
            from = end
        }
        return found
    }

    private fun fold(text: String): Folded {
        val out = StringBuilder(text.length)
        var starts = IntArray(text.length + 4)
        var ends = IntArray(starts.size)
        var size = 0
        var index = 0
        while (index < text.length) {
            val codePoint = text.codePointAt(index)
            val next = index + Character.charCount(codePoint)
            for (char in foldCodePoint(codePoint)) {
                if (size == starts.size) {
                    starts = starts.copyOf(size * 2)
                    ends = ends.copyOf(size * 2)
                }
                out.append(char)
                starts[size] = index
                ends[size] = next
                size++
            }
            index = next
        }
        return Folded(out.toString(), starts.copyOf(size), ends.copyOf(size))
    }

    private fun foldCodePoint(codePoint: Int): String {
        if (codePoint < 0x80) return codePoint.toChar().lowercaseChar().toString()
        // Compatibility forms (full width `ｃ`) to their plain letters, accents to marks of their own…
        var text = Normalizer.normalize(String(Character.toChars(codePoint)), Normalizer.Form.NFKD)
        text = Normalizer.normalize(text.lowercase(Locale.ROOT), Normalizer.Form.NFKD)
        // …which are dropped.
        return text.filter { Character.getType(it) != Character.NON_SPACING_MARK.toInt() }
    }
}
