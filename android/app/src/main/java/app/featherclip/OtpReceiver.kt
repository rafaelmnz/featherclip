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
                handle(app, text)
            } finally {
                done.finish()
            }
        }.start()
    }

    companion object {
        /** A text older than this (a held-back broadcast) is not copied. */
        private const val MAX_AGE_MS = 10 * 60 * 1000L

        /** Copies the code in [text], if any (and if the setting is on). Call off the main thread. */
        private fun handle(context: Context, text: String) {
            try {
                FeatherApp.start(context)
                // Every code has a digit; skip the engine for messages without one.
                if (text.none { it.isDigit() }) {
                    log("no digits")
                    return
                }
                val code = Native.obj("smsCode", "text" to text).optString("code")
                if (code.isEmpty() || code == "null") {
                    log("no code found, or the setting is off")
                    return
                }
                Clipboard.writeText(context, code, sensitive = true)
                PrivateClips.schedule(context)
                log("copied")
            } catch (error: Throwable) {
                log("failed (${error.javaClass.simpleName})")
            }
        }

        private fun log(message: String) = android.util.Log.i("FeatherClip", "one-time codes: $message")
    }
}
