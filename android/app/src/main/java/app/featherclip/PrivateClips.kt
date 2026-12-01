package app.featherclip

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Handler
import android.os.Looper

/**
 * Private text (passwords, one-time codes) leaves the history when its time is up, and the
 * clipboard too if it still holds it. One timer, set for the next clip due to expire. The
 * timer counts only awake time (Doze pauses it), so the screen turning on, unlocking and
 * opening the app check again: expiry is computed from the wall clock.
 */
object PrivateClips {
    private val handler = Handler(Looper.getMainLooper())
    private var pending: Runnable? = null
    @Volatile private var watching = false

    /** Checks again whenever the screen turns on or the phone is unlocked. */
    fun watchScreen(context: Context) {
        if (watching) return
        watching = true
        val app = context.applicationContext
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = schedule(app)
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_USER_PRESENT)
        }
        app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
    }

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
