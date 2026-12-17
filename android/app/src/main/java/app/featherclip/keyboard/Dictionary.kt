package app.featherclip.keyboard

import android.content.Context
import java.io.File
import java.text.Normalizer

/**
 * Word lists for suggestions and autocorrect (assets/dict, about 40,000 words per language).
 * The enabled languages are merged into one list, so English and Portuguese can be mixed
 * in one sentence. Lookups also ignore accents and apostrophes: "nao" finds "não" and
 * "dont" finds "don't".
 */
class Dictionary private constructor(
    private val words: Array<String>,
    private val scores: FloatArray,
    /** Folded spelling (no accents, no apostrophes, lowercase) to the commonest word with it. */
    private val folded: HashMap<String, Int>,
    private val exact: HashMap<String, Int>,
    /** Folded spellings, sorted, for completions; [sortedIndex] maps each to its word. */
    private val sortedFolds: Array<String>,
    private val sortedIndex: IntArray,
    private val english: Boolean,
    private val learnedFile: File,
) {
    private val learned = HashSet<String>().apply {
        runCatching { learnedFile.readLines().map { it.trim() }.filter { it.isNotEmpty() }.forEach { add(it) } }
    }

    class Result(
        /** Up to three words for the suggestion strip, in display order. */
        val suggestions: List<String>,
        /** The word space or punctuation will put in place of the typed one, if any. */
        val correction: String?,
    )

    fun isKnown(word: String): Boolean {
        val lower = word.lowercase()
        return lower in exact || lower in learned
    }

    /** Remembers a word the user kept (undid its correction, or picked it as typed). */
    @Synchronized
    fun learn(word: String) {
        val lower = word.lowercase()
        if (lower.isBlank() || lower in exact || !learned.add(lower)) return
        runCatching { learnedFile.appendText("$lower\n") }
    }

    fun suggest(typed: String): Result {
        if (typed.isEmpty() || typed.length > MAX_LENGTH || !typed.all { it.isLetter() || it == '\'' || it == '-' }) {
            return Result(emptyList(), null)
        }
        val lower = typed.lowercase()
        val fold = fold(lower)
        val typedIndex = exact[lower]
        val typedKnown = typedIndex != null || lower in learned
        val typedScore = typedIndex?.let { scores[it] } ?: if (lower in learned) LEARNED_SCORE else 0f

        // Corrections: the same word with accents or apostrophes, or one edit away.
        val corrections = HashMap<Int, Float>()
        fun offer(index: Int?, weight: Float) {
            index ?: return
            if (words[index] == lower) return
            val score = scores[index] * weight
            if (score > (corrections[index] ?: 0f)) corrections[index] = score
        }
        offer(folded[fold], FOLD_WEIGHT)
        if (fold.length >= 2) edits(fold) { candidate, weight -> offer(folded[candidate], weight) }
        val ranked = corrections.entries.sortedByDescending { it.value }

        var correction: String? = null
        val best = ranked.firstOrNull()
        if (best != null) {
            val foldOnly = fold(words[best.key]) == fold
            val replace = when {
                // Only accents or an apostrophe differ: fix it unless the typed spelling is
                // itself a common word ("esta" and "está" are both words).
                foldOnly -> !typedKnown || best.value > typedScore * 20
                // One letter off: only for unknown words, and not for one or two letters.
                else -> !typedKnown && fold.length >= 3
            }
            if (replace) correction = words[best.key]
        }
        if (english && lower == "i") correction = "i"

        // Completions: commoner words that start with what was typed.
        val completions = completions(fold, if (correction != null) 1 else 2)
            .filter { words[it] != lower && words[it] != correction }

        val list = ArrayList<String>(3)
        if (correction != null) {
            list += typed
            list += display(typed, correction)
            (ranked.drop(1).map { it.key }.filter { words[it] != correction } + completions)
                .firstOrNull()?.let { list += display(typed, words[it]) }
            return Result(list.distinct(), display(typed, correction).takeIf { it != typed })
        }
        list += typed
        completions.forEach { list += display(typed, words[it]) }
        if (list.size < 3) ranked.map { it.key }.forEach { if (list.size < 3) list += display(typed, words[it]) }
        return Result(list.distinct(), null)
    }

    /** The commonest words whose folded spelling starts with [prefix] and is longer. */
    private fun completions(prefix: String, count: Int): List<Int> {
        if (prefix.isEmpty()) return emptyList()
        var low = 0
        var high = sortedFolds.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (sortedFolds[mid] < prefix) low = mid + 1 else high = mid
        }
        val top = ArrayList<Int>(count + 1)
        var i = low
        while (i < sortedFolds.size && sortedFolds[i].startsWith(prefix)) {
            if (sortedFolds[i].length > prefix.length) {
                val index = sortedIndex[i]
                if (top.size < count || scores[index] > scores[top.last()]) {
                    top += index
                    top.sortByDescending { scores[it] }
                    if (top.size > count) top.removeAt(top.lastIndex)
                }
            }
            i++
        }
        return top
    }

    /** The word as it should appear: the typed capitalisation, and "I" in English. */
    private fun display(typed: String, word: String): String {
        val base = if (english && (word == "i" || word.startsWith("i'"))) "I" + word.substring(1) else word
        return when {
            typed.length > 1 && typed.all { !it.isLetter() || it.isUpperCase() } -> base.uppercase()
            typed.first().isUpperCase() -> base.replaceFirstChar { it.uppercaseChar() }
            else -> base
        }
    }

    companion object {
        private const val MAX_LENGTH = 32
        private const val FOLD_WEIGHT = 1f
        private const val LEARNED_SCORE = 1e-5f
        val LANGUAGES = listOf("en" to "English", "pt" to "Português (Brasil)")

        fun fold(word: String): String {
            val decomposed = Normalizer.normalize(word.lowercase(), Normalizer.Form.NFD)
            val out = StringBuilder(decomposed.length)
            for (c in decomposed) {
                if (c == '\'' || c == '’' || Character.getType(c) == Character.NON_SPACING_MARK.toInt()) continue
                out.append(c)
            }
            return out.toString()
        }

        fun load(context: Context, languages: List<String>): Dictionary {
            val words = ArrayList<String>(80_000)
            val scores = ArrayList<Float>(80_000)
            val exact = HashMap<String, Int>(120_000)
            for (language in languages) {
                val lines = runCatching {
                    context.assets.open("dict/$language.txt").bufferedReader().readLines()
                }.getOrDefault(emptyList())
                val parsed = lines.mapNotNull { line ->
                    val tab = line.indexOf('\t')
                    if (tab <= 0) null else line.substring(0, tab) to (line.substring(tab + 1).toLongOrNull() ?: 0L)
                }
                val total = parsed.sumOf { it.second }.coerceAtLeast(1).toFloat()
                for ((word, count) in parsed) {
                    val score = count / total
                    val existing = exact[word]
                    if (existing != null) {
                        if (score > scores[existing]) scores[existing] = score
                    } else {
                        exact[word] = words.size
                        words += word
                        scores += score
                    }
                }
            }
            val scoreArray = scores.toFloatArray()
            val folded = HashMap<String, Int>(words.size * 2)
            val folds = arrayOfNulls<String>(words.size)
            for ((index, word) in words.withIndex()) {
                val fold = fold(word)
                folds[index] = fold
                val current = folded[fold]
                if (current == null || scoreArray[index] > scoreArray[current]) folded[fold] = index
            }
            val order = words.indices.sortedBy { folds[it] }
            return Dictionary(
                words.toTypedArray(), scoreArray, folded, exact,
                Array(order.size) { folds[order[it]]!! }, order.toIntArray(),
                "en" in languages, File(context.filesDir, "keyboard-words.txt"),
            )
        }

        private const val ALPHABET = "abcdefghijklmnopqrstuvwxyz"

        /** Neighbouring keys on QWERTY: a slip to one of them is the likeliest typo. */
        private val NEAR: Map<Char, String> = run {
            val rows = listOf("qwertyuiop", "asdfghjkl", "zxcvbnm")
            val map = HashMap<Char, String>()
            for ((r, row) in rows.withIndex()) for ((c, key) in row.withIndex()) {
                val near = StringBuilder()
                for (dr in -1..1) {
                    val other = rows.getOrNull(r + dr) ?: continue
                    // Rows are offset by about half a key.
                    val shift = if (dr == 0) 0 else if (dr < 0) (if (r == 1) 0 else 1) else (if (r == 0) 0 else -1)
                    for (dc in -1..1) {
                        val col = c + dc + shift
                        if (dr == 0 && dc == 0) continue
                        other.getOrNull(col)?.let { near.append(it) }
                    }
                }
                map[key] = near.toString()
            }
            map
        }

        /** Every spelling one edit from [word], with how likely that typo is. */
        private inline fun edits(word: String, emit: (String, Float) -> Unit) {
            val n = word.length
            for (i in 0 until n) {
                // A letter too many.
                emit(word.removeRange(i, i + 1), 0.15f)
                // Two letters swapped.
                if (i < n - 1 && word[i] != word[i + 1]) {
                    emit(word.substring(0, i) + word[i + 1] + word[i] + word.substring(i + 2), 0.3f)
                }
                // A wrong letter (neighbouring keys first).
                val near = NEAR[word[i]].orEmpty()
                for (c in ALPHABET) {
                    if (c == word[i]) continue
                    emit(word.substring(0, i) + c + word.substring(i + 1), if (c in near) 0.3f else 0.05f)
                }
            }
            // A letter missing.
            for (i in 0..n) for (c in ALPHABET) {
                val doubled = (i > 0 && word[i - 1] == c) || (i < n && word[i] == c)
                emit(word.substring(0, i) + c + word.substring(i), if (doubled) 0.25f else 0.12f)
            }
        }
    }
}
