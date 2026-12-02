package app.featherclip

import android.app.Notification
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.provider.Telephony

/**
 * Settings › Copy one-time codes: a text message with a code ("482913 is your verification
 * code") puts the code on the clipboard as private text for 10 minutes. The message itself
 * is never stored; only the code, and only when the setting is on.
 *
 * Two routes lead here:
 * - this receiver. Android 17 holds back SMS_RECEIVED for texts with a one-time code for
 *   about three hours from apps targeting SDK 37 (compat change FILTER_GENERIC_OTP), unless
 *   the app is the default SMS app or a few other exempt kinds. That is why the app targets
 *   SDK 36. Texts older than [MAX_AGE_MS] are ignored, so a held-back broadcast never copies
 *   a long-expired code;
 * - the default SMS app's new-message notification, seen by [CaptureService] (Settings ›
 *   Background capture). This also covers RCS chats, which never send SMS_RECEIVED, when
 *   Android doesn't redact the code from the notification.
 * The same code arriving by both routes is copied once. Log lines name the step only, never
 * the message or the code.
 */
class OtpReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) return
        val messages = runCatching { Telephony.Sms.Intents.getMessagesFromIntent(intent) }.getOrNull() ?: return
        val text = messages.joinToString("") { it.displayMessageBody ?: "" }
        if (text.isBlank()) return
        val sent = messages.maxOfOrNull { it.timestampMillis } ?: 0L
        if (sent > 0 && System.currentTimeMillis() - sent > MAX_AGE_MS) {
            log("sms: older than 10 minutes, ignored")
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
        private const val DUPLICATE_WINDOW_MS = 2 * 60 * 1000L
        /** A text older than this (a held-back broadcast) is not copied. */
        private const val MAX_AGE_MS = 10 * 60 * 1000L
        private val lock = Any()
        private var lastCode: String? = null
        private var lastAt = 0L

        /** Copies the code in [text], if any (and if the setting is on). Call off the main thread. */
        fun handle(context: Context, text: String, route: String) {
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
                log("one-time code copied ($route)")
            } catch (error: Throwable) {
                log("$route: failed (${error.javaClass.simpleName})")
            }
        }

        private fun log(message: String) = android.util.Log.i("FeatherClip", "one-time codes: $message")

        /** The message text of a new-message notification from the default SMS app, if it is one. */
        fun notificationText(context: Context, packageName: CharSequence?, notification: Notification?): String? {
            notification ?: return null
            val sms = runCatching { Telephony.Sms.getDefaultSmsPackage(context) }.getOrNull() ?: return null
            if (packageName?.toString() != sms) return null
            if (notification.flags and Notification.FLAG_GROUP_SUMMARY != 0) return null
            val extras = notification.extras ?: return null.also { log("notification: no extras") }
            // MessagingStyle: the newest message; otherwise the big or plain text.
            @Suppress("DEPRECATION") // the typed overload needs API 33; minSdk is 31
            val messages = extras.getParcelableArray(Notification.EXTRA_MESSAGES)
            val newest = messages?.lastOrNull()?.let { (it as? android.os.Bundle)?.getCharSequence("text") }
            val text = newest ?: extras.getCharSequence(Notification.EXTRA_BIG_TEXT) ?: extras.getCharSequence(Notification.EXTRA_TEXT)
            return text?.toString()?.takeIf { it.isNotBlank() }.also { if (it == null) log("notification: no text") }
        }
    }
}
