package app.featherclip

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import java.util.concurrent.Executors

/**
 * Settings › Screenshots: new screenshots join the history (and sync) as they are taken.
 * Off by default, because a screenshot can hold anything that was on screen. Only images
 * saved after the option was turned on are read, and only from Screenshots folders.
 */
object Screenshots {
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "featherclip-screenshots").apply { isDaemon = true } }
    private var observer: ContentObserver? = null
    private const val STATE = "screenshots"
    private const val LAST = "last-id"

    val permission: String = if (android.os.Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_IMAGES
    else Manifest.permission.READ_EXTERNAL_STORAGE

    fun allowed(context: Context) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun enabled() = runCatching { Native.obj("preferences").optString("screenshots") == "1" }.getOrDefault(false)

    /** Starts or stops watching to match the setting and the photo permission. */
    @Synchronized
    fun update(context: Context, reset: Boolean = false) {
        val app = context.applicationContext
        val prefs = app.getSharedPreferences(STATE, Context.MODE_PRIVATE)
        val on = enabled() && allowed(app)
        if (on && (reset || !prefs.contains(LAST))) worker.execute {
            // Screenshots taken before the option was on stay out.
            prefs.edit().putLong(LAST, newestId(app)).apply()
        }
        if (on && observer == null) {
            observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) {
                    worker.execute { scan(app) }
                }
            }.also {
                app.contentResolver.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, it)
            }
        } else if (!on && observer != null) {
            app.contentResolver.unregisterContentObserver(observer!!)
            observer = null
        }
    }

    private fun newestId(context: Context): Long = runCatching {
        context.contentResolver.query(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI, arrayOf(MediaStore.Images.Media._ID),
            null, null, "${MediaStore.Images.Media._ID} DESC",
        )?.use { if (it.moveToFirst()) it.getLong(0) else 0L }
    }.getOrNull() ?: 0L

    private fun scan(context: Context) {
        if (!enabled() || !allowed(context)) return
        val prefs = context.getSharedPreferences(STATE, Context.MODE_PRIVATE)
        var last = prefs.getLong(LAST, Long.MAX_VALUE)
        val columns = arrayOf(
            MediaStore.Images.Media._ID, MediaStore.Images.Media.DATE_TAKEN, MediaStore.Images.Media.DATE_ADDED,
        )
        val selection = "${MediaStore.Images.Media._ID} > ? AND ${MediaStore.Images.Media.IS_PENDING} = 0 AND " +
            "(${MediaStore.Images.Media.RELATIVE_PATH} LIKE ? OR ${MediaStore.Images.Media.RELATIVE_PATH} LIKE ?)"
        val args = arrayOf(last.toString(), "%/Screenshots/%", "Screenshots/%")
        runCatching {
            context.contentResolver.query(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI, columns, selection, args, "${MediaStore.Images.Media._ID} ASC",
            )?.use { cursor ->
                while (cursor.moveToNext()) {
                    val id = cursor.getLong(0)
                    val taken = if (!cursor.isNull(1) && cursor.getLong(1) > 0) cursor.getLong(1) / 1000 else cursor.getLong(2)
                    val uri = ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)
                    Images.read(context, uri)?.let { Images.screenshot(it, taken) }
                    last = maxOf(last, id)
                    prefs.edit().putLong(LAST, last).apply()
                }
            }
        }
    }
}
