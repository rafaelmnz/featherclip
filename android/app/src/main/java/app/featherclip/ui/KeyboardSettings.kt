package app.featherclip.ui

import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.compose.foundation.clickable
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Checkbox
import androidx.compose.material3.RadioButton
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.Alignment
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
import app.featherclip.keyboard.SafeApps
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
    var pickingApps by remember { mutableStateOf(false) }
    var pickingKeyboard by remember { mutableStateOf(false) }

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

    Section("Bank apps", Modifier.padding(top = 10.dp))
    val bankApps = remember(version) { SafeApps.apps(context) }
    val fallback = remember(version, state.resumeTick) { SafeApps.fallback(context) }
    val capture = remember(state.resumeTick) { captureEnabled(context) }
    val switching = flag(SafeApps.ENABLED, true)
    SettingsCard(
        listOfNotNull(
            SRow(
                "Switch keyboards in bank apps", "shield", "green",
                "Many banks only accept the phone's own keyboard",
                Trail.Toggle(switching) { set(SafeApps.ENABLED, it) },
            ),
            if (switching) SRow(
                "Apps", "phone", "blue",
                if (bankApps.isEmpty()) "None picked" else "${bankApps.size} picked",
                Trail.Open(),
            ) { pickingApps = true } else null,
            if (switching) SRow(
                "Keyboard to use there", "font", "purple",
                fallback?.loadLabel(context.packageManager)?.toString() ?: "Turn on another keyboard first",
                Trail.Open(),
            ) { pickingKeyboard = true } else null,
            if (switching && !capture) SRow(
                "Switch back afterwards", "rocket", "yellow",
                "Turn on background capture so FeatherClip comes back when you leave the bank app",
                Trail.Open("Off"),
            ) { openCaptureSettings(context) } else null,
        ),
    )
    InfoBox(
        AnnotatedString(
            "Banks check the keyboard against their own list (usually Samsung Keyboard and Gboard) and refuse any other, " +
                "so no keyboard can make itself accepted. FeatherClip steps aside instead: in these apps it switches to " +
                "your phone's keyboard, and switches back when you leave.",
        ),
    )
    if (pickingApps) BankAppsDialog(bankApps, onDismiss = { pickingApps = false }) {
        SafeApps.setApps(context, it)
        pickingApps = false
        version++
    }
    if (pickingKeyboard) {
        val others = remember { SafeApps.otherKeyboards(context) }
        AlertDialog(
            onDismissRequest = { pickingKeyboard = false },
            title = { Text("Keyboard to use in bank apps") },
            text = {
                Column {
                    others.forEach { ime ->
                        Row(
                            Modifier.fillMaxWidth().clickable {
                                prefs.edit().putString(SafeApps.FALLBACK, ime.id).apply()
                                pickingKeyboard = false
                                version++
                            }.padding(vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(ime.id == fallback?.id, null)
                            Text(ime.loadLabel(context.packageManager).toString(), Modifier.padding(start = 10.dp))
                        }
                    }
                    if (others.isEmpty()) Text("Turn on another keyboard in Android's keyboard settings first.")
                }
            },
            confirmButton = { TextButton({ pickingKeyboard = false }) { Text("Close") } },
        )
    }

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
                Trail.Toggle(flag(FeatherKeyboard.NUMBER_ROW, true)) { set(FeatherKeyboard.NUMBER_ROW, it) },
            ),
            SRow(
                "Symbols on keys", "font", "blue", "Show the symbol each letter gives on long press",
                Trail.Toggle(flag(FeatherKeyboard.HINTS, true)) { set(FeatherKeyboard.HINTS, it) },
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
private fun BankAppsDialog(picked: Set<String>, onDismiss: () -> Unit, onSave: (Set<String>) -> Unit) {
    val context = LocalContext.current
    val apps = remember { SafeApps.launcherApps(context) }
    val chosen = remember { mutableStateListOf<String>().apply { addAll(picked) } }
    var query by remember { mutableStateOf("") }
    // Picked apps first, then known banks, then the rest by name.
    val shown = remember(query) {
        apps.filter { query.isBlank() || it.second.contains(query, ignoreCase = true) }
            .sortedBy { (pkg, _) -> if (pkg in picked) 0 else if (pkg in SafeApps.KNOWN) 1 else 2 }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Bank apps") },
        text = {
            Column {
                OutlinedTextField(query, { query = it }, label = { Text("Search apps") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LazyColumn(Modifier.heightIn(max = 380.dp).padding(top = 8.dp)) {
                    items(shown, key = { it.first }) { (pkg, name) ->
                        Row(
                            Modifier.fillMaxWidth().clickable { if (pkg in chosen) chosen.remove(pkg) else chosen.add(pkg) }
                                .padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(pkg in chosen, null)
                            Text(name, Modifier.padding(start = 10.dp))
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton({ onSave(chosen.toSet()) }) { Text("Save") } },
        dismissButton = { TextButton(onDismiss) { Text("Cancel") } },
    )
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
