package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import app.local1st.muxview.ffi.codexCatalogCommandLines
import app.local1st.muxview.ffi.codexCatalogDisplayName
import app.local1st.muxview.ffi.codexCatalogEfforts
import app.local1st.muxview.ffi.codexCatalogFromJson
import app.local1st.muxview.ffi.codexCatalogParse
import app.local1st.muxview.ffi.codexModelConstants

/** One model Codex offers, as `~/.codex/models_cache.json` describes it. Mirrors `CodexModel` on iOS. */
data class CodexModel(
    /** What `--model` and `config.toml` take (`gpt-6-luna`). */
    val slug: String,
    /** The name Codex shows (`GPT-6-Luna`). */
    val displayName: String,
    /** Codex's own line about it, in English. */
    val summary: String? = null,
    /** `model_reasoning_effort` values it takes, lowest first. */
    val efforts: List<String> = emptyList(),
    val defaultEffort: String? = null,
    /** `/model` lists it. The others (a review model) serve Codex itself. */
    val listed: Boolean = true,
)

/**
 * The models Codex CLI (0.169) keeps in `~/.codex/models_cache.json`, the list
 * its `/model` shows. Codex fetches it from its servers; XFiles only reads it,
 * for the start options, the Setup model picker and the names of models in a
 * session. Grok Build (1.0.92) keeps the same kind of list under the same name
 * in `~/.grok`, read into this too for its start options. The reading is
 * Muxview's Rust core (`CodexModelCatalog`).
 */
data class CodexModelCatalog(
    /** In Codex's order (its `priority`). */
    val models: List<CodexModel>,
) {
    /** The ones `/model` lists. */
    val listed: List<CodexModel> get() = models.filter { it.listed }

    fun model(slug: String): CodexModel? = models.firstOrNull { it.slug.equals(slug, ignoreCase = true) }

    /** The efforts [slug] takes; for no model (Codex's default), those any listed model takes. */
    fun efforts(slug: String?): List<String> = codexCatalogEfforts(toFfi(), slug)

    /** As stored in the app record. */
    fun toJson(): List<Map<String, Any?>> = models.map { model ->
        mapOf(
            "slug" to model.slug,
            "displayName" to model.displayName,
            "summary" to model.summary,
            "efforts" to model.efforts,
            "defaultEffort" to model.defaultEffort,
            "listed" to model.listed,
        )
    }

    companion object {
        private val constants by lazy { codexModelConstants() }

        val FILE_NAME: String get() = constants.fileName

        /** Every `model_reasoning_effort` value Codex knows, lowest first. */
        val EFFORT_ORDER: List<String> get() = constants.effortOrder

        /**
         * The model's name as Codex shows it; a slug the list lacks is named the
         * way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
         */
        fun displayName(slug: String, catalog: CodexModelCatalog?): String = codexCatalogDisplayName(slug, catalog?.toFfi())

        /** Reads the file with gzip on the way ([AgentRemote.runPacked]): most of its bytes are the instructions Codex sends each model. */
        fun commandLines(home: AgentHome): List<String> = codexCatalogCommandLines(home.toFfi())

        /** The catalog in the models cache's text; null when it holds no model. */
        fun parse(text: String): CodexModelCatalog? = codexCatalogParse(text)?.toCatalog()

        /** The catalog as [toJson] stored it. */
        fun fromJson(value: JsonVal?): CodexModelCatalog? = codexCatalogFromJson(value?.let { Json.stringify(it) })?.toCatalog()
    }
}
