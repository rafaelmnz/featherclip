package app.featherclip

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.provider.Telephony

/**
 * Settings › Copy one-time codes: a text message with a code ("482913 is your verification
 * code") puts the code on the clipboard as private text for 10 minutes. The message itself
 * is never stored; only the code, and only when the setting is on.
 */
class OtpReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) return
        val messages = runCatching { Telephony.Sms.Intents.getMessagesFromIntent(intent) }.getOrNull() ?: return
        val text = messages.joinToString("") { it.displayMessageBody ?: "" }
        if (text.isBlank()) return
        val done = goAsync()
        val app = context.applicationContext
        Thread {
            try {
                FeatherApp.start(app)
                val code = Native.obj("smsCode", "text" to text).optString("code")
                if (code.isNotEmpty() && code != "null") {
                    Clipboard.writeText(app, code, sensitive = true)
                    PrivateClips.schedule(app)
                }
            } catch (_: Throwable) {
            } finally {
                done.finish()
            }
        }.start()
    }
}
