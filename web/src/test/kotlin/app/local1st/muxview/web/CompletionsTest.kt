package app.local1st.muxview.web

import org.junit.Assert.assertEquals
import org.junit.Test

class CompletionsTest {
    private var clock = 0L
    private val completions = Completions { clock }
    private val asked = mutableListOf<String>()
    private val paths = listOf("src/main.ts", "src/components/Button.tsx", "README.md", "docs/guide.md")

    private fun list(query: String): List<String> {
        asked += query
        return paths.filter { path -> var at = 0; query.lowercase().all { c -> at = path.lowercase().indexOf(c, at) + 1; at > 0 } }
    }

    @Test
    fun aWordTypedOnIsLookedUpInTheListingBefore() {
        assertEquals(listOf("src/main.ts", "src/components/Button.tsx", "docs/guide.md"), completions.files("desk|/code", "s", ::list))
        assertEquals(listOf("src/components/Button.tsx"), completions.files("desk|/code", "sbt", ::list))
        assertEquals(listOf("src/components/Button.tsx"), completions.files("desk|/code", "sBT", ::list))
        assertEquals(listOf("s"), asked)
        // A word that is not the last one typed on asks again, and so does one after a while.
        completions.files("desk|/code", "doc", ::list)
        clock += Completions.LIST_MS
        completions.files("desk|/code", "docs", ::list)
        assertEquals(listOf("s", "doc", "docs"), asked)
    }

    @Test
    fun theFolderItselfIsNeverReusedForASearch() {
        completions.files("desk|/code", "", ::list)
        completions.files("desk|/code", "s", ::list)
        assertEquals(listOf("", "s"), asked)
    }

    @Test
    fun aListingCutShortIsNotFilteredFurther() {
        val many = List(3000) { "f$it.txt" }
        completions.files("desk|/code", "f") { asked += it; many }
        completions.files("desk|/code", "f1") { asked += it; many.filter { p -> p.contains("1") } }
        assertEquals(listOf("f", "f1"), asked)
    }
}
