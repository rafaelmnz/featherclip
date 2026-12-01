package app.featherclip

import android.content.Context
import android.os.Handler
import android.os.Looper

/**
 * Private text (passwords, one-time codes) leaves the history when its time is up, and the
 * clipboard too if it still holds it. One timer, set for the next clip due to expire.
 */
object PrivateClips {
    private val handler = Handler(Looper.getMainLooper())
    private var pending: Runnable? = null

    /** Removes what has expired, then waits for the next one. */
    fun schedule(context: Context) {
        val app = context.applicationContext
        Thread {
            val result = runCatching { Native.obj("removeExpired") }.getOrNull() ?: return@Thread
            val texts = result.optJSONArray("texts")
            for (index in 0 until (texts?.length() ?: 0)) {
                Clipboard.clearIfCurrent(app, texts!!.optString(index), null)
            }
            val next = if (result.isNull("next")) -1L else result.optLong("next")
            handler.post {
                pending?.let(handler::removeCallbacks)
                pending = null
                if (next >= 0) {
                    val run = Runnable { schedule(app) }
                    pending = run
                    handler.postDelayed(run, next * 1000 + 500)
                }
            }
        }.start()
    }
}
