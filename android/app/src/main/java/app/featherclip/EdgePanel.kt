package app.featherclip

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import android.view.View
import android.widget.RemoteViews
import app.featherclip.ui.ClipItem
import org.json.JSONObject

/**
 * Samsung Edge panel and the home screen widget: the latest clips, tap one to copy it.
 *
 * The Edge panel only shows on regular Galaxy phones: on foldables and tablets One UI Home
 * keeps a fixed list of 13 panels (resource edge_panels_tablet_allow) and drops every other
 * one. The widget, with the same list, works everywhere, the Fold's cover screen included.
 *
 * Samsung no longer publishes its Edge (Look) SDK, so this talks to the panel service
 * directly: the service finds [EdgePanelProvider] through its manifest meta-data, and views
 * reach it through CocktailBarManager, called by reflection (it only exists on Samsung phones;
 * everywhere else every call here does nothing).
 */
object EdgePanel {
    private const val SERVICE = "CocktailBarService"
    private const val DISPLAY_POLICY_GENERAL = 1
    private const val CATEGORY_GLOBAL = 1
    private const val LIMIT = 40
    private const val IMAGES = 4
    private const val THUMB_WIDTH = 240

    const val ACTION_COPY = "app.featherclip.EDGE_COPY"
    const val EXTRA_ID = "id"
    const val EXTRA_KIND = "kind"
    const val EXTRA_FINGERPRINT = "fingerprint"

    private val handler = Handler(Looper.getMainLooper())
    private val pending = Runnable { Thread { updateAll(app ?: return@Thread) }.start() }
    @Volatile private var app: Context? = null

    private fun manager(context: Context): Any? =
        runCatching { context.getSystemService(SERVICE) }.getOrNull()

    private fun ids(context: Context): IntArray {
        val manager = manager(context) ?: return IntArray(0)
        val provider = ComponentName(context, EdgePanelProvider::class.java)
        return runCatching {
            manager.javaClass.getMethod("getCocktailIds", ComponentName::class.java)
                .invoke(manager, provider) as? IntArray
        }.getOrNull()?.filter { it != 0 }?.toIntArray() ?: IntArray(0)
    }

    /** History changed: redraw the panel, at most a few times a second. */
    fun refresh(context: Context) {
        app = context.applicationContext
        handler.removeCallbacks(pending)
        handler.postDelayed(pending, 300)
    }

    fun updateAll(context: Context) {
        updateWidgets(context)
        val ids = ids(context)
        if (ids.isEmpty()) return
        update(context, ids)
    }

    fun updateWidgets(context: Context, ids: IntArray? = null) {
        val widgets = AppWidgetManager.getInstance(context) ?: return
        val all = ids ?: runCatching { widgets.getAppWidgetIds(ComponentName(context, ClipsWidget::class.java)) }.getOrNull()
        if (all == null || all.isEmpty()) return
        val views = views(context, widget = true)
        for (id in all) runCatching { widgets.updateAppWidget(id, views) }
    }

    fun update(context: Context, ids: IntArray) {
        val manager = manager(context) ?: return
        val views = views(context, widget = false)
        val method = runCatching {
            manager.javaClass.getMethod(
                "updateCocktail", Int::class.javaPrimitiveType, Int::class.javaPrimitiveType,
                Int::class.javaPrimitiveType, RemoteViews::class.java, RemoteViews::class.java,
            )
        }.getOrNull() ?: return
        for (id in ids) {
            runCatching { method.invoke(manager, id, DISPLAY_POLICY_GENERAL, CATEGORY_GLOBAL, views, null) }
        }
    }

    private fun clips(): List<ClipItem> = runCatching {
        // Files can't go on the clipboard from here, so the panel shows text, links and images.
        ClipItem.list(Native.array("history", "query" to "", "filter" to null, "limit" to LIMIT + 20))
            .filter { it.kind != "file" }
            .take(LIMIT)
    }.getOrDefault(emptyList())

