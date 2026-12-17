package app.featherclip.ui

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.featherclip.BuildConfig
import app.featherclip.CaptureService
import app.featherclip.Native
import app.featherclip.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** Top bar + scrolling body for every page except history. */
@Composable
fun PageHost(state: AppState, screen: Screen, onBack: () -> Unit, wide: Boolean = false) {
    var adding by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        TopBar(screen.title, if (wide && state.stack.size <= 2) null else onBack) {
            if (screen == Screen.Devices) IconBtn("add", LocalFc.current.text) { state.open(Screen.Pairing) }
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Box(Modifier.widthIn(max = 720.dp).fillMaxSize()) {
                when (screen) {
                    Screen.Pairing -> PairingScreen(state)
                    Screen.Changelog -> Page { Changelog() }
                    else -> Page {
                        when (screen) {
                            Screen.Devices -> DevicesPage(state)
                            Screen.Settings -> SettingsPage(state)
                            Screen.Appearance -> AppearancePage(state)
                            Screen.Storage -> StoragePage(state)
                            Screen.Files -> FilesPage(state)
                            Screen.Keyboard -> KeyboardPage(state)
                            Screen.Ocr -> OcrPage(state)
                            Screen.About -> AboutPage(state)
                            Screen.Security -> SecurityPage()
                            Screen.Libraries -> LibrariesPage(state)
                            else -> {}
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Page(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 40.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        content = content,
    )
}

private fun bold(vararg parts: Pair<String, Boolean>): AnnotatedString = buildAnnotatedString {
    for ((text, strong) in parts) {
        if (strong) withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(text) } else append(text)
    }
}

@Composable
private fun Confirm(title: String, text: String, action: String, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    val fc = LocalFc.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = fc.surface,
        title = { T(title, 19.sp, FontWeight.Bold) },
        text = { T(text, 14.sp, color = fc.muted) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm()
            }) { Text(action, color = fc.red) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun TextPrompt(
    title: String,
    initial: String,
    label: String,
    number: Boolean = false,
    onSave: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val fc = LocalFc.current
    var value by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = fc.surface,
        title = { T(title, 19.sp, FontWeight.Bold) },
        text = {
            OutlinedTextField(
                value, { value = it }, singleLine = true, label = { Text(label) },
                keyboardOptions = KeyboardOptions(keyboardType = if (number) KeyboardType.Number else KeyboardType.Text),
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(enabled = value.isNotBlank(), onClick = {
                onDismiss()
                onSave(value.trim())
            }) { Text("Save") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

// ----- Devices ----------------------------------------------------------------------------------

@Composable
private fun DevicesPage(state: AppState) {
    val fc = LocalFc.current
    var renaming by remember { mutableStateOf(false) }
    var peer by remember { mutableStateOf<Peer?>(null) }
    LaunchedEffect(Unit) {
        state.loadDevices()
        state.io { Native.request("probe") }
    }
    val address = state.addresses.split(',', ' ').firstOrNull { it.isNotBlank() }.orEmpty()
    DeviceCard(
        state.deviceName, listOfNotNull("Android ${Build.VERSION.RELEASE}", address.ifEmpty { null }).joinToString(" · "),
        "phone", "blue", local = true, onClick = { renaming = true },
    )
    Section("My devices", Modifier.padding(top = 10.dp))
    if (state.peers.isEmpty()) {
        T("No paired devices yet.", 13.5.sp, color = fc.muted, modifier = Modifier.padding(start = 4.dp))
    }
    for (item in state.peers) {
        val tint = when (item.platform.lowercase()) {
            "windows" -> "yellow"
            "android" -> "blue"
            else -> "green"
        }
        DeviceCard(item.name, peerStatus(item, state.now), platformIcon(item.platform), tint, onClick = { peer = item }) {
            Ic("next", fc.muted, 16.dp)
        }
    }
    Pill("Pair a device", "tonal", icon = "add", modifier = Modifier.fillMaxWidth().padding(top = 14.dp), height = 50.dp) {
        state.open(Screen.Pairing)
    }
    if (renaming) {
        TextPrompt("Device name", state.deviceName, "Name shown on your other devices", onSave = { state.setPref("device-name", it) }) { renaming = false }
    }
    peer?.let { item ->
        var forgetting by remember { mutableStateOf(false) }
        AlertDialog(
            onDismissRequest = { peer = null },
            containerColor = fc.surface,
            title = { T(item.name, 19.sp, FontWeight.Bold) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    T(peerStatus(item, state.now), 14.sp, color = fc.muted)
                    if (item.endpoint.isNotEmpty()) T("Address: ${item.endpoint}", 14.sp, color = fc.muted)
                    T("Clips sync both ways with this device, end-to-end encrypted.", 14.sp, color = fc.muted)
                }
            },
            confirmButton = { TextButton(onClick = { forgetting = true }) { Text("Forget", color = fc.red) } },
            dismissButton = { TextButton(onClick = { peer = null }) { Text("Close") } },
        )
        if (forgetting) {
            Confirm(
                "Forget ${item.name}?",
                "Clips stop syncing with this device. Its clips already in your history stay.",
                "Forget",
                onConfirm = {
                    peer = null
                    state.io {
                        Native.request("forget", "id" to item.id)
                        state.loadDevices()
                    }
                },
            ) { forgetting = false }
        }
    }
}

// ----- Settings ---------------------------------------------------------------------------------

@Composable
private fun SettingsPage(state: AppState) {
    val fc = LocalFc.current
    val context = LocalContext.current
    val tick = state.resumeTick
    val capture = remember(tick) { captureEnabled(context) }
    val keyboard = remember(tick) { app.featherclip.keyboard.FeatherKeyboard.status(context) }
    val battery = remember(tick) { unrestrictedBattery(context) }
    val photos = remember(tick) { app.featherclip.Screenshots.allowed(context) }
    var explain by remember { mutableStateOf(false) }
    var editingPort by remember { mutableStateOf(false) }
    var imageAppVersion by remember { mutableStateOf(0) }
    var pickKeep by remember { mutableStateOf(false) }
    var pickSound by remember { mutableStateOf(false) }
    val sounds = remember {
        val list = runCatching { Native.obj("sounds") }.getOrNull()
        val items = list?.optJSONArray("sounds")
        (0 until (items?.length() ?: 0)).map { index ->
            val sound = items!!.getJSONObject(index)
            Triple(sound.getString("id"), sound.getString("name"), sound.getString("description"))
        } to (list?.optString("default") ?: "")
    }
    val askSms = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) state.setPref("otp-copy", "1")
        else state.message("FeatherClip needs to receive texts to copy their codes")
    }
    val askPhotos = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) {
            state.setPref("screenshots", "1")
            state.io { app.featherclip.Screenshots.update(context, reset = true) }
        } else {
            state.message("FeatherClip needs access to photos to pick up screenshots")
        }
    }
    // The FeatherClip keyboard records copies itself while it is in use.
    if (!capture && !keyboard.second) {
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(fc.yellowBg).padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Ic("shield", fc.yellowFg, 22.dp)
                T("Background capture is off", 17.sp, FontWeight.Bold, fc.yellowFg)
            }
            T(
                "Android only lets FeatherClip notice copies made in other apps through Accessibility. Turn it on once and FeatherClip keeps recording and syncing in the background.",
                14.sp, color = fc.yellowFg, lineHeight = 20.sp,
            )
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Box(
                    Modifier.height(44.dp).clip(RoundedCornerShape(22.dp)).background(fc.yellowFg).clickable { openCaptureSettings(context) }.padding(horizontal = 22.dp),
                    contentAlignment = Alignment.Center,
                ) { T("Turn on", 15.sp, FontWeight.Bold, fc.yellowBg) }
                T("What it can see", 15.sp, FontWeight.Bold, fc.yellowFg, modifier = Modifier.clickable { explain = true }.padding(8.dp))
            }
        }
        Spacer(Modifier.height(4.dp))
    }
    Section("General")
    SettingsCard(
        listOf(
            SRow("Appearance", "palette", "blue", "Theme", Trail.Open()) { state.open(Screen.Appearance) },
            SRow(
                "Launch at startup", "rocket", "purple", "Start sync in the background after reboot",
                Trail.Toggle(state.flag("autostart")) { state.setPref("autostart", if (it) "1" else "0") },
            ),
            SRow(
                "Keyboard", "font", "blue",
                when {
                    keyboard.second -> "In use · records every copy"
                    keyboard.first -> "On · not in use"
                    else -> "Type with FeatherClip, paste from history"
                },
                Trail.Open(),
            ) { state.open(Screen.Keyboard) },
            SRow(
                "Background capture", "shield", "yellow",
                "Accessibility · ${if (capture) "on" else "off"}", Trail.Open(),
            ) { openCaptureSettings(context) },
            SRow(
                "Keep running in the background", "rocket", "purple",
                "Battery use: ${if (battery) "Unrestricted" else "Optimized"}", Trail.Open(),
            ) { openBatterySettings(context) },
        ),
    )
    Section("Clipboard", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow(
                "Add screenshots", "image", "red", "New screenshots join the history and sync",
                Trail.Toggle(state.flag("screenshots") && photos) { on ->
                    if (!on) {
                        state.setPref("screenshots", "0")
                        state.io { app.featherclip.Screenshots.update(context) }
                    } else if (photos) {
                        state.setPref("screenshots", "1")
                        state.io { app.featherclip.Screenshots.update(context, reset = true) }
                    } else {
                        askPhotos.launch(app.featherclip.Screenshots.permission)
                    }
                },
            ),
            SRow(
                "Clear clipboard on delete", "delete", "red",
                "Deleting the clip that is on the clipboard clears it too",
                Trail.Toggle(state.pref("clear-phone-clipboard", "1") == "1") { state.setPref("clear-phone-clipboard", if (it) "1" else "0") },
            ),
            run {
                val imageApp = remember(state.resumeTick, imageAppVersion) { ImageApps.savedLabel(context) }
                SRow(
                    "Open images with", "image", "blue",
                    if (imageApp == null) "Ask every time" else "$imageApp · tap to ask every time",
                    Trail.Open(),
                ) {
                    ImageApps.remember(context, null)
                    imageAppVersion++
                }
            },
            SRow("Storage", "storage", "yellow", "Statistics, size limits, automatic cleanup", Trail.Open()) { state.open(Screen.Storage) },
            SRow("Files", "file", "purple", "Save location, size limit", Trail.Open()) { state.open(Screen.Files) },
        ),
    )
    Section("Passwords and other private text", Modifier.padding(top = 10.dp))
    val keepChoices = listOf(60L to "1 minute", 300L to "5 minutes", 3600L to "1 hour", 86400L to "1 day", 0L to "Always")
    val keep = state.pref("private-keep", "60").toLongOrNull() ?: 60L
    val sms = remember(tick) { context.checkSelfPermission(android.Manifest.permission.RECEIVE_SMS) == android.content.pm.PackageManager.PERMISSION_GRANTED }
    SettingsCard(
        listOf(
            SRow(
                "Sync private text", "shield", "green", "Passwords and codes apps mark as private. Off: they stay on this phone",
                Trail.Toggle(state.flag("private-sync")) { state.setPref("private-sync", if (it) "1" else "0") },
            ),
            SRow(
                "Keep private text for", "shield", "purple", "Then it is removed from the history and the clipboard",
                Trail.Open(keepChoices.firstOrNull { it.first == keep }?.second ?: "1 minute"),
            ) { pickKeep = true },
            SRow(
                "Copy one-time codes", "key", "blue", "Codes in new text messages go to the clipboard for 10 minutes",
                Trail.Toggle(state.flag("otp-copy") && sms) { on ->
                    when {
                        !on -> state.setPref("otp-copy", "0")
                        sms -> state.setPref("otp-copy", "1")
                        else -> askSms.launch(android.Manifest.permission.RECEIVE_SMS)
                    }
                },
            ),
        ),
    )
    if (pickKeep) {
        AlertDialog(
            onDismissRequest = { pickKeep = false },
            title = { Text("Keep private text for") },
            text = {
                Column {
                    keepChoices.forEach { (seconds, label) ->
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable {
                                state.setPref("private-keep", seconds.toString())
                                pickKeep = false
                            }.padding(horizontal = 8.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            Box(
                                Modifier.size(20.dp).clip(CircleShape)
                                    .border(2.dp, if (seconds == keep) fc.primary else fc.muted, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                if (seconds == keep) Box(Modifier.size(10.dp).clip(CircleShape).background(fc.primary))
                            }
                            T(label, 15.sp, color = fc.text)
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { pickKeep = false }) { Text("Close") } },
        )
    }
    Section("Sync", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow(
                "Sound when a clip arrives", "notifications", "blue", "A short sound, not while Do Not Disturb is on",
                Trail.Toggle(state.pref("sync-sound", "1") == "1") { state.setPref("sync-sound", if (it) "1" else "0") },
            ),
            SRow(
                "Notification sound", "notifications", "green", "Pick a sound and hear it",
                Trail.Open(sounds.first.firstOrNull { it.first == state.pref(app.featherclip.Sound.PREFERENCE, sounds.second) }?.second
                    ?: sounds.first.firstOrNull { it.first == sounds.second }?.second ?: ""),
            ) { pickSound = true },
            SRow(
                "Sync over the internet", "link", "green", "Through public relays on other networks, still end-to-end encrypted",
                Trail.Toggle(state.pref("internet-sync", "1") == "1") { state.setPref("internet-sync", if (it) "1" else "0") },
            ),
            SRow("Port", "key", "muted", "Used by your paired devices", Trail.Open(state.pref("sync-port", "24940"))) { editingPort = true },
        ),
    )
    InfoBox(
        bold(
            "Passwords and other text that apps mark as sensitive are kept as private text: hidden, never searchable, removed after the time you choose and synced only if you allow it. Files are only added with the " to false,
            "+" to true, " button." to false,
        ),
    )
    if (pickSound) {
        val current = state.pref(app.featherclip.Sound.PREFERENCE, sounds.second)
            .takeIf { id -> sounds.first.any { it.first == id } } ?: sounds.second
        AlertDialog(
            onDismissRequest = { pickSound = false },
            title = { Text("Notification sound") },
            text = {
                Column {
                    T("Tap a sound to hear it", 13.sp, color = fc.muted, modifier = Modifier.padding(start = 8.dp, bottom = 6.dp))
                    sounds.first.forEach { (id, name, description) ->
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable {
                                state.setPref(app.featherclip.Sound.PREFERENCE, id)
                                state.io { app.featherclip.Sound.play(context, id) }
                            }.padding(horizontal = 8.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            Box(
                                Modifier.size(20.dp).clip(CircleShape)
                                    .border(2.dp, if (id == current) fc.primary else fc.muted, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                if (id == current) Box(Modifier.size(10.dp).clip(CircleShape).background(fc.primary))
                            }
                            Column {
                                T(name, 15.sp, color = fc.text)
                                T(description, 12.sp, color = fc.muted)
                            }
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { pickSound = false }) { Text("Done") } },
        )
    }
    if (editingPort) {
        TextPrompt("Sync port", state.pref("sync-port", "24940"), "1024 – 65535", number = true, onSave = {
            state.setPref("sync-port", it)
            state.loadDevices()
        }) { editingPort = false }
    }
    if (explain) {
        AlertDialog(
            onDismissRequest = { explain = false },
            containerColor = fc.surface,
            title = { T("What background capture can see", 19.sp, FontWeight.Bold) },
            text = {
                T(
                    "FeatherClip only reacts to copy actions: Copy and Cut buttons, the \"Copied\" message and Ctrl+C or Ctrl+X. " +
                        "It then reads the clipboard once, the same way it does when you open the app. It does not read screen " +
                        "contents, and it looks at keys only to notice Ctrl+C and Ctrl+X. With Copy one-time codes on, it reads new message " +
                        "notifications from your messaging app to find codes. Nothing leaves your devices: clips go only to your paired devices, end-to-end encrypted.",
                    14.sp, color = fc.muted, lineHeight = 20.sp,
                )
            },
            confirmButton = { TextButton(onClick = { explain = false }) { Text("OK") } },
        )
    }
}

@Composable
private fun AppearancePage(state: AppState) {
    SettingsCard(
        listOf(
            SRow(
                "Theme", "palette", "blue",
                trail = Trail.Choice(listOf("Light", "System", "Dark"), state.pref("theme-mode", "1").toIntOrNull() ?: 1) {
                    state.setPref("theme-mode", it.toString())
                },
            ),
        ),
    )
    InfoBox(AnnotatedString("The cover screen shows one column of clips. Unfold the phone for the sidebar, the list and a large preview side by side."))
}

// ----- Background capture -----------------------------------------------------------------------

fun captureEnabled(context: Context): Boolean {
    val enabled = Settings.Secure.getString(context.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
    val component = ComponentName(context, CaptureService::class.java)
    return enabled.split(':').any { ComponentName.unflattenFromString(it) == component }
}

private fun unrestrictedBattery(context: Context) =
    context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName)

private fun openCaptureSettings(context: Context) {
    val details = Intent("android.settings.ACCESSIBILITY_DETAILS_SETTINGS")
        .putExtra(Intent.EXTRA_COMPONENT_NAME, ComponentName(context, CaptureService::class.java).flattenToString())
    runCatching { context.startActivity(details) }
        .onFailure { context.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
}

@android.annotation.SuppressLint("BatteryLife")
private fun openBatterySettings(context: Context) {
    val request = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}"))
    runCatching { context.startActivity(request) }
        .onFailure { context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
}

// ----- Storage ----------------------------------------------------------------------------------

data class Stats(val kinds: List<Triple<String, Long, Long>>, val pinned: Long, val files: Pair<Long, Long>)

@Composable
private fun rememberStats(state: AppState, key: Any): Stats? {
    val stats by produceState<Stats?>(null, key, state.items) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                val json = Native.obj("statistics")
                val kinds = json.getJSONArray("kinds").let { a ->
                    (0 until a.length()).map { a.getJSONObject(it) }.map { Triple(it.getString("kind"), it.getLong("count"), it.getLong("size")) }
                }
                val files = json.optJSONObject("files") ?: JSONObject()
                Stats(kinds, json.optLong("pinned"), files.optLong("count") to files.optLong("size"))
            }.getOrNull()
        }
    }
    return stats
}

@Composable
private fun StoragePage(state: AppState) {
    val context = LocalContext.current
    var clearing by remember { mutableStateOf(false) }
    var version by remember { mutableStateOf(0) }
    val stats = rememberStats(state, version)
    val everywhere = state.flag("cleanup-everywhere")
    Section("Statistics")
    val rows = stats?.kinds.orEmpty().filter { it.second > 0 || it.first == "all" }.map { (kind, count, size) ->
        val label = if (kind == "all") "All clips" else kindLabel(kind)
        SRow(label, if (kind == "all") "storage" else kind, if (kind == "all") "yellow" else kind, trail = Trail.Info("$count · ${formatSize(size)}"))
    }
    if (rows.isNotEmpty()) SettingsCard(rows + SRow("Pinned", "pin", "blue", trail = Trail.Info("${stats?.pinned ?: 0}")))
    Section("Automatic cleanup", Modifier.padding(top = 10.dp))
    val days = state.pref("keep-images-days", "7").toIntOrNull() ?: 7
    val limit = state.pref("storage-limit", "2048").toIntOrNull() ?: 2048
    val steps = listOf(64, 128, 256, 512, 1024, 2048, 4096, 8192)
    SettingsCard(
        listOf(
            SRow(
                "Remove old images", "image", "red", "Pinned clips are kept",
                Trail.Toggle(state.flag("cleanup-age")) { state.setPref("cleanup-age", if (it) "1" else "0") },
            ),
            SRow(
                "Keep images for", "update", "red",
                trail = Trail.Number(
                    if (days == 1) "1 day" else "$days days", days > 1, days < 365,
                    { state.setPref("keep-images-days", (days - if (days > 7) 7 else 1).coerceAtLeast(1).toString()) },
                    { state.setPref("keep-images-days", (days + if (days >= 7) 7 else 1).coerceAtMost(365).toString()) },
                ),
            ),
            SRow(
                "Limit history size", "storage", "yellow", "Oldest unpinned clips go first",
                Trail.Toggle(state.flag("cleanup-size")) { state.setPref("cleanup-size", if (it) "1" else "0") },
            ),
            SRow(
                "History size limit", "storage", "yellow",
                trail = Trail.Number(
                    formatSize(limit * 1024L * 1024), limit > steps.first(), limit < steps.last(),
                    { state.setPref("storage-limit", (steps.lastOrNull { it < limit } ?: steps.first()).toString()) },
                    { state.setPref("storage-limit", (steps.firstOrNull { it > limit } ?: steps.last()).toString()) },
                ),
            ),
        ),
    )
    SettingsCard(
        listOf(
            SRow(
                "Remove on other devices too", "devices", "purple", "Cleanup and Clear unpinned also delete the clips on your other devices",
                Trail.Toggle(everywhere) { state.setPref("cleanup-everywhere", if (it) "1" else "0") },
            ),
        ),
        Modifier.padding(top = 10.dp),
    )
    InfoBox(
        AnnotatedString(
            if (everywhere) "Cleaned-up clips are deleted on every paired device. Saved files stay on the other devices."
            else "Cleanup only removes clips from this phone. Your other devices keep their copies.",
        ),
    )
    Section("History", Modifier.padding(top = 10.dp))
    SettingsCard(
        listOf(
            SRow("Clear unpinned clips", "delete", "red", if (everywhere) "On every device" else "Only on this phone", Trail.Open(), danger = true) { clearing = true },
        ),
    )
    if (clearing) {
        Confirm(
            "Clear unpinned clips?",
            if (everywhere) "Every clip that is not pinned is removed here and on your other devices. Saved files stay on the other devices."
            else "Every clip that is not pinned is removed from this phone. Your other devices keep theirs.",
            "Clear",
            onConfirm = {
                state.io {
                    val removed = Native.obj("clearUnpinned").optLong("removed")
                    state.refresh()
                    withContext(Dispatchers.Main) {
                        version++
                        state.message(if (removed == 1L) "1 clip removed" else "$removed clips removed")
                    }
                }
            },
        ) { clearing = false }
    }
}

// ----- Files ------------------------------------------------------------------------------------

private val FILE_LIMITS = listOf(16, 32, 64, 128, 256, 512)

/** Readable form of the save folder: Internal storage › Download › FeatherClip. */
fun readableFolder(path: String): String {
    val root = Environment.getExternalStorageDirectory().absolutePath
    return if (path.startsWith(root)) {
        (listOf("Internal storage") + path.removePrefix(root).split('/').filter { it.isNotEmpty() }).joinToString(" › ")
    } else {
        path
    }
}

@Composable
private fun FilesPage(state: AppState) {
    val fc = LocalFc.current
    var choosing by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    var version by remember { mutableStateOf(0) }
    val stats = rememberStats(state, version)
    val limit = state.pref("file-limit-mb", "512").toIntOrNull() ?: 512
    Section("Received and added files")
    SettingsCard(
        listOf(
            SRow("Save files to", "folder", "purple", readableFolder(state.pref("files-folder")), Trail.Open()) { choosing = true },
            SRow(
                "Size limit per file", "storage", "purple", "Up to 512 MB",
                Trail.Number(
                    "$limit MB", limit > FILE_LIMITS.first(), limit < FILE_LIMITS.last(),
                    { state.setPref("file-limit-mb", (FILE_LIMITS.lastOrNull { it < limit } ?: FILE_LIMITS.first()).toString()) },
                    { state.setPref("file-limit-mb", (FILE_LIMITS.firstOrNull { it > limit } ?: FILE_LIMITS.last()).toString()) },
                ),
            ),
        ),
    )
    InfoBox(
        bold(
            "Files join sync only when you add them with " to false, "+ › Add file" to true,
            ". Copying or cutting files in other apps is never recorded or synced." to false,
        ),
    )
    Section("On this device", Modifier.padding(top = 10.dp))
    val files = stats?.files
    SettingsCard(
        listOf(
            SRow("Files in history", "file", "purple", trail = Trail.Info(files?.let { "${it.first} · ${formatSize(it.second)}" } ?: "")),
            SRow("Remove synced files", "delete", "red", "Pinned files are kept", Trail.Open()) { removing = true },
        ),
    )
    if (choosing) FolderDialog(state) { choosing = false }
    if (removing) {
        Confirm(
            "Remove synced files?",
            "Unpinned file clips and their saved files are removed from this phone. Your other devices keep theirs.",
            "Remove",
            onConfirm = {
                state.io {
                    val removed = Native.obj("removeSyncedFiles").optLong("removed")
                    state.refresh()
                    withContext(Dispatchers.Main) {
                        version++
                        state.message(if (removed == 1L) "1 file removed" else "$removed files removed")
                    }
                }
            },
        ) { removing = false }
    }
}

/** Save folder choice. Apps may write to Download and Documents without extra permissions. */
@Composable
private fun FolderDialog(state: AppState, onDismiss: () -> Unit) {
    val fc = LocalFc.current
    val root = Environment.getExternalStorageDirectory().absolutePath
    var base by remember { mutableStateOf(if (state.pref("files-folder").startsWith("$root/Documents")) "Documents" else "Download") }
    var name by remember {
        mutableStateOf(state.pref("files-folder").substringAfter("$root/$base/", "FeatherClip").ifEmpty { "FeatherClip" })
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = fc.surface,
        title = { T("Save files to", 19.sp, FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ChoiceBar(listOf("Download", "Documents"), if (base == "Download") 0 else 1, width = 260.dp) {
                    base = if (it == 0) "Download" else "Documents"
                }
                OutlinedTextField(
                    name, { name = it.replace("..", "").trim('/') }, singleLine = true,
                    label = { Text("Folder") }, modifier = Modifier.fillMaxWidth(),
                )
                T(readableFolder("$root/$base/$name"), 13.sp, color = fc.muted)
            }
        },
        confirmButton = {
            TextButton(enabled = name.isNotBlank(), onClick = {
                onDismiss()
                state.setPref("files-folder", "$root/$base/${name.trim()}")
            }) { Text("Save") }
        },
        dismissButton = {
            TextButton(onClick = {
                onDismiss()
                state.setPref("files-folder", "$root/Download/FeatherClip")
            }) { Text("Default") }
        },
    )
}

// ----- OCR --------------------------------------------------------------------------------------

private data class OcrLanguage(val code: String, val name: String, val available: Boolean)

@Composable
private fun OcrPage(state: AppState) {
    val fc = LocalFc.current
    var version by remember { mutableStateOf(0) }
    var downloading by remember { mutableStateOf<String?>(null) }
    val data by produceState<Pair<List<String>, List<OcrLanguage>>?>(null, version) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                val json = Native.obj("ocrLanguages")
                val order = json.optString("order").split('+').filter { it.isNotEmpty() }
                val list = json.getJSONArray("languages").let { a ->
                    (0 until a.length()).map { a.getJSONObject(it) }.map { OcrLanguage(it.getString("code"), it.getString("name"), it.getBoolean("available")) }
                }
                order to list
            }.getOrNull()
        }
    }
    SettingsCard(
        listOf(
            SRow(
                "Index text in images", "image", "red", "Find images by the words in them",
                Trail.Toggle(state.flag("auto-ocr")) {
                    state.setPref("auto-ocr", if (it) "1" else "0")
                    if (it) app.featherclip.Ocr.wake()
                },
            ),
        ),
    )
    InfoBox(AnnotatedString("Long-press an image and choose Copy text to copy the words in it. Recognition runs on this phone; language packs are downloaded once."))
    val (order, languages) = data ?: return
    Section("Languages, in priority order", Modifier.padding(top = 10.dp))
    val active = order.mapNotNull { code -> languages.firstOrNull { it.code == code } }
    val others = languages.filter { it.code !in order }
    fun setOrder(codes: List<String>) = state.io {
        Native.request("setOcrOrder", "order" to codes.joinToString("+"))
        withContext(Dispatchers.Main) { version++ }
    }
    SettingsCard(
        active.mapIndexed { index, language ->
            SRow(
                language.name, "text", "blue",
                if (language.available) (if (index == 0) "Used first" else "Fallback ${index}") else "Not downloaded · tap to download",
                if (index > 0) Trail.Open("Move up") else Trail.None,
            ) {
                when {
                    !language.available -> downloading = language.code
                    index > 0 -> setOrder(order.toMutableList().apply { add(index - 1, removeAt(index)) })
                }
            }
        } + if (active.size > 1) listOf(SRow("Remove ${active.last().name}", "close", "red", trail = Trail.None) { setOrder(order.dropLast(1)) }) else emptyList(),
    )
    Section("Add a language", Modifier.padding(top = 10.dp))
    SettingsCard(
        others.map { language ->
            SRow(
                language.name, if (language.available) "check" else "down", if (language.available) "green" else "muted",
                if (language.available) "Downloaded" else "Download about 4–15 MB",
                Trail.Open(),
            ) {
                if (language.available) setOrder(order + language.code) else downloading = language.code
            }
        },
    )
    downloading?.let { code ->
        LaunchedEffect(code) {
            state.message("Downloading ${languages.firstOrNull { it.code == code }?.name ?: code}…")
            val result = withContext(Dispatchers.IO) { runCatching { Native.request("downloadOcr", "code" to code) } }
            result.onFailure { state.message(it.message ?: "Download failed") }
            result.onSuccess {
                if (code !in order) setOrder(order + code) else version++
                state.message("Language ready")
            }
            downloading = null
        }
    }
}

