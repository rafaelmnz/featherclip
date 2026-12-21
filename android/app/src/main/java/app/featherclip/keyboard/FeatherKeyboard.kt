package app.featherclip.keyboard

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.inputmethodservice.InputMethodService
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.ComposeView
import androidx.core.content.FileProvider
import androidx.core.view.inputmethod.EditorInfoCompat
import androidx.core.view.inputmethod.InputConnectionCompat
import androidx.core.view.inputmethod.InputContentInfoCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.savedstate.SavedStateRegistry
import androidx.savedstate.SavedStateRegistryController
import androidx.savedstate.SavedStateRegistryOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import app.featherclip.Clipboard
import app.featherclip.FeatherApp
import app.featherclip.Native
import app.featherclip.ui.ClipItem
import java.io.File
import java.text.BreakIterator
import java.util.concurrent.Executors

enum class Shift { Off, Once, Locked }
enum class Panel { Keys, Emoji, Symbols, Clipboard, Search, Edit }
enum class Enter { Newline, Go, Search, Send, Next, Previous, Done }

/** Everything the keyboard's UI shows; changed on the main thread only. */
class KeyboardState {
    var dark by mutableStateOf(false)
    var pad by mutableStateOf(Pad.Letters)
    var panel by mutableStateOf(Panel.Keys)
    var shift by mutableStateOf(Shift.Off)
    var enter by mutableStateOf(Enter.Newline)
    var numberRow by mutableStateOf(false)
    var email by mutableStateOf(false)
    var url by mutableStateOf(false)
    var suggestions by mutableStateOf(emptyList<String>())
    /** Index in [suggestions] that space will put in (an autocorrection), or -1. */
    var correction by mutableStateOf(-1)
    var latest by mutableStateOf<ClipItem?>(null)
    /** When the latest clip leaves the strip (milliseconds). */
    var latestUntil by mutableStateOf(0L)
    /** The ‹ button hid the predictions for the word being typed. */
    var suggestionsHidden by mutableStateOf(false)
    var clips by mutableStateOf(emptyList<ClipItem>())
    var clipsLoaded by mutableStateOf(false)
    /** Clipboard panel filter: all, pinned, text, link or image. */
    var clipFilter by mutableStateOf("all")
    var query by mutableStateOf("")
    var notice by mutableStateOf<String?>(null)
    /** What the search panel searches: clips, emoji or symbols. */
    var searchTarget by mutableStateOf(Panel.Clipboard)
    var characterResults by mutableStateOf(emptyList<Characters.Glyph>())
    /** The space bar is being dragged: the keys are a touchpad that moves the cursor. */
    var trackpad by mutableStateOf(false)
    /** The touchpad is selecting text (Shift held, or a second finger down). */
    var trackSelecting by mutableStateOf(false)
    /** The field has text selected: the strip shows Cut, Copy, Paste and the like. */
    var hasSelection by mutableStateOf(false)
    /** The Shift key is being held down. */
    var shiftHeld by mutableStateOf(false)
    var spaceLabel by mutableStateOf("")
    /** Index in [suggestions] of an emoji suggestion, or -1. */
    var emojiSlot by mutableStateOf(-1)
    /** Index in [suggestions] of a text shortcut's phrase, or -1. */
    var shortcutSlot by mutableStateOf(-1)
    var hints by mutableStateOf(false)
    var preview by mutableStateOf(true)
    var holdDelay by mutableStateOf(300L)
    /** First and fastest backspace repeat intervals, in milliseconds. */
    var backspaceRepeat by mutableStateOf(70L to 35L)
    var keyHeight by mutableStateOf(54)
    /** Off, left or right. */
    var oneHanded by mutableStateOf("off")
    /** Text editing panel: arrows extend the selection. */
    var selecting by mutableStateOf(false)
}

/**
 * The FeatherClip keyboard: a typing keyboard (QWERTY, accents on long press, symbols,
 * emoji, suggestions and autocorrect in English and Portuguese) with the clipboard history
 * one tap away.
 *
 * While it is the selected keyboard Android lets it read the clipboard in the background,
 * so every copy is recorded and synced without the accessibility capture's focus trick.
 */
class FeatherKeyboard : InputMethodService(), LifecycleOwner, SavedStateRegistryOwner {
    private val registry = LifecycleRegistry(this)
    private val savedState = SavedStateRegistryController.create(this)
    override val lifecycle: Lifecycle get() = registry
    override val savedStateRegistry: SavedStateRegistry get() = savedState.savedStateRegistry

