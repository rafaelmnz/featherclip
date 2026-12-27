package app.featherclip.ui

import androidx.compose.foundation.layout.offset
import kotlin.math.roundToInt
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.platform.LocalDensity
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import app.featherclip.Images
import app.featherclip.FeatherService
import app.featherclip.Native
import app.featherclip.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

private val MAIN_PAGES = listOf(
    Triple(Screen.History, "Clipboard history", "clipboard"),
    Triple(Screen.Devices, "Devices", "devices"),
    Triple(Screen.Pairing, "Pairing", "key"),
    Triple(Screen.Ocr, "OCR", "text"),
    Triple(Screen.Settings, "Settings", "settings"),
)

private val FOOTER_PAGES = listOf(
    Triple(Screen.About, "About", "info"),
    Triple(Screen.Changelog, "Change log", "changelog"),
)

@Composable
fun FeatherRoot(state: AppState) {
    val wide = LocalConfiguration.current.screenWidthDp >= 600
    val fc = LocalFc.current
    val context = LocalContext.current
    val add = rememberAdder(state)
    Box(Modifier.fillMaxSize().background(fc.bg)) {
        if (wide) WideLayout(state, add) else CoverLayout(state, add)
        SnackbarHost(
            state.snackbar,
            Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.safeDrawing).padding(start = 0.dp, end = 80.dp, bottom = 40.dp),
        ) { Snackbar(it, containerColor = fc.text, contentColor = fc.bg, shape = RoundedCornerShape(14.dp)) }
    }
    ImageAppPicker(state, context)
    state.pinnedRemoval?.let { removal ->
        Confirm(
            if (removal.cut) "Cut pinned clip?" else "Delete pinned clip?",
            when {
                removal.cut -> "It goes to the clipboard, but leaves the history here and on any paired devices."
                removal.item.kind == "file" -> "Its saved file is deleted too, here and on any paired devices."
                else -> "It is deleted here and on any paired devices."
            },
            if (removal.cut) "Cut" else "Delete",
            onConfirm = { state.remove(removal) },
        ) { state.pinnedRemoval = null }
    }
    BackHandler(enabled = state.stack.size > 1 || state.query.isNotEmpty()) { state.back() }
    state.openFile = { item -> openFile(context, state, item) }
}

/** Launcher for +: one picker for photos and files (several at once), each sorted by type. */
@Composable
private fun rememberAdder(state: AppState): () -> Unit {
    val context = LocalContext.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        when {
            uris.isEmpty() -> {}
            uris.size == 1 -> {
                val uri = uris.first()
                if (context.contentResolver.getType(uri)?.startsWith("image/") == true) addPhoto(context, state, uri)
                else addFile(context, state, uri)
            }
            // Several at once: one message for the whole batch, one clip per file.
            else -> state.io {
                withContext(Dispatchers.Main) { state.message("Adding ${uris.size} files…") }
                var added = 0
                var already = 0
                var failed = 0
                for (uri in uris) {
                    try {
                        val image = context.contentResolver.getType(uri)?.startsWith("image/") == true
                        val new = if (image) app.featherclip.Images.add(context, uri, "addImage") else storeFile(context, state, uri)
                        if (new) added++ else already++
                    } catch (failure: Exception) {
                        failed++
                    }
                }
                state.refresh()
                val parts = listOfNotNull(
                    added.takeIf { it > 0 }?.let { if (it == 1) "Added 1 file" else "Added $it files" },
                    already.takeIf { it > 0 }?.let { "$it already in your history" },
                    failed.takeIf { it > 0 }?.let { "$it could not be added" },
                )
                val summary = parts.joinToString("; ").replaceFirstChar { it.uppercase() }
                withContext(Dispatchers.Main) { state.message(summary) }
            }
        }
    }
    return remember { { picker.launch(arrayOf("*/*")) } }
}

private fun addPhoto(context: Context, state: AppState, uri: Uri) = state.io {
    val added = app.featherclip.Images.add(context, uri, "addImage")
    state.refresh()
    withContext(Dispatchers.Main) { state.message(if (added) "Image added" else "This image is already in the history or too large") }
}

