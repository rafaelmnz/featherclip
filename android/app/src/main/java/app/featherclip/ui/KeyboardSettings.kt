package app.featherclip.ui

import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.compose.foundation.layout.padding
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
                "Number row", "font", "yellow", "Digits above the letters",
                Trail.Toggle(flag(FeatherKeyboard.NUMBER_ROW, false)) { set(FeatherKeyboard.NUMBER_ROW, it) },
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
