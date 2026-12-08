package app.featherclip

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.provider.Telephony

/**
 * Settings › Copy one-time codes: a text message with a code ("482913 is your verification
 * code") puts the code on the clipboard as private text for 10 minutes. The message itself
 * is never stored; only the code, and only when the setting is on.
 *
 * Android 17 holds back SMS_RECEIVED for texts with a one-time code for about three hours
 * from apps targeting SDK 37 (compat change FILTER_GENERIC_OTP), unless the app is the
 * default SMS app or a few other exempt kinds. That is why the app targets SDK 36. Texts
 * older than [MAX_AGE_MS] are ignored, so a held-back broadcast never copies an expired code.
 *
 * Codes sent as RCS chats (Google's verification codes, for example) never arrive as SMS, so
 * [CaptureService] also passes the default SMS app's new-message notifications here. On a
 * Galaxy Z Fold7 (Android 17) the accessibility event carries the notification's visible text
 * but not the Notification object. A code arriving both ways is copied once.
 * Log lines name the step only, never the message or the code.
 */
class OtpReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) return
        val messages = runCatching { Telephony.Sms.Intents.getMessagesFromIntent(intent) }.getOrNull() ?: return
        val text = messages.joinToString("") { it.displayMessageBody ?: "" }
        if (text.isBlank()) return
        val sent = messages.maxOfOrNull { it.timestampMillis } ?: 0L
        if (sent > 0 && System.currentTimeMillis() - sent > MAX_AGE_MS) {
            log("older than 10 minutes, ignored")
            return
        }
        val done = goAsync()
        val app = context.applicationContext
        Thread {
            try {
                handle(app, text, "sms")
            } finally {
                done.finish()
            }
        }.start()
    }

    companion object {
        /** A text older than this (a held-back broadcast) is not copied. */
        private const val MAX_AGE_MS = 10 * 60 * 1000L
        private const val DUPLICATE_WINDOW_MS = MAX_AGE_MS
        /** Used when the default SMS app can't be read. */
        private val MESSAGING_APPS = setOf("com.google.android.apps.messaging", "com.samsung.android.messaging")
        private val lock = Any()
        private var lastCode: String? = null
        private var lastAt = 0L

        /** A new-message notification from the default SMS app (also covers RCS chats). */
        fun fromNotification(context: Context, event: android.view.accessibility.AccessibilityEvent) {
            val pkg = event.packageName?.toString() ?: return
            // Settings shows Copy one-time codes as off without the SMS permission, so the
            // notification route follows it: no permission, no reading.
            if (context.checkSelfPermission(android.Manifest.permission.RECEIVE_SMS) !=
                android.content.pm.PackageManager.PERMISSION_GRANTED
            ) return
            val sms = runCatching { Telephony.Sms.getDefaultSmsPackage(context) }.getOrNull()
            if (pkg != sms && pkg !in MESSAGING_APPS) return
            // The first entry is the title (the sender, often a short code like "735190"): skip it.
            // When several texts are bundled, the newest is last: read only that one, so an older
            // code is never copied again when a new message without a code arrives.
            val parts = event.text.map { it?.toString().orEmpty() }
            val body = if (parts.size >= 2) parts.drop(1) else parts
            val text = body.lastOrNull()?.takeIf { part -> part.any { it.isDigit() } }
            if (text == null) {
                if (body.any { part -> part.any { it.isDigit() } }) log("notification: newest of ${parts.size} entries has no digits")
                return
            }
            val app = context.applicationContext
            Thread { handle(app, text, "notification") }.start()
        }

        /** Copies the code in [text], if any (and if the setting is on). Call off the main thread. */
        private fun handle(context: Context, text: String, route: String) {
            try {
                FeatherApp.start(context)
                // Every code has a digit; skip the engine for messages without one.
                if (text.none { it.isDigit() }) {
                    log("$route: no digits")
                    return
                }
                val code = Native.obj("smsCode", "text" to text).optString("code")
                if (code.isEmpty() || code == "null") {
                    log("$route: no code found, or the setting is off")
                    return
                }
                val now = System.currentTimeMillis()
                synchronized(lock) {
                    if (code == lastCode && now - lastAt < DUPLICATE_WINDOW_MS) {
                        log("$route: already copied")
                        return
                    }
                    lastCode = code
                    lastAt = now
                }
                Clipboard.writeText(context, code, sensitive = true)
                PrivateClips.schedule(context)
                log("copied ($route)")
            } catch (error: Throwable) {
                log("$route: failed (${error.javaClass.simpleName})")
            }
        }

        private fun log(message: String) = android.util.Log.i("FeatherClip", "one-time codes: $message")
    }
}