private fun addFile(context: Context, state: AppState, uri: Uri) = state.io {
    withContext(Dispatchers.Main) { state.message("Adding ${displayName(context, uri)}…") }
    val added = storeFile(context, state, uri)
    state.refresh()
    withContext(Dispatchers.Main) { state.message(if (added) "File added and syncing" else "This file is already in the history") }
}

private fun displayName(context: Context, uri: Uri): String =
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "file"

/** Copies one picked file into FeatherClip; false when it is already in the history. */
private fun storeFile(context: Context, state: AppState, uri: Uri): Boolean {
    val resolver = context.contentResolver
    var name = "file"
    var size = -1L
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) {
            cursor.getString(0)?.let { name = it }
            if (!cursor.isNull(1)) size = cursor.getLong(1)
        }
    }
    val limitMb = state.pref("file-limit-mb", "512").toLongOrNull() ?: 512
    if (size > limitMb * 1024 * 1024) {
        error("Files larger than $limitMb MB are not added. Change the limit in Settings › Files.")
    }
    // The core copies the file into the save folder; this temporary copy is removed afterwards.
    val staging = File(context.cacheDir, "adding").apply { mkdirs() }
    val temporary = File(staging, "pending-${System.nanoTime()}")
    try {
        resolver.openInputStream(uri)?.use { input -> temporary.outputStream().use { Images.copyLimited(input, it, limitMb * 1024 * 1024) } }
            ?: error("Could not read the file")
        return Native.obj("addFile", "path" to temporary.absolutePath, "name" to name).optBoolean("added")
    } finally {
        temporary.delete()
    }
}

private fun openFile(context: Context, state: AppState, item: ClipItem) {
    if (item.kind == "link") {
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(item.text)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .onFailure { state.message("No app can open this link") }
        return
    }
    if (item.kind == "image") {
        openImage(context, state, item)
        return
    }
    state.io {
        val file = Native.obj("clip", "id" to item.id).optJSONObject("file")
        val path = file?.optString("path").orEmpty()
        if (file == null || !file.optBoolean("ready") || path.isEmpty() || !File(path).exists()) {
            error("This file is not on this device yet")
        }
        val uri = FileProvider.getUriForFile(context, "app.featherclip.files", File(path))
        val extension = path.substringAfterLast('.', "").lowercase()
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "*/*"
        val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        withContext(Dispatchers.Main) {
            runCatching { context.startActivity(Intent.createChooser(intent, item.text).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                .onFailure { state.message("No app can open this file") }
        }
    }
}

/**
 * Opens an image clip in another app (Gallery, an editor...): the app chosen with "Always",
 * otherwise FeatherClip's picker (Just once / Always). The image is shared as a named file
 * ("Screenshot 2026-11-26 14.05.12.png"), kept in the app's cache for a few minutes and only
 * readable by the app that opens it.
 */
private fun openImage(context: Context, state: AppState, item: ClipItem) = state.io {
    val name = Native.obj("clip", "id" to item.id).optString("fileName").ifEmpty { "Image.png" }
        .map { if (it == '/' || it == '\\' || it.code < 32) '_' else it }.joinToString("")
    val bytes = Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint) ?: error("This image is not available")
    val folder = File(context.cacheDir, "open").apply { mkdirs() }
    val file = File.createTempFile("image-", ".png", folder)
    file.writeBytes(bytes)
    android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ file.delete() }, Images.VIEWER_LIFETIME)
    val uri = FileProvider.getUriForFile(context, "app.featherclip.files", file, name)
    val saved = ImageApps.saved(context, uri)
    val apps = if (saved == null) ImageApps.list(context, uri) else emptyList()
    withContext(Dispatchers.Main) {
        when {
            saved != null -> if (!ImageApps.launch(context, uri, saved)) state.message("That app could not open the image")
            apps.isEmpty() -> state.message("No app can open this image")
            else -> state.imageChoice = ImageChoice(uri, apps)
        }
    }
}

