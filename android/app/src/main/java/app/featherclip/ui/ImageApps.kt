package app.featherclip.ui

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap

/** An app that can show images, as offered by the picker. */
data class ImageApp(val component: ComponentName, val label: String, val icon: ImageBitmap?)

/** A pending "Open image": the picker shows these apps for this image. */
data class ImageChoice(val uri: Uri, val apps: List<ImageApp>)

/**
 * Settings › Clipboard › Open images with: which app opens images from FeatherClip. Like
 * Android's own chooser, the picker offers "Just once" and "Always"; "Always" is kept here
 * (not as a system default, so it can be changed again in FeatherClip at any time).
 */
object ImageApps {
    private const val PREFS = "featherclip-ui"
    private const val KEY = "image-app"

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun viewIntent(uri: Uri): Intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "image/png")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)

    @Suppress("DEPRECATION")
    private fun handlers(context: Context, uri: Uri) =
        context.packageManager.queryIntentActivities(viewIntent(uri), PackageManager.MATCH_DEFAULT_ONLY)
            .filter { it.activityInfo.exported && it.activityInfo.packageName != context.packageName }

    fun list(context: Context, uri: Uri): List<ImageApp> {
        val pm = context.packageManager
        return handlers(context, uri)
            .map {
                ImageApp(
                    ComponentName(it.activityInfo.packageName, it.activityInfo.name),
                    it.loadLabel(pm).toString(),
                    runCatching { it.loadIcon(pm).toBitmap(96, 96).asImageBitmap() }.getOrNull(),
                )
            }
            .sortedBy { it.label.lowercase() }
    }

    /** The app chosen with "Always", if it is still installed and can open images. */
    fun saved(context: Context, uri: Uri): ComponentName? {
        val name = prefs(context).getString(KEY, null)?.let(ComponentName::unflattenFromString) ?: return null
        return name.takeIf { saved -> handlers(context, uri).any { it.activityInfo.packageName == saved.packageName && it.activityInfo.name == saved.className } }
    }

    @Suppress("DEPRECATION")
    fun savedLabel(context: Context): String? {
        val name = prefs(context).getString(KEY, null)?.let(ComponentName::unflattenFromString) ?: return null
        return runCatching {
            val pm = context.packageManager
            pm.getActivityInfo(name, 0).loadLabel(pm).toString()
        }.getOrNull()
    }

    fun remember(context: Context, component: ComponentName?) {
        prefs(context).edit().apply { if (component == null) remove(KEY) else putString(KEY, component.flattenToString()) }.apply()
    }

    fun launch(context: Context, uri: Uri, component: ComponentName): Boolean =
        runCatching { context.startActivity(viewIntent(uri).setComponent(component)) }.isSuccess
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ImageAppPicker(state: AppState, context: Context) {
    val choice = state.imageChoice ?: return
    val fc = LocalFc.current
    var selected by remember(choice) { mutableStateOf(choice.apps.firstOrNull()?.component) }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    fun open(always: Boolean) {
        val component = selected ?: return
        if (always) ImageApps.remember(context, component)
        state.imageChoice = null
        if (!ImageApps.launch(context, choice.uri, component)) state.message("That app could not open the image")
    }
    ModalBottomSheet(onDismissRequest = { state.imageChoice = null }, sheetState = sheet, containerColor = fc.surface, scrimColor = fc.scrim) {
        Column(Modifier.navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 12.dp)) {
            T("Open image with", 18.sp, FontWeight.Bold, modifier = Modifier.padding(start = 8.dp, bottom = 12.dp))
            LazyColumn(Modifier.heightIn(max = 380.dp)) {
                items(choice.apps, key = { it.component.flattenToString() }) { app ->
                    val active = app.component == selected
                    Row(
                        Modifier.fillMaxWidth().height(60.dp).clip(RoundedCornerShape(16.dp))
                            .background(if (active) fc.sel.copy(alpha = 0.35f) else fc.surface)
                            .border(if (active) 1.5.dp else 0.dp, if (active) fc.primary else fc.surface, RoundedCornerShape(16.dp))
                            .clickable { selected = app.component }
                            .padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        app.icon?.let { Image(it, null, Modifier.size(36.dp)) }
                        T(app.label, 15.sp, FontWeight.SemiBold, maxLines = 1)
                    }
                }
            }
            Row(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = { open(always = false) }, enabled = selected != null) { T("Just once", 15.sp, FontWeight.SemiBold, fc.primary) }
                TextButton(onClick = { open(always = true) }, enabled = selected != null) { T("Always", 15.sp, FontWeight.SemiBold, fc.primary) }
            }
        }
    }
}
