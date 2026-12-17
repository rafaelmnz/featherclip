package app.featherclip.keyboard

import android.content.Context
import java.text.Normalizer

/**
 * The emoji and symbol panels: the same groups as the desktop app's pickers, each character
 * with its name and English and Portuguese search words (assets/characters, made by
 * tools/keyboard-characters.py).
 */
object Characters {
    class Glyph(val text: String, val name: String, val search: List<String>)
    class Group(val title: String, val glyphs: List<Glyph>)

    @Volatile private var loaded: Pair<List<Group>, List<Group>>? = null
    @Volatile private var keywords: Map<String, String>? = null

    private const val RECENT_LIMIT = 32

    @Synchronized
    private fun load(context: Context): Pair<List<Group>, List<Group>> {
        loaded?.let { return it }
        val emoji = ArrayList<Group>()
        val symbols = ArrayList<Group>()
        var target: ArrayList<Group>? = null
        var title = ""
        var glyphs = ArrayList<Glyph>()
        fun flush() {
            if (glyphs.isNotEmpty()) target?.add(Group(title, glyphs))
            glyphs = ArrayList()
        }
        runCatching {
            context.assets.open("characters/characters.txt").bufferedReader().forEachLine { line ->
                when {
                    line.startsWith("@emoji ") -> { flush(); target = emoji; title = line.substring(7) }
                    line.startsWith("@symbols ") -> { flush(); target = symbols; title = line.substring(9) }
                    line.isNotBlank() -> {
                        val parts = line.split('\t')
                        if (parts.size >= 3) glyphs += Glyph(parts[0], parts[1], parts[2].split('|'))
                    }
                }
            }
        }
        flush()
        return (emoji to symbols).also { loaded = it }
    }

    fun groups(context: Context, symbols: Boolean): List<Group> = load(context).let { if (symbols) it.second else it.first }

    private fun plain(text: String): String =
        Normalizer.normalize(text.lowercase(), Normalizer.Form.NFD).filter { Character.getType(it) != Character.NON_SPACING_MARK.toInt() }

    /** Characters whose name or search words contain every word of [query] (accents ignored). */
    fun search(context: Context, symbols: Boolean, query: String): List<Glyph> {
        val words = plain(query).split(' ').filter { it.isNotBlank() }
        if (words.isEmpty()) return emptyList()
        val found = ArrayList<Pair<Int, Glyph>>()
        for (group in groups(context, symbols)) for (glyph in group.glyphs) {
            val haystack = glyph.search.map(::plain)
            if (words.all { word -> haystack.any { it.contains(word) } }) {
                // Whole-word matches first.
                val exact = words.count { word -> haystack.any { it == word || it.split(' ').contains(word) } }
                found += -exact to glyph
            }
        }
        return found.sortedBy { it.first }.map { it.second }
    }

    /** An emoji for a typed word, from the emoji's English and Portuguese search words. */
    fun emojiFor(context: Context, word: String): String? {
        val map = keywords ?: synchronized(this) {
            keywords ?: HashMap<String, String>().also { map ->
                for (group in groups(context, symbols = false)) for (glyph in group.glyphs) {
                    for (keyword in glyph.search) {
                        if (keyword.length >= 3 && ' ' !in keyword && keyword !in map) map[keyword] = glyph.text
                    }
                }
                keywords = map
            }
        }
        return map[word.lowercase()]
    }

    fun recents(context: Context, symbols: Boolean): List<String> =
        prefs(context).getString(if (symbols) "recent-symbols" else "recent-emoji", "").orEmpty()
            .split('\n').filter { it.isNotEmpty() }

    fun remember(context: Context, symbols: Boolean, glyph: String) {
        val list = (listOf(glyph) + recents(context, symbols).filter { it != glyph }).take(RECENT_LIMIT)
        prefs(context).edit().putString(if (symbols) "recent-symbols" else "recent-emoji", list.joinToString("\n")).apply()
    }

    private fun prefs(context: Context) = context.getSharedPreferences(FeatherKeyboard.PREFS, Context.MODE_PRIVATE)
}
