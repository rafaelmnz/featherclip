package app.featherclip.ui

import org.json.JSONArray
import org.json.JSONObject

data class ClipItem(
    val id: Int,
    val uid: String,
    val kind: String,
    val text: String,
    val pinned: Boolean,
    val savedAt: Long,
    val chars: Long,
    val imageSize: Long,
    val imageFormat: String,
    val width: Int,
    val height: Int,
    val fingerprint: String,
    val fileSize: Long,
    val fileReady: Boolean,
    val fileType: String,
    /** Private text (passwords, one-time codes): `text` is a mask. */
    val private: Boolean = false,
) {
    val extension: String
        get() = text.substringAfterLast('.', "").uppercase().take(5)

    companion object {
        fun from(json: JSONObject) = ClipItem(
            id = json.getInt("id"),
            uid = json.optString("uid"),
            kind = json.optString("kind"),
            text = json.optString("text"),
            pinned = json.optBoolean("pinned"),
            savedAt = json.optLong("savedAt"),
            chars = json.optLong("chars"),
            imageSize = json.optLong("imageSize"),
            imageFormat = json.optString("imageFormat"),
            width = json.optInt("width"),
            height = json.optInt("height"),
            fingerprint = json.optString("fingerprint"),
            fileSize = json.optLong("fileSize"),
            fileReady = json.optBoolean("fileReady"),
            fileType = json.optString("fileType"),
            private = json.optBoolean("private"),
        )

        fun list(array: JSONArray) = (0 until array.length()).map { from(array.getJSONObject(it)) }
    }
}

data class Peer(
    val id: String,
    val name: String,
    val platform: String,
    val endpoint: String,
    val lastSeen: Long?,
    val online: Boolean = false,
    val internet: Boolean = false,
) {
    companion object {
        fun from(json: JSONObject) = Peer(
            id = json.optString("id"),
            name = json.optString("name"),
            platform = json.optString("platform"),
            endpoint = json.optString("endpoint"),
            lastSeen = if (json.isNull("lastSeen")) null else json.optLong("lastSeen"),
            online = json.optBoolean("online"),
            internet = json.optBoolean("internet"),
        )

        fun list(array: JSONArray?) = array?.let { a -> (0 until a.length()).map { from(a.getJSONObject(it)) } } ?: emptyList()
    }
}

fun kindLabel(kind: String) = when (kind) {
    "text" -> "Text"
    "link" -> "Link"
    "html" -> "HTML"
    "image" -> "Image"
    "file" -> "File"
    else -> kind
}

fun formatSize(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val units = listOf("KB", "MB", "GB", "TB")
    var value = bytes / 1024.0
    var unit = 0
    while (value >= 1024 && unit < units.lastIndex) {
        value /= 1024
        unit++
    }
    return if (value >= 100 || unit == 0) "%.0f %s".format(value, units[unit]) else "%.1f %s".format(value, units[unit])
}

fun age(savedAt: Long, now: Long = System.currentTimeMillis() / 1000): String {
    val seconds = (now - savedAt).coerceAtLeast(0)
    fun plural(n: Long, unit: String) = if (n == 1L) "1 $unit ago" else "$n ${unit}s ago"
    return when {
        seconds < 60 -> "Just now"
        seconds < 3600 -> plural(seconds / 60, "minute")
        seconds < 86_400 -> plural(seconds / 3600, "hour")
        seconds < 30 * 86_400 -> plural(seconds / 86_400, "day")
        seconds < 365 * 86_400 -> plural(seconds / (30 * 86_400), "month")
        else -> plural(seconds / (365 * 86_400), "year")
    }
}

fun peerStatus(peer: Peer, now: Long = System.currentTimeMillis() / 1000): String {
    val platform = peer.platform.ifEmpty { "FeatherClip" }
    // "Online" only when the last attempt to reach it worked (the engine keeps this current).
    if (peer.online) return if (peer.internet) "$platform · online over the internet" else "$platform · online"
    val seen = peer.lastSeen ?: return "$platform · offline"
    return "$platform · offline · seen ${age(seen, now).replaceFirstChar { it.lowercase() }}"
}

fun platformIcon(platform: String) = when (platform.lowercase()) {
    "android" -> "phone"
    "macos" -> "laptop"
    "windows" -> "windows"
    "linux" -> "linux"
    else -> "devices"
}
