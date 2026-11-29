package app.featherclip

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Starts background sync after a reboot or an update, if Launch at startup is on. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        FeatherApp.start(context)
        val autostart = runCatching { Native.obj("preferences").optString("autostart", "1") }.getOrDefault("1")
        if (autostart == "1") FeatherService.start(context)
    }
}
