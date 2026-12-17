package app.featherclip.ui

import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import app.featherclip.keyboard.Dictionary
import app.featherclip.keyboard.FeatherKeyboard
import java.io.File

/** Settings › Keyboard: turning the FeatherClip keyboard on, and how it types. */
@Composable
fun KeyboardPage(state: AppState) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences(FeatherKeyboard.PREFS, Context.MODE_PRIVATE) }
    val (enabled, current) = remember(state.resumeTick) { FeatherKeyboard.status(context) }
    var version by remember { mutableStateOf(0) }

    fun flag(key: String, default: Boolean) = run { version; prefs.getBoolean(key, default) }
    fun set(key: String, value: Boolean) {
        prefs.edit().putBoolean(key, value).apply()
        version++
    }
    fun number(key: String, default: Int) = run { version; prefs.getInt(key, default) }
    fun setNumber(key: String, value: Int) {
        prefs.edit().putInt(key, value).apply()
        version++
    }
    var adding by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<String?>(null) }

    Section("Setup")
    SettingsCard(
        listOf(
            SRow(
                "Turn on the keyboard", "font", "blue",
                if (enabled) "FeatherClip is in your list of keyboards" else "Add FeatherClip to your keyboards",
                Trail.Open(if (enabled) "On" else "Off"),
            ) { context.startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) },
            SRow(
                "Use it for typing", "rocket", "purple",
                if (current) "FeatherClip is your keyboard" else "Switch from your current keyboard",
                Trail.Open(if (current) "In use" else ""),
            ) {
                if (!enabled) {
                    state.message("Turn on the keyboard first")
                } else {
                    context.getSystemService(InputMethodManager::class.java).showInputMethodPicker()
                }
            },
        ),
    )
    InfoBox(
        AnnotatedString(
            "While FeatherClip is your keyboard it records every copy by itself, so background capture through " +
                "Accessibility isn't needed. Tap the clipboard button above the keys to paste from your history. " +
                "Android warns that a keyboard can collect what you type: FeatherClip never saves or sends typed text. " +
                "Only words you keep after undoing a correction are remembered, on this phone.",
        ),
    )

    Section("Typing", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow(
                "Suggestions", "text", "blue", "Words above the keys as you type",
                Trail.Toggle(flag(FeatherKeyboard.SUGGESTIONS, true)) { set(FeatherKeyboard.SUGGESTIONS, it) },
            ),
            SRow(
                "Autocorrect", "check", "green", "Fix typos and missing accents at space",
                Trail.Toggle(flag(FeatherKeyboard.AUTOCORRECT, true)) { set(FeatherKeyboard.AUTOCORRECT, it) },
            ),
            SRow(
                "Suggest emoji", "palette", "yellow", "An emoji beside words like \"pizza\" or \"obrigado\"",
                Trail.Toggle(flag(FeatherKeyboard.SUGGEST_EMOJI, true)) { set(FeatherKeyboard.SUGGEST_EMOJI, it) },
            ),
        ),
    )

    Section("Layout", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow(
                "Number row", "font", "yellow", "Digits above the letters",
                Trail.Toggle(flag(FeatherKeyboard.NUMBER_ROW, false)) { set(FeatherKeyboard.NUMBER_ROW, it) },
            ),
            SRow(
                "Symbols on keys", "font", "blue", "Show the symbol each letter gives on long press",
                Trail.Toggle(flag(FeatherKeyboard.HINTS, false)) { set(FeatherKeyboard.HINTS, it) },
            ),
            SRow(
                "Theme", "palette", "blue", "System follows the phone's dark mode",
                Trail.Choice(listOf("Light", "System", "Dark"), number(FeatherKeyboard.THEME, 1)) { setNumber(FeatherKeyboard.THEME, it) },
            ),
            SRow(
                "Keyboard height", "up", "purple", null,
                Trail.Choice(listOf("Low", "Normal", "Tall"), number(FeatherKeyboard.HEIGHT, 1)) { setNumber(FeatherKeyboard.HEIGHT, it) },
            ),
            SRow(
                "One-handed", "phone", "green", null,
                Trail.Choice(
                    listOf("Off", "Left", "Right"),
                    when (run { version; prefs.getString(FeatherKeyboard.ONE_HANDED, "off") }) { "left" -> 1; "right" -> 2; else -> 0 },
                ) {
                    prefs.edit().putString(FeatherKeyboard.ONE_HANDED, listOf("off", "left", "right")[it]).apply()
                    version++
                },
            ),
        ),
    )

    Section("Touch and feedback", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow(
                "Touch and hold delay", "info", "blue", "For accents and symbols",
                Trail.Choice(
                    listOf("0.2 s", "0.3 s", "0.5 s"),
                    when (number(FeatherKeyboard.HOLD_DELAY, 300)) { 200 -> 0; 500 -> 2; else -> 1 },
                ) { setNumber(FeatherKeyboard.HOLD_DELAY, listOf(200, 300, 500)[it]) },
            ),
            SRow(
                "Backspace speed", "delete", "red", "When held",
                Trail.Choice(listOf("Slow", "Normal", "Fast"), number(FeatherKeyboard.BACKSPACE_SPEED, 1)) {
                    setNumber(FeatherKeyboard.BACKSPACE_SPEED, it)
                },
            ),
            SRow(
                "Key preview", "font", "purple", "Show the letter above your finger",
                Trail.Toggle(flag(FeatherKeyboard.PREVIEW, true)) { set(FeatherKeyboard.PREVIEW, it) },
            ),
            SRow(
                "Vibrate on key press", "notifications", "purple", null,
                Trail.Toggle(flag(FeatherKeyboard.HAPTICS, true)) { set(FeatherKeyboard.HAPTICS, it) },
            ),
            SRow(
                "Sound on key press", "notifications", "red", null,
                Trail.Toggle(flag(FeatherKeyboard.SOUND, false)) { set(FeatherKeyboard.SOUND, it) },
            ),
        ),
    )

    Section("Text shortcuts", Modifier.padding(top = 10.dp))
    val shortcuts = remember(version) { FeatherKeyboard.shortcuts(context).toSortedMap() }
    SettingsCard(
        shortcuts.map { (shortcut, phrase) ->
            SRow(shortcut, "text", "green", phrase.replace('\n', ' '), Trail.Open()) { removing = shortcut }
        } + SRow("Add a shortcut", "add", "blue", "Type the shortcut, then pick its phrase above the keys", Trail.Open()) { adding = true },
    )
    if (adding) ShortcutDialog(onDismiss = { adding = false }) { shortcut, phrase ->
        FeatherKeyboard.saveShortcuts(context, FeatherKeyboard.shortcuts(context) + (shortcut.lowercase() to phrase))
        adding = false
        version++
    }
    removing?.let { shortcut ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Remove \"$shortcut\"?") },
            confirmButton = {
                TextButton({
                    FeatherKeyboard.saveShortcuts(context, FeatherKeyboard.shortcuts(context) - shortcut)
                    removing = null
                    version++
                }) { Text("Remove") }
            },
            dismissButton = { TextButton({ removing = null }) { Text("Cancel") } },
        )
    }

    Section("Languages", Modifier.padding(top = 10.dp))
    val languages = remember(version) { FeatherKeyboard.languages(context) }
    SettingsCard(
        Dictionary.LANGUAGES.map { (code, name) ->
            SRow(
                name, "font", "blue", null,
                Trail.Toggle(code in languages) { on ->
                    val next = if (on) languages + code else languages - code
                    if (next.isEmpty()) {
                        state.message("Keep at least one language")
                    } else {
                        prefs.edit().putString(FeatherKeyboard.LANGUAGES, next.distinct().joinToString(",")).apply()
                        version++
                    }
                },
            )
        } + SRow("Forget learned words", "delete", "red", "Words the keyboard learned from you", Trail.Open(), danger = true) {
            File(context.filesDir, "keyboard-words.txt").delete()
            FeatherKeyboard.reloadWords = true
            state.message("Learned words forgotten")
        },
    )
    InfoBox(AnnotatedString("Both languages work at once, so you can mix English and Portuguese in one message."))
}

@Composable
private fun ShortcutDialog(onDismiss: () -> Unit, onSave: (String, String) -> Unit) {
    var shortcut by remember { mutableStateOf("") }
    var phrase by remember { mutableStateOf("") }
    val valid = shortcut.isNotBlank() && shortcut.all { it.isLetter() } && phrase.isNotBlank()
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Add a text shortcut") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(shortcut, { shortcut = it.trim() }, label = { Text("Shortcut (letters only)") }, singleLine = true)
                OutlinedTextField(phrase, { phrase = it }, label = { Text("Phrase") }, minLines = 2)
            }
        },
        confirmButton = { TextButton({ onSave(shortcut, phrase) }, enabled = valid) { Text("Add") } },
        dismissButton = { TextButton(onDismiss) { Text("Cancel") } },
    )
}
