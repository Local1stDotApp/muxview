package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexPickerCurrent
import app.local1st.muxview.ffi.codexPickerIndexOf

/**
 * Codex CLI's own screens (0.169), as `herdr agent read --source visible`
 * prints them: the footer under its input box, and the pickers `/model` and
 * `/permissions` open. XFiles reads them to change a running session with the
 * keys a person uses at the desk. Mirrors `CodexScreens` on iOS.
 *
 * The footer reads `GPT-6-Luna high · ~ · thread name`, with "Plan mode
 * (⇧tab to cycle)" at the end of the line under it while Plan mode is on. A
 * picker is a numbered list over a line of keys (`enter select · esc back`);
 * `›` marks the row the cursor is on, `(current)` the session's value and
 * `(default)` the one its settings name. Codex draws some (the Full Access
 * question) over the conversation, from a column to the right, so rows are
 * read from the column of that keys line.
 */
object CodexScreens {
    data class Footer(
        /** The model as Codex names it ("GPT-6-Luna"). */
        val model: String,
        /** `model_reasoning_effort`; null where Codex shows "default". */
        val effort: String?,
        val plan: Boolean,
    )

    // ---- Pickers ----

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

        val current: Int? get() = codexPickerCurrent(toFfi())

        fun indexOf(label: String): Int? = codexPickerIndexOf(toFfi(), label)
    }
}
