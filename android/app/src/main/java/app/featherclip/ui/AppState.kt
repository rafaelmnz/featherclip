package app.featherclip.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import app.featherclip.Clipboard
import app.featherclip.FeatherApp
import app.featherclip.Native
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

enum class Screen(val title: String) {
    History("Clipboard history"), Devices("Devices"), Pairing("Pairing"), Ocr("OCR"), Settings("Settings"),
    Appearance("Appearance"), Storage("Storage"), Files("Files"),
    About("About"), Security("Security"), Libraries("Libraries"), Changelog("Change log"),
}

/** Joining a device: type the code it shows (or scan its QR code), then wait for its "Allow". */
enum class JoinStep { Idle, Searching, Waiting }

/** Deleting ([cut] false) or cutting a pinned clip. */
data class PinnedRemoval(val item: ClipItem, val cut: Boolean)

data class Transfer(val received: Long, val total: Long)

class AppState(private val context: Context, val scope: CoroutineScope) {
    var items by mutableStateOf(emptyList<ClipItem>())
    var loaded by mutableStateOf(false)
    var now by mutableStateOf(System.currentTimeMillis() / 1000)
    var query by mutableStateOf("")
    var filter by mutableStateOf<String?>(null)
    var selected by mutableStateOf<Int?>(null)
    var prefs by mutableStateOf(JSONObject())
    var deviceName by mutableStateOf("")
    var platform by mutableStateOf("Android")
    var addresses by mutableStateOf("")
    var port by mutableStateOf(24940)
    var peers by mutableStateOf(emptyList<Peer>())
    /** Pairing page: the code this phone shows (valid until codeExpires) and its QR link. */
    var pairingCode by mutableStateOf<String?>(null)
    var pairingLink by mutableStateOf("")
    var pairingClosed by mutableStateOf(false)
    var codeExpires by mutableStateOf(0L)
    /** A device typed this phone's code: "Allow <name> to connect?". */
    var allowName by mutableStateOf<String?>(null)
    var joinStep by mutableStateOf(JoinStep.Idle)
    /** Bumped when the activity resumes, so pages re-read system settings. */
    var resumeTick by mutableStateOf(0)
    /** Whether the app is on screen (resumed): nothing refreshes or probes otherwise. */
    val visible = MutableStateFlow(false)
    val transfers = mutableStateMapOf<String, Transfer>()
    val stack = mutableStateListOf(Screen.History)
    val snackbar = SnackbarHostState()
    private var searchJob: Job? = null

    /** "Open image" waiting for the person to pick an app. */
    var imageChoice by mutableStateOf<ImageChoice?>(null)

    /** A pinned clip about to be deleted or cut, waiting for the person's yes. */
    var pinnedRemoval by mutableStateOf<PinnedRemoval?>(null)

    /** Opens a file clip or link with another app (set by the UI). */
    var openFile: (ClipItem) -> Unit = {}

    val screen: Screen get() = stack.last()

    fun open(screen: Screen) {
        if (screen == Screen.History) {
            stack.clear()
            stack.add(Screen.History)
        } else if (stack.last() != screen) {
            stack.add(screen)
        }
    }

    /** Opens a top-level page (drawer / sidebar): replaces the stack. */
    fun navigate(screen: Screen) {
        stack.clear()
        stack.add(Screen.History)
        if (screen != Screen.History) stack.add(screen)
    }

    fun back(): Boolean {
        if (stack.size > 1) {
            stack.removeAt(stack.lastIndex)
            return true
        }
        if (query.isNotEmpty()) {
            query = ""
            refresh()
            return true
        }
        return false
    }

    fun pref(key: String, default: String = ""): String = prefs.optString(key, default)
    fun flag(key: String) = pref(key) == "1"

    fun message(text: String) {
        scope.launch { snackbar.showSnackbar(text) }
    }

    /** Runs a request off the main thread; failures become a snackbar message. */
    fun io(block: suspend () -> Unit) {
        scope.launch(Dispatchers.IO) {
            try {
                block()
            } catch (failure: Throwable) {
                withContext(Dispatchers.Main) { message(failure.message ?: "Something went wrong") }
            }
        }
    }