    val ui = KeyboardState()
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "featherclip-keyboard").apply { isDaemon = true } }
    private lateinit var prefs: SharedPreferences
    private var view: View? = null

    @Volatile private var dictionary: Dictionary? = null
    private var dictionaryLanguages: List<String> = emptyList()

    /** The word being typed, shown as composing (underlined) text. */
    private val word = StringBuilder()
    private var suggest = false
    private var autocorrect = false
    private var info: EditorInfo? = null
    private var undo: Undo? = null
    /** A space added after a picked suggestion: punctuation typed next replaces it. */
    private var pickedSpace = false
    private var lastSpace = 0L
    private var lastShiftTap = 0L
    private var haptics = true
    private var sound = false
    private var dismissedLatest = -1
    private var emojiSuggestions = true
    private var shortcuts: Map<String, String> = emptyMap()

    private class Undo(val typed: String, val corrected: String, var separator: String)

    /** The app asked for no learning (incognito tabs, private fields). */
    private var incognito = false

    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener { onClipboardChanged() }

    override fun onCreate() {
        super.onCreate()
        savedState.performAttach()
        savedState.performRestore(null)
        registry.currentState = Lifecycle.State.RESUMED
        prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        FeatherApp.start(this)
        active = true
        runCatching { getSystemService(ClipboardManager::class.java).addPrimaryClipChangedListener(clipListener) }
        worker.execute { loadDictionary() }
    }

    override fun onDestroy() {
        active = false
        runCatching { getSystemService(ClipboardManager::class.java).removePrimaryClipChangedListener(clipListener) }
        registry.currentState = Lifecycle.State.DESTROYED
        worker.shutdown()
        super.onDestroy()
    }

    override fun onEvaluateFullscreenMode(): Boolean = false

    /** Height in pixels of the strip above the keys where the selection menu floats. */
    var menuAreaHeight = 0

    override fun onComputeInsets(outInsets: InputMethodService.Insets) {
        super.onComputeInsets(outInsets)
        val decor = window.window?.decorView ?: return
        if (view == null || !isInputViewShown || menuAreaHeight <= 0) return
        // The app lays out above the keys, under the (transparent) menu strip, and taps there
        // reach the app unless the menu is showing.
        val top = outInsets.contentTopInsets + menuAreaHeight
        outInsets.contentTopInsets = top
        outInsets.visibleTopInsets = top
        val menu = ui.hasSelection && !ui.trackpad && ui.panel != Panel.Edit
        outInsets.touchableInsets = InputMethodService.Insets.TOUCHABLE_INSETS_REGION
        outInsets.touchableRegion.set(0, if (menu) top - menuAreaHeight else top, decor.width, decor.height)
    }

    override fun onCreateInputView(): View {
        window.window?.decorView?.let {
            it.setViewTreeLifecycleOwner(this)
            it.setViewTreeSavedStateRegistryOwner(this)
        }
        return ComposeView(this).apply {
            setViewTreeLifecycleOwner(this@FeatherKeyboard)
            setViewTreeSavedStateRegistryOwner(this@FeatherKeyboard)
            setContent { KeyboardUi(ui, this@FeatherKeyboard) }
        }.also { view = it }
    }

    override fun onStartInputView(editor: EditorInfo, restarting: Boolean) {
        super.onStartInputView(editor, restarting)
        // Bank apps that refuse other keyboards get the phone's own keyboard instead.
        SafeApps.handOffFromKeyboard(this, editor.packageName)?.let { id ->
            runCatching { switchInputMethod(id) }.onSuccess { return }
        }
        info = editor
        incognito = editor.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING != 0
        cursor = editor.initialSelEnd
        selectionStart = editor.initialSelStart
        word.clear()
        undo = null
        pickedSpace = false
        readSettings()

        val type = editor.inputType
        val variation = type and InputType.TYPE_MASK_VARIATION
        val klass = type and InputType.TYPE_MASK_CLASS
        val password = klass == InputType.TYPE_CLASS_TEXT && variation in PASSWORDS ||
            klass == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
        ui.email = klass == InputType.TYPE_CLASS_TEXT &&
            (variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS)
        ui.url = klass == InputType.TYPE_CLASS_TEXT && variation == InputType.TYPE_TEXT_VARIATION_URI
        suggest = klass == InputType.TYPE_CLASS_TEXT && !password && !ui.email && !ui.url &&
            type and InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS == 0 && prefs.getBoolean(SUGGESTIONS, true)
        autocorrect = suggest && prefs.getBoolean(AUTOCORRECT, true) &&
            variation != InputType.TYPE_TEXT_VARIATION_PERSON_NAME && variation != InputType.TYPE_TEXT_VARIATION_POSTAL_ADDRESS
        ui.numberRow = prefs.getBoolean(NUMBER_ROW, true) || password
        ui.pad = when (klass) {
            InputType.TYPE_CLASS_NUMBER, InputType.TYPE_CLASS_DATETIME -> Pad.Numbers
            InputType.TYPE_CLASS_PHONE -> Pad.Phone
            else -> if (restarting && ui.pad in setOf(Pad.Symbols, Pad.More)) ui.pad else Pad.Letters
        }
        if (!restarting) ui.panel = Panel.Keys
        ui.enter = enterFor(editor)
        clearSuggestions()
        if (ui.shift != Shift.Locked) ui.shift = Shift.Off
        updateShift()
        worker.execute {
            if (dictionaryLanguages != languages() || reloadWords) loadDictionary()
            runCatching { Clipboard.capture(this) }
            refreshLatest()
        }
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        super.onFinishInputView(finishingInput)
        if (word.isNotEmpty()) currentInputConnection?.finishComposingText()
        word.clear()
        clearSuggestions()
        if (ui.panel == Panel.Search) ui.panel = ui.searchTarget
        if (ui.panel == Panel.Edit) ui.panel = Panel.Keys
        ui.trackpad = false
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        // Dark mode switched while the keyboard is open.
        readSettings()
    }

    override fun onUpdateSelection(
        oldSelStart: Int, oldSelEnd: Int, newSelStart: Int, newSelEnd: Int, candidatesStart: Int, candidatesEnd: Int,
    ) {
        super.onUpdateSelection(oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd)
        cursor = newSelEnd
        selectionStart = newSelStart
        ui.hasSelection = newSelStart != newSelEnd
        // The cursor moved away from the word being typed (a tap in the text): leave it as it is.
        if (word.isNotEmpty() && (newSelStart != newSelEnd || candidatesEnd != newSelEnd || candidatesStart < 0)) {
            currentInputConnection?.finishComposingText()
            word.clear()
            clearSuggestions()
        }
        if (word.isEmpty()) updateShift()
    }

    // ----- Settings ---------------------------------------------------------------------------

    private fun readSettings() {
        haptics = prefs.getBoolean(HAPTICS, true)
        sound = prefs.getBoolean(SOUND, false)
        ui.hints = prefs.getBoolean(HINTS, true)
        ui.preview = prefs.getBoolean(PREVIEW, true)
        ui.holdDelay = prefs.getInt(HOLD_DELAY, 300).toLong()
        ui.backspaceRepeat = when (prefs.getInt(BACKSPACE_SPEED, 1)) {
            0 -> 110L to 60L
            2 -> 45L to 20L
            else -> 70L to 35L
        }
        ui.keyHeight = when (prefs.getInt(HEIGHT, 1)) {
            0 -> 48
            2 -> 60
            else -> 54
        }
        ui.oneHanded = prefs.getString(ONE_HANDED, "off") ?: "off"
        emojiSuggestions = prefs.getBoolean(SUGGEST_EMOJI, true)
        shortcuts = shortcuts(this)
        // Settings › Keyboard › Theme: follows the phone's dark mode unless set otherwise.
        ui.dark = when (prefs.getInt(THEME, 1)) {
            0 -> false
            2 -> true
            else -> resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        }
    }

    private fun languages(): List<String> = languages(this)

    private fun loadDictionary() {
        reloadWords = false
        val languages = languages()
        dictionary = Dictionary.load(this, languages)
        dictionaryLanguages = languages
        val label = languages.joinToString(" · ") { it.uppercase() }
        main.post { ui.spaceLabel = label }
    }

    private fun enterFor(editor: EditorInfo): Enter {
        val options = editor.imeOptions
        val multiline = editor.inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE != 0
        if (options and EditorInfo.IME_FLAG_NO_ENTER_ACTION != 0) return Enter.Newline
        return when (options and EditorInfo.IME_MASK_ACTION) {
            EditorInfo.IME_ACTION_GO -> Enter.Go
            EditorInfo.IME_ACTION_SEARCH -> Enter.Search
            EditorInfo.IME_ACTION_SEND -> Enter.Send
            EditorInfo.IME_ACTION_NEXT -> Enter.Next
            EditorInfo.IME_ACTION_PREVIOUS -> Enter.Previous
            EditorInfo.IME_ACTION_DONE -> if (multiline) Enter.Newline else Enter.Done
            else -> if (multiline) Enter.Newline else Enter.Done
        }
    }

    // ----- Feedback ---------------------------------------------------------------------------

    fun feedback(kind: Int = AudioManager.FX_KEYPRESS_STANDARD) {
        if (haptics) view?.performHapticFeedback(android.view.HapticFeedbackConstants.KEYBOARD_TAP)
        if (sound) runCatching { getSystemService(AudioManager::class.java).playSoundEffect(kind, -1f) }
    }

    // ----- Typing -----------------------------------------------------------------------------

    fun onKey(action: Action) {
        when (action) {
            is Action.Text -> type(action.text)
            Action.Space -> space()
            Action.Backspace -> backspace()
            Action.Enter -> enter()
            Action.Shift -> shift()
            is Action.Mode -> {
                if (ui.panel == Panel.Emoji) ui.panel = Panel.Keys
                ui.pad = action.mode
                if (action.mode == Pad.Letters) updateShift()
            }
            Action.Emoji -> if (ui.panel != Panel.Search) openEmoji()
        }
    }

    /** Text from a key or a long-press choice. */
    fun type(text: String) {
        if (ui.panel == Panel.Search) {
            ui.query += applyShift(text)
            afterShiftedLetter(text)
            searchChanged()
            return
        }
        val ic = currentInputConnection ?: return
        val c = text.singleOrNull()
        if (c != null && suggest && (c.isLetter() || (c == '\'' || c == '-') && word.isNotEmpty())) {
            undo = null
            pickedSpace = false
            word.append(applyShift(text))
            ic.setComposingText(word, 1)
            afterShiftedLetter(text)
            requestSuggestions()
            return
        }
        if (c != null && c.isLetter()) {
            ic.commitText(applyShift(text), 1)
            afterShiftedLetter(text)
            return
        }
        separator(text, correct = c != null && !c.isLetterOrDigit())
    }

    private fun applyShift(text: String): String {
        if (ui.shiftHeld) shiftUsed = true
        return if ((ui.shift != Shift.Off || ui.shiftHeld) && ui.pad == Pad.Letters) text.uppercase() else text
    }

    private fun afterShiftedLetter(text: String) {
        if (ui.shift == Shift.Once && text.any { it.isLetter() }) ui.shift = Shift.Off
    }

    /** Ends the word (correcting it if asked) and types [text] after it. */
    private fun separator(text: String, correct: Boolean) {
        val ic = currentInputConnection ?: return
        ic.beginBatchEdit()
        commitWord(correct)
        if (pickedSpace && text.length == 1 && text[0] in ".,!?;:)") {
            val before = ic.getTextBeforeCursor(1, 0)
            if (before == " ") ic.deleteSurroundingText(1, 0)
        }
        pickedSpace = false
        ic.commitText(text, 1)
        undo?.separator = text
        ic.endBatchEdit()
        updateShift()
    }

    /** Puts the composing word in the text, corrected if [correct] and autocorrect is on. */
    private fun commitWord(correct: Boolean) {
        val ic = currentInputConnection ?: return
        if (word.isEmpty()) {
            undo = null
            return
        }
        val typed = word.toString()
        val corrected = if (correct && autocorrect) dictionary?.suggest(typed)?.correction else null
        ic.commitText(corrected ?: typed, 1)
        undo = if (corrected != null && corrected != typed) Undo(typed, corrected, "") else null
        word.clear()
        clearSuggestions()
    }

    private fun space() {
        val ic = currentInputConnection ?: return
        if (ui.panel == Panel.Search) {
            ui.query += " "
            searchChanged()
            return
        }
        val now = System.currentTimeMillis()
        // Two spaces end a sentence: "word  " becomes "word. ".
        if (suggest && word.isEmpty() && now - lastSpace < 450) {
            val before = ic.getTextBeforeCursor(2, 0)?.toString().orEmpty()
            if (before.length == 2 && before[1] == ' ' && before[0].isLetterOrDigit()) {
                ic.deleteSurroundingText(1, 0)
                ic.commitText(". ", 1)
                lastSpace = 0
                undo = null
                pickedSpace = false
                updateShift()
                return
            }
        }
        separator(" ", correct = true)
        lastSpace = now
    }

    fun backspace() {
        if (ui.panel == Panel.Search) {
            ui.query = ui.query.dropLast(1)
            searchChanged()
            return
        }
        val ic = currentInputConnection ?: return
        pickedSpace = false
        if (!ic.getSelectedText(0).isNullOrEmpty()) {
            ic.commitText("", 1)
            return
        }
        if (word.isNotEmpty()) {
            word.setLength(word.length - 1)
            if (word.isEmpty()) {
                ic.commitText("", 1)
                clearSuggestions()
                updateShift()
            } else {
                ic.setComposingText(word, 1)
                requestSuggestions()
            }
            return
        }
        // Right after an autocorrection: put back what was typed, and learn it.
        undo?.let { undo ->
            this.undo = null
            val expected = undo.corrected + undo.separator
            if (ic.getTextBeforeCursor(expected.length, 0)?.toString() == expected) {
                ic.deleteSurroundingText(expected.length, 0)
                if (!incognito) dictionary?.let { dictionary -> worker.execute { dictionary.learn(undo.typed) } }
                word.append(undo.typed)
                ic.setComposingText(word, 1)
                requestSuggestions()
                return
            }
        }
        val before = ic.getTextBeforeCursor(32, 0)?.toString()
        if (before.isNullOrEmpty()) {
            sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
            return
        }
        // One character as people see it (an emoji can be several code points).
        val breaks = BreakIterator.getCharacterInstance().apply { setText(before) }
        val start = breaks.preceding(before.length).takeIf { it != BreakIterator.DONE } ?: (before.length - 1)
        ic.deleteSurroundingText(before.length - start, 0)
        // Back at the end of a word: pick it up again, so its suggestions come back.
        val rest = before.substring(0, start)
        val after = ic.getTextAfterCursor(1, 0)?.toString().orEmpty()
        if (suggest && (after.isEmpty() || !after[0].isLetter())) {
            val tail = rest.takeLastWhile { it.isLetter() || it == '\'' }
            if (tail.isNotEmpty() && tail.first().isLetter()) {
                ic.beginBatchEdit()
                ic.deleteSurroundingText(tail.length, 0)
                word.append(tail)
                ic.setComposingText(word, 1)
                ic.endBatchEdit()
                requestSuggestions()
                return
            }
        }
        updateShift()
    }

    private fun enter() {
        if (ui.panel == Panel.Search) {
            ui.panel = ui.searchTarget
            return
        }
        val ic = currentInputConnection ?: return
        commitWord(correct = true)
        undo = null
        pickedSpace = false
        val editor = info
        if (ui.enter == Enter.Newline || editor == null) {
            sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
        } else {
            ic.performEditorAction(editor.imeOptions and EditorInfo.IME_MASK_ACTION)
        }
        updateShift()
    }

    private fun shift() {
        val now = System.currentTimeMillis()
        ui.shift = when (ui.shift) {
            Shift.Off -> Shift.Once
            Shift.Once -> if (now - lastShiftTap < 400) Shift.Locked else Shift.Off
            Shift.Locked -> Shift.Off
        }
        lastShiftTap = now
    }

    /** Capitalises the next letter where the field asks for it (sentence starts). */
    private fun updateShift() {
        if (ui.shift == Shift.Locked || ui.panel == Panel.Search) return
        val editor = info ?: return
        val caps = suggest && (currentInputConnection?.getCursorCapsMode(editor.inputType) ?: 0) != 0
        ui.shift = if (caps) Shift.Once else Shift.Off
    }

    /** Puts a suggestion from the strip in place of the word being typed. */
    fun pick(index: Int) {
        val ic = currentInputConnection ?: return
        val choice = ui.suggestions.getOrNull(index) ?: return
        if (index == 0 && choice == word.toString() && !incognito) dictionary?.let { d -> worker.execute { d.learn(choice) } }
        ic.beginBatchEdit()
        if (index == ui.emojiSlot) {
            // The word stays (corrected, as space would), followed by the emoji.
            val corrected = ui.suggestions.getOrNull(ui.correction)?.takeIf { ui.correction >= 0 }
            ic.commitText(corrected ?: word.toString(), 1)
            ic.commitText(" $choice", 1)
        } else {
            ic.commitText(choice, 1)
        }
        ic.commitText(" ", 1)
        ic.endBatchEdit()
        word.clear()
        undo = null
        pickedSpace = true
        clearSuggestions()
        updateShift()
    }

    private fun requestSuggestions() {
        val typed = word.toString()
        val dictionary = dictionary ?: return
        worker.execute {
            val result = dictionary.suggest(typed)
            var list = result.suggestions
            // A text shortcut's phrase goes in the middle.
            val phrase = shortcuts[typed.lowercase()]
            if (phrase != null) list = (listOf(typed, phrase) + list.drop(1)).distinct().take(3)
            val emoji = if (emojiSuggestions) {
                listOfNotNull(typed, result.correction).firstNotNullOfOrNull { candidate ->
                    EmojiWords.forWord(candidate) ?: Characters.emojiFor(this, candidate)
                }
            } else {
                null
            }
            if (emoji != null) list = (list.take(2) + emoji)
            main.post {
                if (word.toString() != typed) return@post
                ui.suggestions = list
                ui.correction = if (autocorrect && result.correction != null && phrase == null) list.indexOf(result.correction) else -1
                ui.emojiSlot = if (emoji != null) list.lastIndex else -1
                ui.shortcutSlot = if (phrase != null) list.indexOf(phrase) else -1
            }
        }
    }

    private fun clearSuggestions() {
        ui.suggestionsHidden = false
        ui.suggestions = emptyList()
        ui.correction = -1
        ui.emojiSlot = -1
        ui.shortcutSlot = -1
    }

    // ----- Emoji ------------------------------------------------------------------------------

    fun openEmoji() {
        commitWord(correct = false)
        ui.panel = Panel.Emoji
    }

    /** The symbols panel: the desktop app's math, arrows, units, Greek and other symbols. */
    fun openSymbols() {
        commitWord(correct = false)
        ui.panel = Panel.Symbols
    }

    /** Types an emoji or symbol from a panel or its search. */
    fun typeCharacter(glyph: String, symbol: Boolean) {
        val ic = currentInputConnection ?: return
        commitWord(correct = false)
        pickedSpace = false
        undo = null
        ic.commitText(glyph, 1)
        worker.execute { Characters.remember(this, symbol, glyph) }
    }

    // ----- Touchpad (hold or slide the space bar, or slide sideways from a letter) --------------

    /** Cursor position as the editor last reported it. */
    private var cursor = -1
    private var selectionStart = -1
    private var track: Track? = null
    private var lastFallback = 0 to 0

    /** A touchpad drag: the cursor it started from, how far it can go, and the drag's last steps. */
    private class Track(var base: Int, var min: Int, var max: Int, var x: Int, var y: Int, var offsetX: Int, var rebase: Boolean) {
        /** Where the selection started, while selecting. */
        var anchor: Int? = null
        /** Where the cursor (the selection's moving end) is now. */
        var position = base
    }

    fun trackpad(on: Boolean) {
        if (on) {
            if (word.isNotEmpty()) {
                currentInputConnection?.finishComposingText()
                word.clear()
                clearSuggestions()
            }
            undo = null
            pickedSpace = false
            lastFallback = 0 to 0
            track = newTrack(0)
        } else {
            track = null
            if (!ui.shiftHeld) updateShift()
        }
        ui.trackpad = on
        ui.trackSelecting = false
        if (!on) extraFingers = 0
    }

    private fun newTrack(offsetX: Int): Track? {
        val ic = currentInputConnection ?: return null
        if (cursor < 0) return null
        val first = if (selectionStart in 0..cursor) selectionStart else cursor
        val last = maxOf(cursor, selectionStart)
        val before = ic.getTextBeforeCursor(TRACK_LIMIT, 0)?.length ?: return null
        val after = ic.getTextAfterCursor(TRACK_LIMIT, 0)?.length ?: return null
        return Track(cursor, first - before, last + after, offsetX, 0, offsetX, false)
    }

    /**
     * The finger is [x] character steps and [y] lines from where the drag started. Sideways
     * moves set the selection directly (smooth, no key events); up and down go through the
     * arrow keys, after which sideways moves start again from wherever the cursor landed.
     */
    fun trackTo(x: Int, y: Int, select: Boolean) {
        val ic = currentInputConnection ?: return
        if (select && !ui.trackSelecting) ui.trackSelecting = true
        val t = track
        if (t == null) {
            // The editor doesn't share its text: arrow keys instead.
            moveKeys(x - lastFallback.first, y - lastFallback.second, select)
            lastFallback = x to y
            return
        }
        // Once a drag starts selecting it keeps selecting, even after Shift or the second
        // finger lifts, until the drag ends; the selection then stays.
        if (select && t.anchor == null) t.anchor = t.position
        if (y != t.y) {
            moveKeys(0, y - t.y, select)
            t.y = y
            t.rebase = true
            t.offsetX = x
            t.x = x
            return
        }
        if (x == t.x) return
        if (t.rebase) {
            newTrack(t.offsetX)?.let { fresh ->
                // The arrow keys moved the selection's moving end.
                t.base = if (t.anchor != null && cursor == t.anchor) selectionStart else cursor
                t.min = fresh.min
                t.max = fresh.max
            }
            t.rebase = false
        }
        t.x = x
        val target = (t.base + (x - t.offsetX)).coerceIn(t.min, t.max)
        t.position = target
        ic.setSelection(t.anchor ?: target, target)
    }

    private fun moveKeys(dx: Int, dy: Int, select: Boolean) {
        val ic = currentInputConnection ?: return
        fun press(code: Int) {
            val now = android.os.SystemClock.uptimeMillis()
            val meta = if (select) KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON else 0
            ic.sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, code, 0, meta))
            ic.sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_UP, code, 0, meta))
        }
        repeat(kotlin.math.abs(dx)) { press(if (dx < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT) }
        repeat(kotlin.math.abs(dy)) { press(if (dy < 0) KeyEvent.KEYCODE_DPAD_UP else KeyEvent.KEYCODE_DPAD_DOWN) }
    }

    /** A second finger on the keys while the touchpad is on: it selects text, like Shift. */
    fun extraFinger(down: Boolean) {
        extraFingers = (extraFingers + if (down) 1 else -1).coerceAtLeast(0)
    }

    var extraFingers = 0
        private set

    /** Shift pressed or released. A Shift held while the touchpad selects (or a letter is typed) is not a tap. */
    fun shiftDown() {
        ui.shiftHeld = true
        shiftUsed = false
    }

    fun shiftUp() {
        ui.shiftHeld = false
        if (!shiftUsed) shift() else updateShift()
    }

    private var shiftUsed = false

    /** The touchpad moved with Shift held: Shift acted as a modifier. */
    fun shiftUsedForSelection() {
        shiftUsed = true
    }

    fun openSettings() {
        val intent = android.content.Intent(this, app.featherclip.MainActivity::class.java)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
            .putExtra(app.featherclip.MainActivity.EXTRA_SCREEN, "Keyboard")
        runCatching { startActivity(intent) }
    }

    // ----- Toolbar tools ----------------------------------------------------------------------

    /** Hands over to the phone's voice typing (Google or Samsung), which comes back by itself. */
    fun voiceInput() {
        commitWord(correct = false)
        val imm = getSystemService(InputMethodManager::class.java)
        val voice = imm.enabledInputMethodList.firstNotNullOfOrNull { method ->
            imm.getEnabledInputMethodSubtypeList(method, true).firstOrNull { it.mode == "voice" }?.let { method to it }
        }
        if (voice == null) {
            notice("No voice typing is turned on. Turn on Google voice typing in Settings › Keyboard list.")
            return
        }
        runCatching { switchInputMethod(voice.first.id, voice.second) }
            .onFailure { notice("Voice typing didn't start") }
    }

    fun openEdit() {
        commitWord(correct = false)
        ui.selecting = false
        ui.panel = Panel.Edit
    }

    /** Text editing panel: arrows, Home and End (extending the selection while Select is on). */
    fun editKey(code: Int) {
        val ic = currentInputConnection ?: return
        val now = android.os.SystemClock.uptimeMillis()
        val meta = if (ui.selecting) KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON else 0
        ic.sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, code, 0, meta))
        ic.sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_UP, code, 0, meta))
    }

    fun editAction(id: Int) {
        val ic = currentInputConnection ?: return
        ic.performContextMenuAction(id)
        if (id == android.R.id.copy || id == android.R.id.cut || id == android.R.id.paste) ui.selecting = false
    }

    /** Translate the selected text (Google Translate, or any app that translates). */
    fun translateSelection() {
        val text = currentInputConnection?.getSelectedText(0)?.toString()?.takeIf { it.isNotBlank() } ?: return
        val process = android.content.Intent(android.content.Intent.ACTION_PROCESS_TEXT)
            .setType("text/plain")
            .putExtra(android.content.Intent.EXTRA_PROCESS_TEXT, text)
            .putExtra(android.content.Intent.EXTRA_PROCESS_TEXT_READONLY, true)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        val google = android.content.Intent(process).setPackage("com.google.android.apps.translate")
        val translate = android.content.Intent(android.content.Intent.ACTION_TRANSLATE)
            .putExtra(android.content.Intent.EXTRA_TEXT, text)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        val started = listOf(google, translate).any { intent -> runCatching { startActivity(intent) }.isSuccess }
        if (!started) notice("No translation app is installed")
    }

    /** Share the selected text. */
    fun shareSelection() {
        val text = currentInputConnection?.getSelectedText(0)?.toString()?.takeIf { it.isNotBlank() } ?: return
        val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain")
            .putExtra(android.content.Intent.EXTRA_TEXT, text)
        runCatching {
            startActivity(android.content.Intent.createChooser(send, null).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    fun setOneHanded(side: String) {
        ui.oneHanded = side
        prefs.edit().putString(ONE_HANDED, side).apply()
    }

    // ----- Clipboard --------------------------------------------------------------------------

    private fun onClipboardChanged() {
        worker.execute {
            runCatching { Clipboard.capture(this) }
            refreshLatest(copied = true)
            if (ui.panel == Panel.Clipboard || ui.panel == Panel.Search) loadClipsNow()
        }
    }

    /** The newest clip, offered in the strip for a few minutes after it was copied. */
    /**
     * The newest clip, offered above the keys for ten seconds after it was copied (or until it
     * is pasted or dismissed). [copied]: a copy just happened, so the ten seconds start now.
     */
    private fun refreshLatest(copied: Boolean = false) {
        val newest = runCatching {
            ClipItem.list(Native.array("history", "query" to "", "filter" to null, "limit" to 3)).firstOrNull { it.kind != "file" }
        }.getOrNull()
        main.post {
            val now = System.currentTimeMillis()
            if (newest == null || newest.id == dismissedLatest) {
                ui.latest = null
                return@post
            }
            val until = maxOf(newest.savedAt * 1000 + LATEST_MS, if (copied && newest.id != ui.latest?.id) now + LATEST_MS else 0L)
            if (until > now) {
                if (newest.id != ui.latest?.id) ui.latestUntil = until
                ui.latest = newest
            } else {
                ui.latest = null
            }
        }
    }

    fun openClipboard() {
        commitWord(correct = false)
        ui.query = ""
        ui.panel = Panel.Clipboard
        loadClips()
    }

    fun openSearch(target: Panel) {
        ui.searchTarget = target
        ui.query = ""
        ui.characterResults = emptyList()
        ui.panel = Panel.Search
        ui.shift = Shift.Off
        ui.pad = Pad.Letters
        if (target == Panel.Clipboard) loadClips()
    }

    fun leaveSearch() {
        ui.query = ""
        ui.panel = ui.searchTarget
        if (ui.searchTarget == Panel.Clipboard) loadClips()
    }

    fun searchChanged() {
        val target = ui.searchTarget
        if (target == Panel.Clipboard) {
            loadClips()
            return
        }
        val query = ui.query
        worker.execute {
            val found = Characters.search(this, target == Panel.Symbols, query)
            main.post { if (ui.query == query) ui.characterResults = found }
        }
    }

    fun closePanel() {
        ui.panel = Panel.Keys
        ui.query = ""
        updateShift()
    }

    fun loadClips() {
        worker.execute { loadClipsNow() }
    }

    private fun loadClipsNow() {
        val query = ui.query
        val filter = ui.clipFilter
        val kind = filter.takeIf { it in setOf("text", "link", "image") }
        val list = runCatching {
            ClipItem.list(Native.array("history", "query" to query, "filter" to kind, "limit" to 300))
                .filter { it.kind != "file" && (filter != "pinned" || it.pinned) }
        }.getOrDefault(emptyList())
        main.post {
            if (ui.query == query && ui.clipFilter == filter) {
                ui.clips = list
                ui.clipsLoaded = true
            }
        }
    }

    fun thumbnail(item: ClipItem): ByteArray? =
        runCatching { Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint) }.getOrNull()

    /** Types a clip into the field (images go in as content where the app takes them). */
    fun paste(item: ClipItem) {
        dismissedLatest = item.id
        ui.latest = null
        commitWord(correct = false)
        worker.execute {
            val locked = getSystemService(android.app.KeyguardManager::class.java)?.isKeyguardLocked == true
            if (locked && item.private) {
                main.post { notice("Unlock the phone to paste private text") }
                return@execute
            }
            val clip = runCatching { Native.obj("use", "id" to item.id) }.getOrNull() ?: return@execute
            if (item.kind == "image") {
                val png = thumbnail(item) ?: return@execute
                main.post { pasteImage(png) }
            } else {
                val text = clip.optString("body")
                main.post {
                    currentInputConnection?.commitText(text, 1)
                    pickedSpace = false
                    undo = null
                    if (ui.panel != Panel.Keys) closePanel() else updateShift()
                }
            }
        }
    }

    private fun pasteImage(png: ByteArray) {
        val editor = info
        val ic = currentInputConnection
        val types = editor?.let { EditorInfoCompat.getContentMimeTypes(it) }.orEmpty()
        val accepts = types.any { ClipDescription.compareMimeTypes("image/png", it) }
        if (editor != null && ic != null && accepts) {
            val folder = File(cacheDir, "keyboard").apply { mkdirs() }
            folder.listFiles()?.sortedBy { it.lastModified() }?.dropLast(4)?.forEach { it.delete() }
            val file = File.createTempFile("paste-", ".png", folder).apply { writeBytes(png) }
            val uri = FileProvider.getUriForFile(this, "app.featherclip.files", file)
            val content = InputContentInfoCompat(uri, ClipDescription("Image", arrayOf("image/png")), null)
            val ok = InputConnectionCompat.commitContent(
                ic, editor, content, InputConnectionCompat.INPUT_CONTENT_GRANT_READ_URI_PERMISSION, null,
            )
            if (ok) {
                if (ui.panel != Panel.Keys) closePanel()
                return
            }
        }
        // The app doesn't take images from keyboards: leave it on the clipboard instead.
        worker.execute { Clipboard.writeImage(this, png) }
        notice("Image copied. This app only takes images by paste: long-press the field and tap Paste.")
    }

    fun togglePin(item: ClipItem) = worker.execute {
        runCatching { Native.request("pin", "id" to item.id) }
        loadClipsNow()
    }

    fun delete(item: ClipItem) = worker.execute {
        runCatching { Native.request("delete", "id" to item.id) }
        loadClipsNow()
        refreshLatest()
    }

    /** ‹ in the strip: back to the tools while this word is typed. */
    fun hideSuggestions() {
        ui.suggestionsHidden = true
    }

    fun openGif() {
        notice("GIFs need a GIF service. Coming next.")
    }

    fun dismissLatest() {
        dismissedLatest = ui.latest?.id ?: -1
        ui.latest = null
    }

    private fun notice(text: String) {
        ui.notice = text
        main.removeCallbacks(clearNotice)
        main.postDelayed(clearNotice, 4000)
    }

    private val clearNotice = Runnable { ui.notice = null }

    companion object {
        /** True while FeatherClip is the keyboard in use (it then records copies itself). */
        @Volatile var active = false
            private set

        /** Settings › Keyboard › Forget learned words: reload the word lists next time. */
        @Volatile var reloadWords = false

        const val PREFS = "keyboard"
        const val NUMBER_ROW = "number-row"
        const val SUGGESTIONS = "suggestions"
        const val AUTOCORRECT = "autocorrect"
        const val HAPTICS = "haptics"
        const val SOUND = "sound"
        const val LANGUAGES = "languages"
        const val HINTS = "symbol-hints"
        const val THEME = "theme"
        const val PREVIEW = "key-preview"
        const val HOLD_DELAY = "hold-delay"
        const val BACKSPACE_SPEED = "backspace-speed"
        const val HEIGHT = "height"
        const val ONE_HANDED = "one-handed"
        const val SUGGEST_EMOJI = "suggest-emoji"
        const val SHORTCUTS = "shortcuts"

        /** Settings › Keyboard › Text shortcuts: shortcut (lowercase) to the phrase it offers. */
        fun shortcuts(context: Context): Map<String, String> {
            val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(SHORTCUTS, null) ?: return emptyMap()
            return runCatching {
                val json = org.json.JSONObject(raw)
                json.keys().asSequence().associate { it.lowercase() to json.getString(it) }
            }.getOrDefault(emptyMap())
        }

        fun saveShortcuts(context: Context, map: Map<String, String>) {
            val json = org.json.JSONObject()
            map.forEach { (key, value) -> json.put(key.lowercase(), value) }
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(SHORTCUTS, json.toString()).apply()
        }
        private const val LATEST_MS = 10_000L
        /** How much text around the cursor the touchpad looks at. */
        private const val TRACK_LIMIT = 100_000

        private val PASSWORDS = setOf(
            InputType.TYPE_TEXT_VARIATION_PASSWORD, InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
        )

        /** The word lists in use: English, plus Portuguese when the phone has it among its languages. */
        fun languages(context: Context): List<String> {
            val saved = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LANGUAGES, null)
            if (saved != null) return saved.split(',').filter { it.isNotBlank() }.ifEmpty { listOf("en") }
            val locales = context.resources.configuration.locales
            val system = (0 until locales.size()).map { locales[it].language }
            return Dictionary.LANGUAGES.map { it.first }.filter { it == "en" || it in system }
        }

        /** Whether FeatherClip is enabled, and whether it is the keyboard in use. */
        fun status(context: Context): Pair<Boolean, Boolean> {
            val imm = context.getSystemService(InputMethodManager::class.java)
            val id = imm.enabledInputMethodList.firstOrNull { it.packageName == context.packageName }?.id
            val current = android.provider.Settings.Secure.getString(
                context.contentResolver, android.provider.Settings.Secure.DEFAULT_INPUT_METHOD,
            )
            return (id != null) to (id != null && id == current)
        }
    }
}
