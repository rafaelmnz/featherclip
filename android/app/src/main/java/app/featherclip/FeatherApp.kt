package app.featherclip

import android.app.Application
import android.content.Context
import android.provider.Settings
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import org.json.JSONObject

class FeatherApp : Application() {
    override fun onCreate() {
        super.onCreate()
        instance = this
        start(this)
    }

    companion object {
        lateinit var instance: FeatherApp
            private set

        private val events = MutableSharedFlow<JSONObject>(extraBufferCapacity = 256)

        /** Engine events for the UI (history changed, pairing, transfers...). */
        val bus: SharedFlow<JSONObject> = events

        @Volatile private var started = false

        @Synchronized
        fun start(context: Context) {
            if (started) return
            val name = Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME)
                ?: android.os.Build.MODEL
            Native.request("start", "dataDir" to context.filesDir.absolutePath, "name" to name.take(32))
            started = true
            Thread({ Images.purgeViewerCopies(context); pump(context.applicationContext) }, "featherclip-events").apply {
                isDaemon = true
                start()
            }
            android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
                Thread { Images.purgeViewerCopies(context) }.start()
            }, Images.VIEWER_LIFETIME)
            Ocr.start(context.applicationContext)
            Screenshots.update(context)
            PrivateClips.schedule(context)
            PrivateClips.watchScreen(context)
        }

        private fun pump(context: Context) {
            while (true) {
                val raw = try {
                    // Sleeps until the engine has an event (no periodic wakeups to speak of).
                    Native.nextEvent(15 * 60_000)
                } catch (_: Throwable) {
                    ""
                }
                if (raw.isEmpty()) continue
                val event = try {
                    JSONObject(raw)
                } catch (_: Exception) {
                    continue
                }
                when (event.optString("type")) {
                    // A clip copied on another device: ready to paste here, app open or not.
                    "clipboard" -> {
                        Clipboard.writeReceived(context, event)
                        Sound.clipArrived(context)
                    }
                    "transfer" -> if (event.optLong("total") > 0 && event.optLong("received") >= event.optLong("total")) {
                        Sound.clipArrived(context)
                    }
                    "changed" -> {
                        FeatherService.refresh(context)
                        EdgePanel.refresh(context)
                        Ocr.wake()
                        PrivateClips.schedule(context)
                    }
                    "paired" -> FeatherService.refresh(context)
                }
                events.tryEmit(event)
            }
        }

        fun emit(event: JSONObject) {
            events.tryEmit(event)
        }
    }
}
