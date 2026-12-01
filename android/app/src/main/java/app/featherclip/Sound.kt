package app.featherclip

import android.app.NotificationManager
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import java.io.File

/**
 * The short sound played when a clip arrives from another device (Settings › Sync), picked
 * in Settings › Notification sound. Silent while Do Not Disturb (any mode but "all") is on,
 * or the phone is on silent or vibrate; a preview in Settings plays regardless.
 */
object Sound {
    const val PREFERENCE = "sync-sound-name"
    @Volatile private var last = 0L

    fun clipArrived(context: Context) {
        val now = System.currentTimeMillis()
        if (now - last < 2_000) return
        val prefs = runCatching { Native.obj("preferences") }.getOrNull() ?: return
        if (prefs.optString("sync-sound", "1") != "1" || quiet(context)) return
        last = now
        play(context, prefs.optString(PREFERENCE, ""))
    }

    /** Plays a sound by id (the default for "" or an unknown id). */
    fun play(context: Context, id: String) {
        runCatching {
            // Written each time (a few KB) so an updated sound never plays from a stale copy.
            val file = File(context.cacheDir, "sound-${id.filter { it.isLetterOrDigit() }.ifEmpty { "default" }}.wav")
            file.writeBytes(Native.data("chime", "sound" to id) ?: return)
            MediaPlayer().apply {
                setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_NOTIFICATION_EVENT)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build(),
                )
                setDataSource(file.absolutePath)
                setOnCompletionListener { it.release() }
                setOnErrorListener { player, _, _ -> player.release(); true }
                prepare()
                start()
            }
        }
    }

    private fun quiet(context: Context): Boolean {
        val notifications = context.getSystemService(NotificationManager::class.java)
        if (notifications != null && notifications.currentInterruptionFilter != NotificationManager.INTERRUPTION_FILTER_ALL) return true
        val audio = context.getSystemService(AudioManager::class.java)
        return audio != null && audio.ringerMode != AudioManager.RINGER_MODE_NORMAL
    }
}