// ----- Cover screen (folded) ------------------------------------------------------------------

@Composable
private fun CoverLayout(state: AppState, add: () -> Unit) {
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val fc = LocalFc.current
    BackHandler(enabled = drawer.isOpen) { scope.launch { drawer.close() } }
    ModalNavigationDrawer(
        drawerState = drawer,
        gesturesEnabled = state.screen == Screen.History,
        scrimColor = fc.scrim,
        drawerContent = {
            ModalDrawerSheet(
                drawerContainerColor = fc.sidebar,
                drawerShape = RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp),
                modifier = Modifier.width(300.dp),
            ) {
                NavigationPanel(state, drawer = true) { scope.launch { drawer.close() } }
            }
        },
    ) {
        // The history moves right with the menu (a push), as far as the menu is open.
        val drawerWidth = with(LocalDensity.current) { 300.dp.toPx() }
        Box(
            Modifier.fillMaxSize()
                .offset {
                    val offset = drawer.currentOffset
                    IntOffset(if (offset.isNaN()) 0 else (drawerWidth + offset).coerceIn(0f, drawerWidth).roundToInt(), 0)
                }
                .windowInsetsPadding(WindowInsets.safeDrawing),
        ) {
            if (state.screen == Screen.History) {
                CoverHistory(state, add) { scope.launch { drawer.open() } }
            } else {
                PageHost(state, state.screen, onBack = { state.back() })
            }
        }
    }
}

@Composable
private fun CoverHistory(state: AppState, add: () -> Unit, openDrawer: () -> Unit) {
    val fc = LocalFc.current
    var actions by remember { mutableStateOf<ClipItem?>(null) }
    var editing by remember { mutableStateOf<ClipItem?>(null) }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier.fillMaxWidth().padding(start = 8.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                IconBtn("menu", fc.text, onClick = openDrawer)
                SearchBar(state, Modifier.weight(1f))
                DevicesButton(state) { state.open(Screen.Devices) }
            }
            FilterChips(state, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 10.dp))
            HistoryList(
                state,
                Modifier.weight(1f),
                onClick = { state.copy(it) },
                onLongClick = { actions = it },
            )
        }
        AddButton(add)
    }
    actions?.let { item ->
        ClipActions(state, item, onDismiss = { actions = null }, onEdit = { editing = item }, onOpen = { state.openFile(item) })
    }
    editing?.let { EditDialog(state, it) { editing = null } }
}

@Composable
private fun DevicesButton(state: AppState, onClick: () -> Unit) {
    val fc = LocalFc.current
    val online = state.peers.any { it.online }
    Box(Modifier.size(48.dp).clip(CircleShape).background(fc.sc).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Ic("devices", fc.primary, 22.dp)
        Box(
            Modifier.align(Alignment.TopEnd).padding(top = 9.dp, end = 9.dp).size(9.dp).clip(CircleShape)
                .background(if (online) fc.green else if (state.peers.isEmpty()) fc.outline else fc.yellow),
        )
    }
}

// ----- Unfolded screen ------------------------------------------------------------------------

@Composable
private fun WideLayout(state: AppState, add: () -> Unit) {
    val fc = LocalFc.current
    Row(Modifier.fillMaxSize()) {
        Column(Modifier.width(176.dp).fillMaxHeight().background(fc.sidebar).windowInsetsPadding(WindowInsets.safeDrawing)) {
            NavigationPanel(state, drawer = false) {}
        }
        Box(Modifier.weight(1f).fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing)) {
            if (state.screen == Screen.History) WideHistory(state, add)
            else PageHost(state, state.screen, onBack = { state.back() }, wide = true)
        }
    }
}

