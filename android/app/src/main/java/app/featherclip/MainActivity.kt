package app.featherclip

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.core.content.ContextCompat
import app.featherclip.ui.AppState
import app.featherclip.ui.FeatherRoot
import app.featherclip.ui.FeatherTheme
import app.featherclip.ui.Screen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var state: AppState? = null

    private val notifications = registerForActivityResult(ActivityResultContracts.RequestPermission()) {
        FeatherService.refresh(this)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        FeatherApp.start(this)
        FeatherService.start(this)
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        setContent {
            val scope = rememberCoroutineScope()
            val app = remember { AppState(applicationContext, scope).also { state = it } }
            LaunchedEffect(Unit) {
                app.start()
                openFrom(intent)
            }
            val dark = when (app.pref("theme-mode", "1")) {
                "0" -> false
                "2" -> true
                else -> isSystemInDarkTheme()
            }
            LaunchedEffect(dark) {
                val bars = if (dark) SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                else SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
                enableEdgeToEdge(bars, bars)
            }
            FeatherTheme(dark) {
                FeatherRoot(app)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openFrom(intent)
    }

    /** The keyboard's settings button opens Settings › Keyboard. */
    private fun openFrom(intent: Intent?) {
        val name = intent?.getStringExtra(EXTRA_SCREEN) ?: return
        intent.removeExtra(EXTRA_SCREEN)
        val screen = Screen.entries.firstOrNull { it.name == name } ?: return
        state?.let {
            if (it.stack.lastOrNull() != screen) {
                it.open(Screen.Settings)
                it.open(screen)
            }
        }
    }

    companion object {
        const val EXTRA_SCREEN = "screen"
    }

    override fun onResume() {
        super.onResume()
        PrivateClips.schedule(this)
        state?.let {
            it.visible.value = true
            it.io { Native.request("probe") }
            it.resumeTick++
            Screenshots.update(this)
            it.refresh()
            it.loadDevices()
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        // The UI is no longer visible: give back the decoded thumbnails.
        @Suppress("DEPRECATION")
        if (level >= TRIM_MEMORY_UI_HIDDEN) state?.trimMemory()
    }

    override fun onPause() {
        super.onPause()
        state?.visible?.value = false
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // Android only hands the clipboard to the app with input focus: record it now.
        if (hasFocus) {
            state?.scope?.launch(Dispatchers.IO) {
                if (runCatching { Clipboard.capture(this@MainActivity) }.getOrDefault(false)) state?.refresh()
            }
        }
    }
}
