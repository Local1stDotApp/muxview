package app.local1st.muxview.agent.transcript

import java.text.Normalizer
import java.util.concurrent.ConcurrentHashMap

/**
 * Find in a session's conversation: every place a word turns up, in the
 * title, the messages, the tool calls and their output, and the summaries
 * that replaced compacted parts. Matching ignores case, accents and
 * full/half width as Find on iOS does (Foundation's search), and takes whole
 * characters: spec/find/cases.json has the rules. Mirrors `TranscriptSearch`
 * on iOS.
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
        val needle = needle(query)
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
        val folded = needle(needle)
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
    private class Folded(val text: String, val starts: IntArray, val ends: IntArray) {
        /**
         * Whether the character at [at] is the first of what one character of
         * the original folded to (ß gives two): those share their start.
         */
        fun startsCharacter(at: Int) = at == 0 || starts[at - 1] != starts[at]

        fun endsCharacter(at: Int) = at + 1 == starts.size || starts[at + 1] != starts[at]
    }

    /**
     * The words looked for, folded: trimmed, and composed first, so a needle
     * pasted as a letter and its mark finds the letter.
     */
    private fun needle(query: String): String = fold(Normalizer.normalize(query.trim(), Normalizer.Form.NFC)).text

    /**
     * [needle] is already folded. Matches do not overlap, as Find's do not,
     * and take whole characters of the text: never half of ß or ﬁ, nor the カ
     * of ガ.
     */
    private fun foldedRanges(needle: String, text: String): List<IntRange> {
        if (needle.isEmpty() || text.isEmpty()) return emptyList()
        val haystack = fold(text)
        val found = ArrayList<IntRange>()
        var from = 0
        while (true) {
            val at = haystack.text.indexOf(needle, from)
            if (at < 0) break
            val last = at + needle.length - 1
            if (haystack.startsCharacter(at) && haystack.endsCharacter(last)) {
                found += haystack.starts[at] until haystack.ends[last]
                from = last + 1
            } else {
                from = at + 1
            }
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
            val folded = foldCodePoint(codePoint)
            if (folded.isEmpty()) {
                // A mark of its own belongs to the letter before it: a match
                // that ends on that letter takes it along.
                if (size > 0) ends[size - 1] = next
            } else {
                for (char in folded) {
                    if (size == starts.size) {
                        starts = starts.copyOf(size * 2)
                        ends = ends.copyOf(size * 2)
                    }
                    out.append(char)
                    starts[size] = index
                    ends[size] = next
                    size++
                }
            }
            index = next
        }
        return Folded(out.toString(), starts.copyOf(size), ends.copyOf(size))
    }

    private val folds = ConcurrentHashMap<Int, String>()

    /** What one character of a text folds to, which is nothing for a mark Find ignores. */
    private fun foldCodePoint(codePoint: Int): String {
        if (codePoint < 0x80) return codePoint.toChar().lowercaseChar().toString()
        // Han characters fold to themselves: the common case in Chinese text, without the lookups.
        if (codePoint in 0x4E00..0x9FFF || codePoint in 0x3400..0x4DBF) return String(Character.toChars(codePoint))
        return folds.getOrPut(codePoint) { foldOther(codePoint) }
    }

    private fun foldOther(codePoint: Int): String {
        // The spaces that differ from the plain one only in width or in not
        // breaking a line, as on iOS.
        if (codePoint == 0xA0 || codePoint in 0x2000..0x200A || codePoint == 0x202F || codePoint == 0x205F || codePoint == 0x3000) {
            return " "
        }
        if (isIgnoredMark(codePoint)) return ""
        // A character that NFC takes apart (the ohm sign, ਫ਼ as ਫ and its
        // mark) folds as those parts.
        val parts = Normalizer.normalize(String(Character.toChars(codePoint)), Normalizer.Form.NFC)
        val out = StringBuilder()
        var at = 0
        while (at < parts.length) {
            val part = parts.codePointAt(at)
            if (at == 0 || !isIgnoredMark(part)) foldLetter(part, out)
            at += Character.charCount(part)
        }
        return out.toString()
    }

    /**
     * Full- and half-width forms, and numbers written with digits (², ①, ½),
     * read as their compatibility forms; other compatibility forms (™, …) stay
     * as they are, as on iOS. ﬁ comes apart in case folding.
     */
    private fun foldLetter(codePoint: Int, out: StringBuilder) {
        val width = codePoint in 0xFF00..0xFFEF
        if (width || isNumber(codePoint)) {
            val compatible = Normalizer.normalize(String(Character.toChars(codePoint)), Normalizer.Form.NFKD)
            if (width || compatible.any { it in '0'..'9' }) {
                var at = 0
                while (at < compatible.length) {
                    val part = compatible.codePointAt(at)
                    foldDecomposed(part, out)
                    at += Character.charCount(part)
                }
                return
            }
        }
        foldDecomposed(codePoint, out)
    }

    private fun isNumber(codePoint: Int): Boolean = when (Character.getType(codePoint)) {
        Character.DECIMAL_DIGIT_NUMBER.toInt(), Character.LETTER_NUMBER.toInt(), Character.OTHER_NUMBER.toInt() -> true
        else -> false
    }

    /**
     * [codePoint] taken apart: a Latin, Greek or Cyrillic letter drops its
     * accents (≠ too, an equals sign with a stroke), and a Devanagari or
     * Bengali letter its nukta, as on iOS. Other letters keep theirs: ガ is
     * not カ, nor أ ا. A Korean syllable comes apart into the letters it is
     * spelled with.
     */
    private fun foldDecomposed(codePoint: Int, out: StringBuilder) {
        val parts = Normalizer.normalize(String(Character.toChars(codePoint)), Normalizer.Form.NFD)
        val strip = parts.codePointAt(0) < 0x530 || parts.contains('\u093C') || parts.contains('\u09BC')
        var at = 0
        while (at < parts.length) {
            val part = parts.codePointAt(at)
            if (!(strip && isIgnoredMark(part))) caseFold(part, out)
            at += Character.charCount(part)
        }
    }

    /**
     * Full case folding, as on iOS: ß is ss, ς is σ, ﬁ is fi. Lower, upper and
     * lower again reach the same classes, but for Turkish ı, which stays a
     * letter of its own.
     */
    private fun caseFold(codePoint: Int, out: StringBuilder) {
        val text = String(Character.toChars(codePoint))
        out.append(if (codePoint == 0x131) text else text.lowercase().uppercase().lowercase())
    }

    /**
     * A mark of its own that Find ignores, as Find on iOS does: the basic
     * plane's non-spacing marks but the vowel signs and viramas of Devanagari,
     * Bengali and Gujarati, and the kana voicing marks, which change the
     * letter. Foundation lets the marks beyond the basic plane through in some
     * places and not others, so they count everywhere.
     */
    private fun isIgnoredMark(codePoint: Int): Boolean =
        codePoint <= 0xFFFF &&
            Character.getType(codePoint) == Character.NON_SPACING_MARK.toInt() &&
            KEPT_MARKS.none { codePoint in it }

    /** The non-spacing marks Find on iOS keeps, found by asking Foundation about each one (macOS 27). */
    private val KEPT_MARKS = listOf(
        0x093A..0x093A, 0x0941..0x0948, 0x094D..0x094D, 0x0955..0x0957, 0x0962..0x0963,
        0x09C1..0x09C4, 0x09CD..0x09CD, 0x09E2..0x09E3, 0x0AC1..0x0AC5, 0x0AC7..0x0AC8,
        0x0ACD..0x0ACD, 0x0AE2..0x0AE3, 0x3099..0x309A, 0xA8FF..0xA8FF,
    )
}