/** Unfolded: the history fills the screen beside the sidebar, three columns of clips. */
@Composable
private fun WideHistory(state: AppState, add: () -> Unit) {
    var actions by remember { mutableStateOf<ClipItem?>(null) }
    var editing by remember { mutableStateOf<ClipItem?>(null) }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().padding(top = 12.dp)) {
            Row(
                Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                SearchBar(state, Modifier.weight(1f))
                DevicesButton(state) { state.open(Screen.Devices) }
            }
            FilterChips(state, Modifier.padding(start = 18.dp, end = 18.dp, top = 10.dp, bottom = 10.dp))
            HistoryList(
                state,
                Modifier.weight(1f),
                padding = PaddingValues(start = 18.dp, end = 18.dp, top = 2.dp, bottom = 120.dp),
                columns = 3,
                onClick = { state.copy(it) },
                onLongClick = { actions = it },
            )
        }
        AddButton(add)
    }
    actions?.let { item ->
        ClipActions(state, item, onDismiss = { actions = null }, onEdit = { editing = item }, onOpen = { state.openFile(item) })
    }
    editing?.let { EditDialog(state, it) { editing = null } }
}

// ----- Drawer / sidebar -----------------------------------------------------------------------

@Composable
private fun ColumnScope.NavigationPanel(state: AppState, drawer: Boolean, close: () -> Unit) {
    val fc = LocalFc.current
    val context = LocalContext.current
    Row(
        Modifier.padding(start = if (drawer) 24.dp else 18.dp, top = 28.dp, bottom = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Image(painterResource(R.drawable.logo), null, Modifier.size(if (drawer) 30.dp else 26.dp).clip(RoundedCornerShape(7.dp)))
        T("FeatherClip", if (drawer) 21.sp else 18.sp, FontWeight.Bold, maxLines = 1)
    }
    if (drawer) {
        SyncBox(state) {
            close()
            state.navigate(Screen.Devices)
        }
        Spacer(Modifier.height(14.dp))
    }
    val current = if (state.stack.size > 1) state.stack[1] else Screen.History
    for ((screen, label, icon) in MAIN_PAGES) {
        val shortLabel = if (!drawer && screen == Screen.History) "History" else label
        NavItem(shortLabel, icon, current == screen || (screen == Screen.Settings && current in SETTINGS_PAGES)) {
            close()
            state.navigate(screen)
        }
    }
    Spacer(Modifier.weight(1f))
    HorizontalDivider(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), 1.dp, fc.os)
    for ((screen, label, icon) in FOOTER_PAGES) {
        NavItem(label, icon, current == screen) {
            close()
            state.navigate(screen)
        }
    }
    NavItem("Quit", "quit", false, danger = true) {
        FeatherService.quit(context)
        (context as? Activity)?.finishAndRemoveTask()
    }
    Spacer(Modifier.height(16.dp))
}

val SETTINGS_PAGES = setOf(Screen.Appearance, Screen.Storage, Screen.Files)

@Composable
private fun SyncBox(state: AppState, onClick: () -> Unit) {
    val fc = LocalFc.current
    val count = state.peers.size
    Row(
        Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(fc.surface)
            .clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(10.dp).clip(CircleShape).background(if (count > 0) fc.green else fc.outline))
        Column {
            T(if (count > 0) "Sync on" else "Not paired yet", 15.sp, FontWeight.Bold)
            T(
                when (count) {
                    0 -> "Pair a device to sync · end-to-end encrypted"
                    1 -> "1 paired device · end-to-end encrypted"
                    else -> "$count paired devices · end-to-end encrypted"
                },
                12.5.sp, color = fc.muted, maxLines = 2,
            )
        }
    }
}

@Composable
private fun NavItem(label: String, icon: String, active: Boolean, danger: Boolean = false, onClick: () -> Unit) {
    val fc = LocalFc.current
    Row(
        Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(52.dp).clip(RoundedCornerShape(26.dp))
            .background(if (active) fc.sel else androidx.compose.ui.graphics.Color.Transparent)
            .clickable(onClick = onClick).padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val color = when {
            danger -> fc.red
            active -> fc.onSel
            else -> fc.text
        }
        Ic(icon, color, 21.dp)
        T(label, 15.5.sp, if (active) FontWeight.Bold else FontWeight.Normal, color, maxLines = 1)
    }
}