    fun refresh() {
        searchJob?.cancel()
        val q = query
        val f = filter
        searchJob = scope.launch(Dispatchers.IO) {
            if (q.isNotEmpty()) delay(120)
            val list = runCatching {
                ClipItem.list(Native.array("history", "query" to q, "filter" to f, "limit" to 500))
            }.getOrDefault(items)
            withContext(Dispatchers.Main) {
                items = list
                loaded = true
            }
        }
    }

    fun loadPrefs() = io {
        val values = Native.obj("preferences")
        withContext(Dispatchers.Main) { prefs = values }
    }

    fun setPref(key: String, value: String) = io {
        val values = Native.obj("setPreference", "key" to key, "value" to value)
        withContext(Dispatchers.Main) {
            prefs = values
            if (key == "device-name") deviceName = value
        }
        if (key.startsWith("cleanup") || key in setOf("keep-images-days", "storage-limit", "storage-free")) refresh()
    }

    fun loadDevices() = io {
        val info = Native.obj("devices")
        withContext(Dispatchers.Main) {
            deviceName = info.optString("name")
            platform = info.optString("platform", "Android")
            addresses = info.optString("addresses")
            port = info.optInt("port", 24940)
            peers = Peer.list(info.optJSONArray("peers"))
        }
    }

    fun handle(event: JSONObject) {
        when (event.optString("type")) {
            "changed" -> refresh()
            "transfer" -> {
                val total = event.optLong("total")
                val received = event.optLong("received")
                val uid = event.optString("uid")
                if (total > 0 && received >= total) transfers.remove(uid) else transfers[uid] = Transfer(received, total)
            }
            "paired" -> loadDevices()
            "pairingCode" -> {
                pairingCode = event.optString("code")
                pairingLink = event.optString("link")
                codeExpires = System.currentTimeMillis() + event.optLong("seconds", 30) * 1000
                pairingClosed = false
            }
            "pairingClosed" -> {
                pairingClosed = true
                pairingLink = ""
                pairingCode = null
                allowName = null
            }
            "askAllow" -> allowName = event.optString("name").takeIf { !event.isNull("name") && it.isNotEmpty() }
            "awaitingApproval" -> joinStep = JoinStep.Waiting
            "pairedWith" -> {
                pairingCode = null
                allowName = null
                message("Paired with ${event.optString("name")}")
                loadDevices()
                navigate(Screen.Devices)
            }
            "pairResult" -> {
                joinStep = JoinStep.Idle
                if (event.optBoolean("ok")) {
                    message("Paired with ${event.optString("name")}")
                    loadDevices()
                    navigate(Screen.Devices)
                } else {
                    message(event.optString("error"))
                }
            }
            "status" -> message(event.optString("message"))
        }
    }

    // ----- clip actions

