package app.featherclip

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder

/**
 * Keeps sync running in the background: receives clips from other devices,
 * writes them to the clipboard, delivers queued changes. Runs until the user
 * quits FeatherClip (no self-stop timer).
 */
class FeatherService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        FeatherApp.start(this)
        // No multicast lock: holding one wakes the phone for every broadcast on the network.
        // This phone's own beacons go out without it, and paired devices that hear them connect
        // directly, which tells this phone their new address too.
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_QUIT) {
            runCatching { Native.request("stop") }
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return START_NOT_STICKY
        }
        runCatching { Native.request("resume") }
        startForeground(ID, notification(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        return START_STICKY
    }

    companion object {
        private const val ID = 7
        private const val CHANNEL = "sync"
        const val ACTION_QUIT = "app.featherclip.QUIT"

        fun start(context: Context) {
            runCatching { context.startForegroundService(Intent(context, FeatherService::class.java)) }
        }

        fun quit(context: Context) {
            context.startService(Intent(context, FeatherService::class.java).setAction(ACTION_QUIT))
        }

        fun refresh(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java) ?: return
            if (manager.activeNotifications.any { it.id == ID }) manager.notify(ID, notification(context))
        }

        private fun notification(context: Context): Notification {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, "Sync", NotificationManager.IMPORTANCE_MIN).apply {
                    description = "Shown while FeatherClip syncs in the background"
                    setShowBadge(false)
                },
            )
            val peers = runCatching { Native.obj("devices").optJSONArray("peers")?.length() ?: 0 }.getOrDefault(0)
            val open = PendingIntent.getActivity(
                context, 0, Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            return Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_brand)
                .setContentTitle("Sync on")
                .setContentText(if (peers == 1) "1 paired device" else "$peers paired devices")
                .setContentIntent(open)
                .setOngoing(true)
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
                .build()
        }
    }
}
