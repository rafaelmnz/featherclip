package app.featherclip

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Process
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import android.net.Uri
import android.provider.OpenableColumns

/** Adds images to the history, named the way they are saved when dragged out or synced. */
object Images {
    const val MAX_BYTES = 48 * 1024 * 1024

    const val VIEWER_LIFETIME = 10 * 60_000L

    fun purgeViewerCopies(context: Context) {
        val cutoff = System.currentTimeMillis() - VIEWER_LIFETIME
        File(context.cacheDir, "open").listFiles()?.forEach {
            if (it.isFile && it.lastModified() <= cutoff) it.delete()
        }
    }

    /** A picked or shared image keeps its own file name. */
    fun add(context: Context, uri: Uri, op: String): Boolean {
        val bytes = read(context, uri) ?: error("Could not read the image")
        return put(op, bytes, "name" to displayName(context, uri))
    }

    /** A copied image is named after the moment it was copied. */
    fun capture(bytes: ByteArray): Boolean = put("captureImage", bytes)

    /** A screenshot is named after the moment it was taken. */
    fun screenshot(bytes: ByteArray, takenSeconds: Long): Boolean = put("captureImage", bytes, "taken" to takenSeconds)

    fun hasReadGrant(context: Context, uri: Uri): Boolean =
        uri.scheme == ContentResolver.SCHEME_CONTENT &&
            !uri.authority.isNullOrBlank() &&
            uri.authority?.substringAfterLast('@') != "app.featherclip.files" &&
            context.checkUriPermission(uri, Process.myPid(), Process.myUid(),
                Intent.FLAG_GRANT_READ_URI_PERMISSION) == PackageManager.PERMISSION_GRANTED

    /** Stream at most the configured size, including when a provider omits its size. */
    fun copyLimited(input: InputStream, output: OutputStream, limit: Long) {
        val buffer = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            val count = input.read(buffer)
            if (count < 0) return
            total += count
            require(total <= limit) { "File exceeds the configured size limit" }
            output.write(buffer, 0, count)
        }
    }

    fun read(context: Context, uri: Uri): ByteArray? = runCatching {
        context.contentResolver.openInputStream(uri)?.use { input ->
            ByteArrayOutputStream().apply { copyLimited(input, this, MAX_BYTES.toLong()) }.toByteArray()
        }
    }.getOrNull()

    private fun put(op: String, bytes: ByteArray, vararg args: Pair<String, Any?>): Boolean {
        val added = runCatching { Native.send(op, bytes, *args).optBoolean("added") }.getOrDefault(false)
        if (added) {
            Ocr.wake()
            FeatherApp.emit(org.json.JSONObject().put("type", "changed"))
        }
        return added
    }

    private fun displayName(context: Context, uri: Uri): String? = runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) cursor.getString(0) else null
        }
    }.getOrNull()
}
