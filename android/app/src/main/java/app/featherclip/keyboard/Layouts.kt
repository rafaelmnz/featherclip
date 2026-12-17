package app.featherclip.keyboard

/** What a key does. */
sealed interface Action {
    /** Types its text (letters follow Shift). */
    data class Text(val text: String) : Action
    data object Shift : Action
    data object Backspace : Action
    data object Enter : Action
    data object Space : Action
    data class Mode(val mode: Pad) : Action
    data object Emoji : Action
}

data class Key(
    val label: String,
    val action: Action = Action.Text(label),
    /** Width in key units (a letter is 1). */
    val width: Float = 1f,
    /** Long-press choices, the first one preselected. */
    val more: List<String> = emptyList(),
    /** A small hint drawn in the corner (the long-press digit on the top row). */
    val hint: String? = null,
    /** Shift, Backspace, !#1 and the like: drawn darker. */
    val function: Boolean = false,
    /** A key of the number row (shorter, its own colour). */
    val number: Boolean = false,
)

enum class Pad { Letters, Symbols, More, Numbers, Phone }

object Layouts {
    private val ACCENTS = mapOf(
        "a" to "ã á â à ä å æ ª", "e" to "é ê è ë ę ė", "i" to "í î ì ï", "o" to "ó ô õ ò ö ø œ º",
        "u" to "ú ü û ù", "c" to "ç ć č", "n" to "ñ ń", "s" to "ß ś š", "y" to "ý ÿ",
        "z" to "ž ź ż", "l" to "ł", "d" to "đ", "g" to "ğ", "r" to "ř", "t" to "þ",
    ).mapValues { it.value.split(' ') }

    private const val TOP = "qwertyuiop"

    /** The symbol each letter offers first on long press (and shows in its corner, if asked). */
    private val SYMBOLS = mapOf(
        'a' to "!", 's' to "@", 'd' to "#", 'f' to "$", 'g' to "%", 'h' to "^", 'j' to "&", 'k' to "*", 'l' to "(",
        'z' to "-", 'x' to "'", 'c' to "\"", 'v' to ":", 'b' to ";", 'n' to ",", 'm' to "?",
    )
    /** With the number row on, the top row offers symbols instead of digits. */
    private val TOP_SYMBOLS = mapOf(
        'q' to "+", 'w' to "×", 'e' to "÷", 'r' to "=", 't' to "/", 'y' to "_", 'u' to "<", 'i' to ">", 'o' to "[", 'p' to "]",
    )

    private fun letter(c: Char, numberRow: Boolean, hints: Boolean): Key {
        val s = c.toString()
        val digit = TOP.indexOf(c).takeIf { it >= 0 && !numberRow }?.let { ((it + 1) % 10).toString() }
        val symbol = digit ?: (if (numberRow) TOP_SYMBOLS[c] else null) ?: SYMBOLS[c]
        val more = listOfNotNull(symbol) + ACCENTS[s].orEmpty()
        // Digits are always hinted; the other symbols only with Settings › Keyboard › Symbols on keys.
        return Key(s, more = more, hint = if (digit != null || hints) symbol else null)
    }

    private val PERIOD_MORE = listOf("?", "!", ",", "'", "\"", "-", ":", ";", "…", "@", "#", "/")

    /** The bottom row: symbols, comma, a wide space bar, period and the field's action. */
    fun bottom(comma: String = ",", domains: Boolean = false): List<Key> = listOf(
        Key("!#1", Action.Mode(Pad.Symbols), 1.3f, function = true),
        Key(comma, more = if (comma == ",") listOf("!", "?", ";", ":") else emptyList(), function = true),
        Key(" ", Action.Space, 4.8f),
        Key(".", more = if (domains) listOf(".com", ".com.br", ".br", ".net", ".org") else PERIOD_MORE, function = true),
        Key("enter", Action.Enter, 1.3f, function = true),
    )