    private fun views(context: Context, widget: Boolean): RemoteViews {
        val pkg = context.packageName
        val root = RemoteViews(pkg, R.layout.edge_panel)
        val clips = clips()
        // The Edge panel draws its own background; a widget needs one.
        if (widget) root.setInt(R.id.edge_root, "setBackgroundResource", R.drawable.widget_background)

        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        root.setOnClickPendingIntent(R.id.edge_title, open)
        root.setOnClickPendingIntent(R.id.edge_empty, open)

        root.setViewVisibility(R.id.edge_empty, if (clips.isEmpty()) View.VISIBLE else View.GONE)
        root.setViewVisibility(R.id.edge_list, if (clips.isEmpty()) View.GONE else View.VISIBLE)

        val items = RemoteViews.RemoteCollectionItems.Builder().setHasStableIds(true).setViewTypeCount(2)
        var images = 0
        for (clip in clips) {
            val row = if (clip.kind == "image" && images < IMAGES) {
                val thumb = thumbnail(clip)
                if (thumb != null) {
                    images++
                    RemoteViews(pkg, R.layout.edge_row_image).apply { setImageViewBitmap(R.id.edge_row_image, thumb) }
                } else textRow(pkg, clip)
            } else textRow(pkg, clip)
            row.setViewVisibility(R.id.edge_row_pin, if (clip.pinned) View.VISIBLE else View.GONE)
            row.setOnClickFillInIntent(
                R.id.edge_row,
                Intent().putExtra(EXTRA_ID, clip.id).putExtra(EXTRA_KIND, clip.kind).putExtra(EXTRA_FINGERPRINT, clip.fingerprint),
            )
            items.addItem(clip.id.toLong(), row)
        }
        root.setRemoteAdapter(R.id.edge_list, items.build())

        val copy = PendingIntent.getBroadcast(
            context, 1, Intent(context, EdgePanelActions::class.java).setAction(ACTION_COPY),
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        root.setPendingIntentTemplate(R.id.edge_list, copy)
        return root
    }

    private fun textRow(pkg: String, clip: ClipItem): RemoteViews {
        val row = RemoteViews(pkg, R.layout.edge_row_text)
        val text = when (clip.kind) {
            "image" -> "Image · ${clip.width}×${clip.height}"
            else -> clip.text.trim().lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.take(3).joinToString("\n")
        }
        row.setTextViewText(R.id.edge_row_text, text.take(240))
        row.setImageViewResource(
            R.id.edge_row_icon,
            when {
                clip.private -> R.drawable.ic_key
                clip.kind == "link" -> R.drawable.ic_link
                clip.kind == "image" -> R.drawable.ic_image
                clip.kind == "html" -> R.drawable.ic_html
                else -> R.drawable.ic_text
            },
        )
        return row
    }

    private fun thumbnail(clip: ClipItem): Bitmap? = runCatching {
        val bytes = Native.data("image", "id" to clip.id, "fingerprint" to clip.fingerprint) ?: return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= THUMB_WIDTH) sample *= 2
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
            ?: return null
        // Small enough that four of them fit in one update (binder transactions are capped at 1 MB).
        // Tall images are cropped to their middle, so a screenshot doesn't fill the whole panel.
        val width = minOf(THUMB_WIDTH, bitmap.width)
        val scaled = Bitmap.createScaledBitmap(bitmap, width, (bitmap.height.toLong() * width / bitmap.width).toInt().coerceAtLeast(1), true)
        val height = minOf(scaled.height, width * 2 / 3)
        if (scaled.height > height) Bitmap.createBitmap(scaled, 0, (scaled.height - height) / 2, width, height) else scaled
    }.getOrNull()

    /** Copies a clip, as tapping it in the app does. */
    fun copy(context: Context, id: Int, kind: String, fingerprint: String) {
        if (kind == "file") return
        val clip = runCatching { Native.obj("use", "id" to id) }.getOrNull() ?: return
        when (kind) {
            "image" -> Native.data("image", "id" to id, "fingerprint" to fingerprint)?.let {
                Clipboard.writeImage(context, it)
            }
            else -> Clipboard.writeText(context, clip.optString("body"), sensitive = clip.optBoolean("private"))
        }
        FeatherApp.emit(JSONObject().put("type", "changed"))
        updateAll(context)
    }
}

/** The Edge panel itself, as the panel service sees it. */
class EdgePanelProvider : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val ids = when (intent.action) {
            "com.samsung.android.cocktail.action.COCKTAIL_UPDATE",
            "com.samsung.android.cocktail.v2.action.COCKTAIL_UPDATE" -> intent.getIntArrayExtra("cocktailIds")
            "com.samsung.android.cocktail.action.COCKTAIL_VISIBILITY_CHANGED" ->
                // 1: the panel came into view.
                if (intent.getIntExtra("cocktailVisibility", 0) == 1) intArrayOf(intent.getIntExtra("cocktailId", 0)) else null
            "com.samsung.android.cocktail.action.COCKTAIL_ENABLED" -> null.also { EdgePanel.refresh(context) }
            else -> null
        }?.filter { it != 0 }?.toIntArray() ?: return
        if (ids.isEmpty()) return
        val result = goAsync()
        Thread {
            try {
                FeatherApp.start(context)
                EdgePanel.update(context, ids)
            } finally {
                result.finish()
            }
        }.start()
    }
}

/** Home screen widget with the same list as the Edge panel. */
class ClipsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val result = goAsync()
        Thread {
            try {
                FeatherApp.start(context)
                EdgePanel.updateWidgets(context, ids)
            } finally {
                result.finish()
            }
        }.start()
    }
}

/** Taps in the panel (not exported: only the panel's own pending intents reach it). */
class EdgePanelActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val result = goAsync()
        Thread {
            try {
                FeatherApp.start(context)
                val id = intent.getIntExtra(EdgePanel.EXTRA_ID, -1)
                if (intent.action == EdgePanel.ACTION_COPY && id >= 0) {
                    EdgePanel.copy(
                        context, id,
                        intent.getStringExtra(EdgePanel.EXTRA_KIND).orEmpty(),
                        intent.getStringExtra(EdgePanel.EXTRA_FINGERPRINT).orEmpty(),
                    )
                }
            } finally {
                result.finish()
            }
        }.start()
    }
}
