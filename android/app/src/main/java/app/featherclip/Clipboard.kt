package app.featherclip

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest

/**
 * Clipboard reads and writes. Every clip FeatherClip writes carries a private
 * marker, and the core ignores re-captures of clips it just received, so a clip
 * written here never comes back as a new copy (no loops).
 */
object Clipboard {
    private const val MARKER = "app.featherclip.written"

    @Volatile private var lastSeen: String? = null

    private fun manager(context: Context) =
        context.getSystemService(ClipboardManager::class.java)

    private fun digest(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    private fun describe(clip: ClipData) {
        val extras = PersistableBundle()
        extras.putBoolean(MARKER, true)
        // Tells the system the clip came from another device (no "copied" overlay).
        if (Build.VERSION.SDK_INT >= 33) extras.putBoolean(ClipDescription.EXTRA_IS_REMOTE_DEVICE, true)
        clip.description.extras = extras
    }

    /**
     * Settings › Clipboard › Clear the phone clipboard on delete: when the deleted clip is the
     * one on the clipboard, clear it, so Samsung Keyboard and the Edge panel no longer paste it.
     * (Their own history lists are private to the system; only the current clip can be cleared.)
     */
    fun clearIfCurrent(context: Context, text: String?, image: ByteArray?) {
        val manager = manager(context) ?: return
        val current = when {
            image != null -> digest(image) == lastSeen
            text != null -> digest(text.toByteArray()) == lastSeen ||
                runCatching { manager.primaryClip?.getItemAt(0)?.text?.toString() == text }.getOrDefault(false)
            else -> false
        }
        if (!current) return
        lastSeen = null
        runCatching { manager.clearPrimaryClip() }
    }

    /** Writes a clip received from another device. */
    fun writeReceived(context: Context, event: JSONObject) {
        val kind = event.optString("kind")
        if (kind == "image") {
            val png = Native.data("clipboardImage") ?: return
            writeImage(context, png, remote = true)
        } else {
            writeText(context, event.optString("text"), remote = true, sensitive = event.optBoolean("private"))
        }
    }

    fun writeText(context: Context, text: String, remote: Boolean = false, sensitive: Boolean = false) {
        if (text.isEmpty()) return
        val clip = ClipData.newPlainText("FeatherClip", text)
        if (remote) describe(clip) else markOnly(clip)
        // Sensitive text (pairing codes, private text) is hidden in the system clipboard preview.
        if (sensitive) clip.description.extras.putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
        lastSeen = digest(text.toByteArray())
        runCatching { manager(context).setPrimaryClip(clip) }
    }

    fun writeImage(context: Context, png: ByteArray, remote: Boolean = false) {
        val folder = File(context.cacheDir, "clipboard").apply { mkdirs() }
        folder.listFiles()?.sortedBy { it.lastModified() }?.dropLast(4)?.forEach { it.delete() }
        val file = File.createTempFile("clip-", ".png", folder)
        file.writeBytes(png)
        val uri = FileProvider.getUriForFile(context, "app.featherclip.files", file)
        val clip = ClipData.newUri(context.contentResolver, "Image", uri)
        if (remote) describe(clip) else markOnly(clip)
        lastSeen = digest(png)
        runCatching { manager(context).setPrimaryClip(clip) }
    }

    private fun markOnly(clip: ClipData) {
        val extras = PersistableBundle()
        extras.putBoolean(MARKER, true)
        clip.description.extras = extras
    }

    /**
     * Reads the clipboard and records it. Needs input focus (the app in front,
     * or the capture service's brief focus window). Returns true if a new clip
     * was added.
     */
    fun capture(context: Context): Boolean {
        val clip = runCatching { manager(context).primaryClip }.getOrNull() ?: return false
        if (clip.itemCount == 0) return false
        val description = clip.description
        if (description.extras?.getBoolean(MARKER, false) == true) return false
        // Passwords and one-time codes are kept as private text (hidden, removed after a while).
        val sensitive = description.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE, false) == true
        val item = clip.getItemAt(0)
        val uri = item.uri
        if (sensitive && uri != null) return false
        if (uri != null && (0 until description.mimeTypeCount).any { description.getMimeType(it).startsWith("image/") }) {
            if (!Images.hasReadGrant(context, uri)) return false
            val bytes = Images.read(context, uri) ?: return false
            val key = digest(bytes)
            if (key == lastSeen) return false
            lastSeen = key
            return Images.capture(bytes)
        }
        // Only text and images are recorded: copied or cut files are never captured.
        val text = item.text?.toString() ?: return false
        if (text.isBlank()) return false
        val key = digest(text.toByteArray())
        if (key == lastSeen) return false
        lastSeen = key
        val added = runCatching { Native.obj("captureText", "text" to text, "private" to sensitive).optBoolean("added") }.getOrDefault(false)
        if (added && sensitive) PrivateClips.schedule(context)
        return added
    }
}