    fun copy(item: ClipItem, quiet: Boolean = false) = io {
        val clip = Native.obj("use", "id" to item.id)
        when (item.kind) {
            "image" -> Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint)?.let {
                Clipboard.writeImage(context, it)
            }
            "file" -> return@io
            else -> Clipboard.writeText(context, clip.optString("body"), sensitive = clip.optBoolean("private"))
        }
        refresh()
        if (!quiet) withContext(Dispatchers.Main) { message("Copied") }
    }

    /** Cuts a clip; a pinned one asks first, because cutting takes it out of the history. */
    fun cut(item: ClipItem) {
        if (item.pinned) pinnedRemoval = PinnedRemoval(item, cut = true) else cutNow(item)
    }

    /** Deletes a clip; a pinned one asks first. */
    fun delete(item: ClipItem) {
        if (item.pinned) pinnedRemoval = PinnedRemoval(item, cut = false) else deleteNow(item)
    }

    /** The person said yes to [pinnedRemoval]. */
    fun remove(removal: PinnedRemoval) {
        if (removal.cut) cutNow(removal.item) else deleteNow(removal.item)
    }

    private fun cutNow(item: ClipItem) = io {
        val clip = Native.obj("clip", "id" to item.id)
        Clipboard.writeText(context, clip.optString("body"), sensitive = clip.optBoolean("private"))
        Native.request("delete", "id" to item.id)
        refresh()
        withContext(Dispatchers.Main) { message("Cut") }
    }

    fun togglePin(item: ClipItem) = io {
        Native.request("pin", "id" to item.id)
        refresh()
    }

    private fun deleteNow(item: ClipItem) = io {
        if (pref("clear-phone-clipboard", "1") == "1" && item.kind != "file") {
            runCatching {
                if (item.kind == "image") {
                    Clipboard.clearIfCurrent(context, null, Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint))
                } else {
                    Clipboard.clearIfCurrent(context, Native.obj("clip", "id" to item.id).optString("body"), null)
                }
            }
        }
        Native.request("delete", "id" to item.id)
        if (selected == item.id) selected = null
        refresh()
    }

    fun edit(item: ClipItem, body: String) = io {
        Native.request("edit", "id" to item.id, "body" to body)
        refresh()
    }

    fun copyText(item: ClipItem) = io {
        val clip = Native.obj("clip", "id" to item.id)
        var text = clip.optString("ocr")
        if (text.isEmpty() || text == "null") {
            val image = Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint) ?: return@io
            text = app.featherclip.Ocr.recognize(image).orEmpty()
            if (text.isEmpty()) {
                withContext(Dispatchers.Main) {
                    message("No text found. Download OCR languages in OCR if needed.")
                }
                return@io
            }
            Native.request("setOcrText", "id" to item.id, "text" to text)
        }
        Clipboard.writeText(context, text)
        withContext(Dispatchers.Main) { message("Text copied") }
    }

    // ----- images

    /** Decoded thumbnails: an eighth of the app's memory class, at most 48 MB; emptied when hidden. */
    private val images = object : LruCache<String, ImageBitmap>(
        minOf(48, (context.getSystemService(android.app.ActivityManager::class.java)?.memoryClass ?: 192) / 8) * 1024 * 1024,
    ) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    fun trimMemory() = images.evictAll()

    /** The thumbnail if it is already decoded (no work on the calling thread). */
    fun cachedImage(item: ClipItem, maxWidth: Int): ImageBitmap? = images.get("${item.fingerprint}:$maxWidth")

    suspend fun image(item: ClipItem, maxWidth: Int): ImageBitmap? = withContext(Dispatchers.IO) {
        val key = "${item.fingerprint}:$maxWidth"
        images.get(key) ?: run {
            val bytes = Native.data("image", "id" to item.id, "fingerprint" to item.fingerprint) ?: return@withContext null
            decode(bytes, maxWidth)?.also { images.put(key, it) }
        }
    }

    suspend fun linkImage(uid: String, fingerprint: String): ImageBitmap? = withContext(Dispatchers.IO) {
        val key = "link:$uid:$fingerprint"
        images.get(key) ?: Native.data("linkImage", "uid" to uid, "fingerprint" to fingerprint)?.let { decode(it, 1200) }?.also { images.put(key, it) }
    }

    private fun decode(bytes: ByteArray, maxWidth: Int): ImageBitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        val maxPixels = maxWidth.toLong() * maxWidth
        while (bounds.outWidth / (2L * sample) >= maxWidth ||
            ((bounds.outWidth - 1L) / sample + 1) * ((bounds.outHeight - 1L) / sample + 1) > maxPixels) {
            sample *= 2
        }
        val bitmap: Bitmap = BitmapFactory.decodeByteArray(
            bytes, 0, bytes.size,
            BitmapFactory.Options().apply { inSampleSize = sample },
        ) ?: return null
        return bitmap.asImageBitmap()
    }

    fun start() {
        // The first onResume runs before this state exists; the app is on screen now.
        visible.value = true
        refresh()
        loadPrefs()
        loadDevices()
        scope.launch { FeatherApp.bus.collect { handle(it) } }
        scope.launch {
            // Keeps ages ("4 minutes ago") and device status fresh, only while the app is on
            // screen; paired devices are asked for a sign of life every minute meanwhile.
            var ticks = 0
            while (true) {
                visible.first { it }
                delay(if (screen == Screen.Devices) 5_000 else 30_000)
                if (!visible.value) continue
                now = System.currentTimeMillis() / 1000
                if (screen != Screen.Devices || peers.isEmpty()) {
                    ticks = 0
                    if (peers.isNotEmpty()) loadDevices()
                    continue
                }
                ticks++
                if (ticks >= 12) {
                    ticks = 0
                    io { Native.request("probe") }
                }
                loadDevices()
            }
        }
    }
}
