package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexCatalogDisplayName
import app.local1st.muxview.ffi.codexCatalogFromJson

/** One model Codex offers, as `~/.codex/models_cache.json` describes it. */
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
        /**
         * The model's name as Codex shows it; a slug the list lacks is named the
         * way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
         */
        fun displayName(slug: String, catalog: CodexModelCatalog?): String = codexCatalogDisplayName(slug, catalog?.toFfi())

        /** The catalog from the JSON text [toJson] was stored as; null for none. */
        fun fromJson(text: String?): CodexModelCatalog? = codexCatalogFromJson(text)?.toCatalog()
    }
}
