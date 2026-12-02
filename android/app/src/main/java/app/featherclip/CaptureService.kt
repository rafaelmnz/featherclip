package app.featherclip

import android.accessibilityservice.AccessibilityService
import android.app.Notification
import android.content.Context
import android.graphics.PixelFormat
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

/**
 * Background capture. Android only lets the focused app read the clipboard, so
 * this service watches for real copy signals only (a Copy/Cut button, the
 * system "Copied" confirmation, Ctrl+C / Ctrl+X) and then takes focus with an
 * invisible 1-pixel window for a moment to read the clipboard once, retrying
 * briefly while the copying app finishes writing. Ordinary taps never take
 * focus.
 */
class CaptureService : AccessibilityService() {
    private val main = Handler(Looper.getMainLooper())
    private var window: View? = null
    private var lastSignal = 0L
    /** After a capture, the same copy's other signals (toast, overlay) are ignored. */
    private var quietUntil = 0L

    override fun onServiceConnected() {
        FeatherApp.start(this)
        running = true
    }

    override fun onDestroy() {
        running = false
        removeWindow()
        super.onDestroy()
    }

    override fun onInterrupt() {}

    private var ctrl = false

    override fun onKeyEvent(event: KeyEvent): Boolean {
        when (event.keyCode) {
            // Some keyboards (and injected events) do not set the meta state, so track Ctrl here.
            KeyEvent.KEYCODE_CTRL_LEFT, KeyEvent.KEYCODE_CTRL_RIGHT -> ctrl = event.action == KeyEvent.ACTION_DOWN
            KeyEvent.KEYCODE_C, KeyEvent.KEYCODE_X ->
                if (event.action == KeyEvent.ACTION_UP && (ctrl || event.isCtrlPressed)) signal("shortcut")
        }
        return false
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) {
        if (event.packageName == packageName) return
        if (event.eventType == AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED) otpFromNotification(event)
        when (event.eventType) {
            AccessibilityEvent.TYPE_VIEW_CLICKED -> {
                if (isCopyControl(event.source) || event.text.any(::isCopyLabel) ||
                    isCopyLabel(event.contentDescription)
                ) {
                    signal("event")
                }
            }
            AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED,
            AccessibilityEvent.TYPE_ANNOUNCEMENT,
            AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED,
            -> {
                // System "Copied" toasts and the clipboard confirmation overlay.
                val text = (event.text.joinToString(" ") + " " + (event.contentDescription ?: "")).lowercase()
                val systemUi = event.packageName?.toString()?.let { it == "com.android.systemui" || it.contains("clipboard") } == true
                if (COPIED.any { text.contains(it) } || (systemUi && event.className?.contains("Clipboard", true) == true)) {
                    signal("event")
                }
            }
        }
    }

    /** Settings › Copy one-time codes: a new message notification from the default SMS app. */
    private fun otpFromNotification(event: AccessibilityEvent) {
        val text = OtpReceiver.notificationText(this, event.packageName, event.parcelableData as? Notification) ?: return
        val app = applicationContext
        Thread { OtpReceiver.handle(app, text, "notification") }.start()
    }

    private fun isCopyControl(node: AccessibilityNodeInfo?): Boolean {
        node ?: return false
        val id = node.viewIdResourceName?.substringAfterLast('/')?.lowercase()
        if (id != null && (id == "copy" || id == "cut" || id.startsWith("copy_") || id.endsWith("_copy") ||
                id.contains("copy_link") || id.contains("copytext"))
        ) {
            return true
        }
        return isCopyLabel(node.text) || isCopyLabel(node.contentDescription)
    }

    private fun isCopyLabel(label: CharSequence?): Boolean {
        val text = label?.toString()?.trim()?.lowercase() ?: return false
        if (text.length > 40) return false
        return LABELS.any { text == it || text.startsWith("$it ") }
    }

    /** A copy just happened: read the clipboard after the app has written it. */
    private fun signal(source: String) {
        val now = System.currentTimeMillis()
        if (now - lastSignal < 250 || now < quietUntil) return
        lastSignal = now
        main.removeCallbacksAndMessages(null)
        for (delay in RETRIES) main.postDelayed({ readWithFocus() }, delay)
    }

    private fun readWithFocus() {
        if (window != null) return
        val manager = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        val view = object : View(this) {
            override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
                super.onWindowFocusChanged(hasWindowFocus)
                if (hasWindowFocus) {
                    val added = Clipboard.capture(this@CaptureService)
                    android.util.Log.i("FeatherClip", "background capture: ${if (added) "new clip" else "nothing new"}")
                    if (added) {
                        main.removeCallbacksAndMessages(null)
                        quietUntil = System.currentTimeMillis() + 1500
                    }
                    // Removing the window inside its own focus callback crashes ViewRootImpl: do it next.
                    main.post { removeWindow() }
                }
            }
        }
        val params = WindowManager.LayoutParams(
            1, 1,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.START or Gravity.TOP
            // No alpha=0: fully transparent windows are skipped for focus. The view draws nothing.
        }
        runCatching {
            manager.addView(view, params)
            window = view
            // Never hold focus for long, even if the system does not grant it.
            main.postDelayed({ removeWindow() }, 300)
        }
    }

    private fun removeWindow() {
        val view = window ?: return
        window = null
        runCatching { (getSystemService(Context.WINDOW_SERVICE) as WindowManager).removeViewImmediate(view) }
    }

    companion object {
        @Volatile var running = false
            private set

        private val RETRIES = longArrayOf(150, 400, 900)

        /** Copy and Cut in the languages FeatherClip is used with most. */
        private val LABELS = listOf(
            "copy", "cut", "copy link", "copy text", "copy all", "copy to clipboard",
            "copiar", "recortar", "cortar", "copiar link", "copiar texto", "copiar enlace",
            "copier", "couper", "kopieren", "ausschneiden", "copia", "taglia", "копировать", "复制", "剪切",
        )
        private val COPIED = listOf(
            "copied", "copiado", "copiada", "copié", "kopiert", "copiato", "скопировано", "已复制",
            "clipboard", "área de transferência", "portapapeles",
        )
    }
}