// ----- About / Change log -----------------------------------------------------------------------

@Composable
private fun AboutPage(state: AppState) {
    val fc = LocalFc.current
    Column(Modifier.fillMaxWidth().padding(top = 18.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Image(painterResource(R.drawable.logo), null, Modifier.size(88.dp))
        T("FeatherClip", 24.sp, FontWeight.Bold)
        T("Version ${BuildConfig.VERSION_NAME}", 14.sp, color = fc.muted)
        val description = remember { runCatching { Native.obj("about").optString("description") }.getOrDefault("") }
        if (description.isNotEmpty()) {
            T(description, 14.sp, color = fc.text, lineHeight = 20.sp, modifier = Modifier.padding(start = 8.dp, end = 8.dp, top = 6.dp))
        }
        T("Updates come from the app store.", 12.5.sp, color = fc.muted)
    }
    Spacer(Modifier.height(10.dp))
    SettingsCard(
        listOf(
            SRow("Clipboard history", "clipboard", "green", "Text, links, HTML, images and files", Trail.None),
            SRow("Two-way sync", "sync", "blue", "Between your own devices, end-to-end encrypted", Trail.None),
            SRow("No account, no cloud", "shield", "green", "No FeatherClip server; clips stay end-to-end encrypted", Trail.None),
        ),
    )
    SettingsCard(
        listOf(
            SRow("Security", "shield", "green", "How your clips and devices are protected", Trail.Open()) { state.open(Screen.Security) },
            SRow("Libraries", "extension", "purple", "Open-source libraries in this version", Trail.Open()) { state.open(Screen.Libraries) },
            SRow("Change log", "changelog", "blue", "What is new in each version", Trail.Open()) { state.open(Screen.Changelog) },
        ),
    )
}

@Composable
private fun SecurityPage() {
    val groups = remember {
        runCatching { Native.array("security") }.getOrNull()?.let { array ->
            (0 until array.length()).map { array.getJSONObject(it) }
        }.orEmpty()
    }
    groups.forEachIndexed { index, group ->
        Section(group.optString("title"), if (index > 0) Modifier.padding(top = 10.dp) else Modifier)
        val items = group.optJSONArray("items")
        SettingsCard(
            (0 until (items?.length() ?: 0)).map { items!!.getJSONObject(it) }.map {
                SRow(it.optString("name"), "shield", "green", it.optString("detail"), Trail.None)
            },
        )
    }
}

@Composable
private fun LibrariesPage(state: AppState) {
    fun load(check: Boolean): List<JSONObject> =
        Native.array("libraries", "check" to check).let { array -> (0 until array.length()).map { array.getJSONObject(it) } }
    var groups by remember { mutableStateOf(runCatching { load(false) }.getOrDefault(emptyList())) }
    var checking by remember { mutableStateOf(false) }
    SettingsCard(
        listOf(
            SRow(
                if (checking) "Checking…" else "Check for updates", "update", "purple",
                "Compare with the newest releases on crates.io and Maven", Trail.None,
            ) { if (!checking) checking = true },
        ),
    )
    if (checking) {
        LaunchedEffect(Unit) {
            val result = withContext(Dispatchers.IO) { runCatching { load(true) } }
            result.onSuccess {
                groups = it
                state.message("Library versions checked")
            }
            result.onFailure { state.message(it.message ?: "Could not check for updates") }
            checking = false
        }
    }
    groups.forEachIndexed { index, group ->
        Section(group.optString("title"), Modifier.padding(top = 10.dp))
        val libraries = group.optJSONArray("libraries")
        SettingsCard(
            (0 until (libraries?.length() ?: 0)).map { libraries!!.getJSONObject(it) }.map {
                SRow(it.optString("name"), "extension", "purple", listOf(it.optString("status"), it.optString("detail")).filter { s -> s.isNotEmpty() }.joinToString(" · "), Trail.None)
            },
        )
    }
}

@Composable
private fun Changelog() {
    val fc = LocalFc.current
    val context = LocalContext.current
    val lines = remember {
        runCatching { context.assets.open("CHANGELOG.md").bufferedReader().readLines() }.getOrDefault(emptyList())
    }
    for (line in lines) {
        when {
            line.startsWith("# ") -> {}
            line.startsWith("## ") -> T("Version " + line.removePrefix("## "), 17.sp, FontWeight.Bold, modifier = Modifier.padding(top = 14.dp))
            line.startsWith("- ") -> Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(Modifier.padding(top = 8.dp).size(5.dp).clip(CircleShape).background(fc.primary))
                T(line.removePrefix("- "), 14.sp, color = fc.muted, lineHeight = 20.sp)
            }
            line.isNotBlank() -> T(line, 14.sp, color = fc.muted)
        }
    }
}
