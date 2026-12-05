package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.util.Locale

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
 * in `~/.grok`, read into this too for its start options. Mirrors
 * `CodexModelCatalog` on iOS.
 */
data class CodexModelCatalog(
    /** In Codex's order (its `priority`). */
    val models: List<CodexModel>,
) {
    /** The ones `/model` lists. */
    val listed: List<CodexModel> get() = models.filter { it.listed }

    fun model(slug: String): CodexModel? = models.firstOrNull { it.slug.equals(slug, ignoreCase = true) }

    /** The efforts [slug] takes; for no model (Codex's default), those any listed model takes. */
    fun efforts(slug: String?): List<String> {
        if (slug != null) model(slug)?.let { return it.efforts }
        return sorted(listed.flatMap { it.efforts }.toSet())
    }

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
        const val FILE_NAME = "models_cache.json"

        /** Every `model_reasoning_effort` value Codex 0.169 knows, lowest first. */
        val EFFORT_ORDER = listOf("none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra")

        internal fun sorted(efforts: Set<String>): List<String> {
            val known = EFFORT_ORDER.filter { it in efforts }
            return known + (efforts - known.toSet()).sorted()
        }

        /**
         * The model's name as Codex shows it; a slug the list lacks is named the
         * way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
         */
        fun displayName(slug: String, catalog: CodexModelCatalog?): String {
            catalog?.model(slug)?.let { return it.displayName }
            return slug.split("-").joinToString("-") { part ->
                if (part.lowercase(Locale.ROOT) == "gpt") "GPT" else part.take(1).uppercase(Locale.ROOT) + part.drop(1)
            }
        }

        /** Reads the file with gzip on the way ([AgentRemote.runPacked]): most of its bytes are the instructions Codex sends each model. */
        fun commandLines(home: AgentHome): List<String> =
            listOf("cat ${AgentShell.quote(home.path.trimEnd('/') + "/" + FILE_NAME)} 2>/dev/null")

        /** Null for a file that is missing or not the list. */
        fun parse(text: String): CodexModelCatalog? {
            val root = runCatching { Json.parse(text) }.getOrNull() as? JsonVal.Obj ?: return null
            (root["models"] as? JsonVal.Obj)?.let { return parseGrok(it) }
            val items = root["models"] as? JsonVal.Arr ?: return null
            data class Ranked(val priority: Long, val order: Int, val model: CodexModel)
            val ranked = items.items.mapIndexedNotNull { order, item ->
                val slug = (item["slug"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() } ?: return@mapIndexedNotNull null
                val name = (item["display_name"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() } ?: displayName(slug, null)
                val efforts = item["supported_reasoning_levels"]?.arr().orEmpty()
                    .mapNotNull { (it["effort"] as? JsonVal.Str)?.value }
                    .distinct()
                Ranked(
                    priority = (item["priority"] as? JsonVal.Num)?.value?.toLong() ?: Long.MAX_VALUE,
                    order = order,
                    model = CodexModel(
                        slug = slug,
                        displayName = name,
                        summary = (item["description"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() },
                        efforts = efforts,
                        defaultEffort = (item["default_reasoning_level"] as? JsonVal.Str)?.value,
                        // Older lists have no visibility: every model shows.
                        listed = (item["visibility"] as? JsonVal.Str)?.value?.let { it == "list" } ?: true,
                    ),
                )
            }
            if (ranked.isEmpty()) return null
            return CodexModelCatalog(ranked.sortedWith(compareBy<Ranked>({ it.priority }, { it.order })).map { it.model })
        }

        /**
         * Grok Build's list: its models by id, each with the name `/model` shows,
         * its line about it, the efforts `/effort` offers on it and the one it
         * starts on; a hidden one is not listed. In the file's order, which
         * `/model` follows.
         */
        private fun parseGrok(byId: JsonVal.Obj): CodexModelCatalog? {
            val models = byId.map.mapNotNull { (key, value) ->
                val info = value["info"] as? JsonVal.Obj ?: return@mapNotNull null
                val levels = info["reasoning_efforts"]?.arr().orEmpty()
                fun level(item: JsonVal): String? = (item["value"] as? JsonVal.Str)?.value ?: (item["id"] as? JsonVal.Str)?.value
                val efforts = if (info["supports_reasoning_effort"]?.bool(true) == false) emptyList() else levels.mapNotNull { level(it) }
                val slug = (info["id"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() } ?: key
                CodexModel(
                    slug = slug,
                    displayName = (info["name"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() } ?: slug,
                    summary = (info["description"] as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() },
                    efforts = sorted(efforts.toSet()),
                    defaultEffort = levels.firstOrNull { it["default"]?.bool() == true }?.let { level(it) }
                        ?: (info["reasoning_effort"] as? JsonVal.Str)?.value,
                    listed = info["hidden"]?.bool() != true,
                )
            }
            return if (models.isEmpty()) null else CodexModelCatalog(models)
        }

        /** As [toJson] wrote it. */
        fun fromJson(value: JsonVal?): CodexModelCatalog? {
            val items = (value as? JsonVal.Arr)?.items ?: return null
            val models = items.mapNotNull { item ->
                val slug = (item["slug"] as? JsonVal.Str)?.value ?: return@mapNotNull null
                CodexModel(
                    slug = slug,
                    displayName = (item["displayName"] as? JsonVal.Str)?.value ?: displayName(slug, null),
                    summary = (item["summary"] as? JsonVal.Str)?.value,
                    efforts = item["efforts"]?.arr().orEmpty().mapNotNull { (it as? JsonVal.Str)?.value },
                    defaultEffort = (item["defaultEffort"] as? JsonVal.Str)?.value,
                    listed = item["listed"]?.bool(true) ?: true,
                )
            }
            return if (models.isEmpty()) null else CodexModelCatalog(models)
        }
    }
}
