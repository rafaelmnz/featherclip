package app.featherclip

import android.app.NotificationManager
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import java.io.File

/**
 * The short two-note chime played when a clip arrives from another device (Settings › Sync).
 * Silent while Do Not Disturb (any mode but "all") is on, or the phone is on silent or vibrate.
 */
object Sound {
    @Volatile private var last = 0L

    fun clipArrived(context: Context) {
        val now = System.currentTimeMillis()
        if (now - last < 2_000) return
        val on = runCatching { Native.obj("preferences").optString("sync-sound", "1") == "1" }.getOrDefault(false)
        if (!on || quiet(context)) return
        last = now
        runCatching {
            val file = File(context.cacheDir, "chime.wav")
            if (!file.exists()) file.writeBytes(Native.data("chime") ?: return)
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
