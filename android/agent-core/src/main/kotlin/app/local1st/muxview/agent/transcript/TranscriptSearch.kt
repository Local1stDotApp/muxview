package app.local1st.muxview.agent.transcript

import app.local1st.muxview.ffi.FfiSearchMatch
import app.local1st.muxview.ffi.FfiSearchPlace
import app.local1st.muxview.ffi.searchCount
import app.local1st.muxview.ffi.searchMatches
import app.local1st.muxview.ffi.searchRanges
import app.local1st.muxview.ffi.searchStartIndex
import app.local1st.muxview.ffi.searchStep
import app.local1st.muxview.ffi.searchText

/**
 * Find in a session's conversation: every place a word turns up, in the
 * title, the messages, the tool calls and their output, and the summaries
 * that replaced compacted parts. Matching ignores case, accents and
 * full/half width as Find on iOS does (Foundation's search), and takes whole
 * characters: spec/find/cases.json has the rules. The matching is Muxview's
 * Rust core (`TranscriptSearch`).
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
    fun text(entry: SessionTranscript.Entry): String = searchText(entry.toFfi())

    /** Every match, in reading order. An empty or blank query finds nothing. */
    fun matches(query: String, transcript: SessionTranscript, outgoing: List<String> = emptyList()): List<Match> =
        matches(query, transcript.title, transcript.entries, outgoing)

    fun matches(
        query: String,
        title: String?,
        entries: List<SessionTranscript.Entry>,
        outgoing: List<String> = emptyList(),
    ): List<Match> {
        if (query.isBlank()) return emptyList()
        return searchMatches(query, title, entries.toFfi(), outgoing).map { Match(it.place.toPlace(), it.occurrence) }
    }

    /** How many times [needle] is in [text]. */
    fun count(needle: String, text: String): Int = searchCount(needle, text)

    /** Where [needle] sits in [text], for highlighting what a row shows: start inclusive, end exclusive. */
    fun ranges(needle: String, text: String): List<IntRange> {
        if (needle.isBlank() || text.isEmpty()) return emptyList()
        return searchRanges(needle, text).map { it.start until it.end }
    }

    /**
     * The match to show first: the last one at or before [near], so Find
     * opens near what the reader was looking at, or else the newest.
     */
    fun startIndex(matches: List<Match>, near: Place?): Int? =
        searchStartIndex(matches.map { FfiSearchMatch(it.place.toFfi(), it.occurrence) }, near?.toFfi())

    /** The match after (or before) [current], wrapping around the ends. */
    fun step(current: Int, delta: Int, count: Int): Int = searchStep(current, delta, count)

    private fun Place.toFfi(): FfiSearchPlace = when (this) {
        Place.Title -> FfiSearchPlace.Title
        is Place.Entry -> FfiSearchPlace.Entry(index)
        is Place.Outgoing -> FfiSearchPlace.Outgoing(index)
    }

    private fun FfiSearchPlace.toPlace(): Place = when (this) {
        FfiSearchPlace.Title -> Place.Title
        is FfiSearchPlace.Entry -> Place.Entry(index)
        is FfiSearchPlace.Outgoing -> Place.Outgoing(index)
    }
}