    /** Letters, with the bottom row's comma and period swapped for "@" and ".com" in email fields. */
    fun letters(numberRow: Boolean, email: Boolean, url: Boolean, hints: Boolean = false): List<List<Key>> {
        val rows = ArrayList<List<Key>>()
        if (numberRow) rows += "1234567890".map { Key(it.toString(), number = true) }
        rows += TOP.map { letter(it, numberRow, hints) }
        rows += "asdfghjkl".map { letter(it, numberRow, hints) }
        rows += listOf(Key("shift", Action.Shift, 1.5f, function = true)) + "zxcvbnm".map { letter(it, numberRow, hints) } +
            Key("backspace", Action.Backspace, 1.5f, function = true)
        rows += when {
            email -> bottom(comma = "@", domains = true)
            url -> bottom(comma = "/", domains = true)
            else -> bottom()
        }
        return rows
    }

    fun symbols(): List<List<Key>> = listOf(
        listOf(
            Key("1", more = listOf("¹", "½", "⅓", "¼", "⅛")), Key("2", more = listOf("²", "⅔")),
            Key("3", more = listOf("³", "¾", "⅜")), Key("4", more = listOf("⁴")), Key("5", more = listOf("⅝")),
            Key("6"), Key("7", more = listOf("⅞")), Key("8"), Key("9"), Key("0", more = listOf("ⁿ", "∅")),
        ),
        listOf(
            Key("@"), Key("#", more = listOf("№")), Key("$", more = listOf("R$", "€", "£", "¥", "¢", "₩", "₹")),
            Key("_"), Key("&"), Key("-", more = listOf("–", "—", "·")), Key("+", more = listOf("±")),
            Key("(", more = listOf("[", "{", "<")), Key(")", more = listOf("]", "}", ">")), Key("/", more = listOf("\\")),
        ),
        listOf(
            Key("1/2", Action.Mode(Pad.More), 1.5f, function = true),
            Key("*", more = listOf("★", "†", "‡")), Key("\"", more = listOf("“", "”", "„", "«", "»")),
            Key("'", more = listOf("‘", "’", "‚", "‹", "›")), Key(":"), Key(";"),
            Key("!", more = listOf("¡")), Key("?", more = listOf("¿", "‽")),
            Key("backspace", Action.Backspace, 1.5f, function = true),
        ),
        listOf(
            Key("ABC", Action.Mode(Pad.Letters), 1.3f, function = true),
            Key(",", function = true), Key(" ", Action.Space, 4.8f), Key(".", more = listOf("…"), function = true),
            Key("enter", Action.Enter, 1.3f, function = true),
        ),
    )

    fun more(): List<List<Key>> = listOf(
        "~ ` | • √ π ÷ × ¶ ∆".split(' ').map { Key(it) },
        "£ € ¥ ^ ° = { } \\ %".split(' ').map { Key(it) },
        listOf(Key("2/2", Action.Mode(Pad.Symbols), 1.5f, function = true)) +
            "© ® ™ ✓ [ ] < >".split(' ').map { Key(it) } + Key("backspace", Action.Backspace, 1.5f, function = true),
        listOf(
            Key("ABC", Action.Mode(Pad.Letters), 1.3f, function = true),
            Key(",", function = true), Key(" ", Action.Space, 4.8f), Key(".", function = true),
            Key("enter", Action.Enter, 1.3f, function = true),
        ),
    )

    /** Number and phone fields. */
    fun numbers(phone: Boolean): List<List<Key>> = listOf(
        listOf(Key("1"), Key("2"), Key("3"), Key(if (phone) "+" else "-", function = true)),
        listOf(Key("4"), Key("5"), Key("6"), Key(if (phone) " " else ".", if (phone) Action.Space else Action.Text("."), function = true)),
        listOf(Key("7"), Key("8"), Key("9"), Key("backspace", Action.Backspace, function = true)),
        listOf(
            if (phone) Key("*#", Action.Text("*"), more = listOf("#", "(", ")", "/", "-", ","), function = true)
            else Key(",", function = true),
            Key("0", more = if (phone) listOf("+") else emptyList()),
            Key(if (phone) "#" else "=", function = true),
            Key("enter", Action.Enter, function = true),
        ),
    )
}
