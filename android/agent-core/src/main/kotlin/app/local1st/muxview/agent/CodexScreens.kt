package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexPickerIndexOf

/**
 * The pickers Codex CLI's `/model` and `/permissions` open (0.169), as `herdr
 * agent read --source visible` prints them. XFiles reads them to change a
 * running session with the keys a person uses at the desk.
 *
 * A picker is a numbered list over a line of keys (`enter select · esc back`);
 * `›` marks the row the cursor is on, `(current)` the session's value and
 * `(default)` the one its settings name. Codex draws some (the Full Access
 * question) over the conversation, from a column to the right, so rows are
 * read from the column of that keys line.
 */
object CodexScreens {
    data class Picker(
        /** The lines above the rows: "Select Reasoning Level for GPT-6-Luna". */
        val title: String,
        val rows: List<Row>,
        /** Index into [rows] of the row the cursor is on. */
        val cursor: Int?,
        /** The keys line offers `s`: the pick holds for this session only. */
        val offersSessionOnly: Boolean,
        /**
         * The keys line says `enter default`: Enter would also save the pick
         * as the default in `config.toml`.
         */
        val enterSavesDefault: Boolean,
    ) {
        data class Row(
            val number: Int,
            /** "Extra high", without the "(current)" mark. */
            val label: String,
            /** The words after it, wrapped lines joined. */
            val detail: String,
            val isCurrent: Boolean,
            val isDefault: Boolean,
        )

        fun indexOf(label: String): Int? = codexPickerIndexOf(toFfi(), label)
    }
}
