package app.featherclip.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.featherclip.R

private val ICONS = mapOf(
    "add" to R.drawable.ic_add, "back" to R.drawable.ic_back, "changelog" to R.drawable.ic_changelog,
    "check" to R.drawable.ic_check, "clipboard" to R.drawable.ic_clipboard, "close" to R.drawable.ic_close,
    "copy" to R.drawable.ic_copy, "cut" to R.drawable.ic_cut, "delete" to R.drawable.ic_delete,
    "devices" to R.drawable.ic_devices, "down" to R.drawable.ic_down, "edit" to R.drawable.ic_edit,
    "extension" to R.drawable.ic_extension,
    "file" to R.drawable.ic_file, "filter" to R.drawable.ic_filter,
    "folder" to R.drawable.ic_folder, "font" to R.drawable.ic_font, "html" to R.drawable.ic_html,
    "image" to R.drawable.ic_image, "info" to R.drawable.ic_info,
    "key" to R.drawable.ic_key, "laptop" to R.drawable.ic_laptop, "link" to R.drawable.ic_link,
    "linux" to R.drawable.ic_linux, "menu" to R.drawable.ic_menu, "more" to R.drawable.ic_more,
    "next" to R.drawable.ic_next, "offline" to R.drawable.ic_offline, "palette" to R.drawable.ic_palette,
    "phone" to R.drawable.ic_phone, "pin" to R.drawable.ic_pin, "quit" to R.drawable.ic_quit,
    "rocket" to R.drawable.ic_rocket, "search" to R.drawable.ic_search, "settings" to R.drawable.ic_settings,
    "share" to R.drawable.ic_share, "shield" to R.drawable.ic_shield, "storage" to R.drawable.ic_storage,
    "sync" to R.drawable.ic_sync, "text" to R.drawable.ic_text, "up" to R.drawable.ic_up,
    "update" to R.drawable.ic_update, "windows" to R.drawable.ic_windows, "notifications" to R.drawable.ic_notifications,
)

@Composable
fun Ic(name: String, tint: Color, size: Dp = 20.dp, modifier: Modifier = Modifier) {
    Icon(
        painter = painterResource(ICONS[name] ?: R.drawable.ic_info),
        contentDescription = null,
        tint = tint,
        modifier = modifier.size(size),
    )
}

@Composable
fun T(
    text: String,
    size: TextUnit = 14.sp,
    weight: FontWeight = FontWeight.Normal,
    color: Color = LocalFc.current.text,
    modifier: Modifier = Modifier,
    maxLines: Int = Int.MAX_VALUE,
    lineHeight: TextUnit = TextUnit.Unspecified,
    mono: Boolean = false,
) {
    Text(
        text = text,
        modifier = modifier,
        style = TextStyle(
            fontSize = size,
            fontWeight = weight,
            color = color,
            lineHeight = lineHeight,
            fontFamily = if (mono) androidx.compose.ui.text.font.FontFamily.Monospace else androidx.compose.ui.text.font.FontFamily.Default,
        ),
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
fun IconBtn(name: String, tint: Color, tonal: Boolean = false, size: Dp = 22.dp, onClick: () -> Unit) {
    val fc = LocalFc.current
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(if (tonal) fc.sc else Color.Transparent)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Ic(name, tint, size) }
}

@Composable
fun Section(text: String, modifier: Modifier = Modifier) {
    T(text, 13.sp, FontWeight.Bold, LocalFc.current.muted, modifier.height(28.dp).padding(top = 6.dp))
}

@Composable
fun TopBar(title: String, onBack: (() -> Unit)?, actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().height(64.dp).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (onBack != null) IconBtn("back", LocalFc.current.text, onClick = onBack)
        T(title, 22.sp, FontWeight.Medium, modifier = Modifier.weight(1f).padding(start = 6.dp))
        actions()
    }
}

@Composable
fun Pill(
    label: String,
    style: String = "primary",
    icon: String? = null,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    height: Dp = 40.dp,
    onClick: () -> Unit,
) {
    val fc = LocalFc.current
    val (bg, fg) = when (style) {
        "primary" -> fc.primary to fc.onPrimary
        "tonal" -> fc.sel to fc.onSel
        "danger" -> fc.redBg to fc.red
        else -> Color.Transparent to fc.primary
    }
    Row(
        modifier
            .height(height)
            .clip(RoundedCornerShape(height / 2))
            .background(bg)
            .clickable(enabled = enabled, onClick = onClick)
            .alpha(if (enabled) 1f else 0.4f)
            .padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        if (icon != null) Ic(icon, fg, 16.dp)
        T(label, 14.sp, FontWeight.SemiBold, fg, maxLines = 1)
    }
}

@Composable
fun Chip(label: String, icon: String, iconTint: Color, selected: Boolean, onClick: () -> Unit) {
    val fc = LocalFc.current
    Row(
        Modifier
            .height(32.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(if (selected) fc.sel else fc.surface)
            .border(if (selected) BorderStroke(0.dp, Color.Transparent) else BorderStroke(1.dp, fc.os), RoundedCornerShape(16.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Ic(icon, if (selected) fc.onSel else iconTint, 16.dp)
        T(label, 13.sp, FontWeight.SemiBold, if (selected) fc.onSel else fc.text)
    }
}

/** M3 switch with the check mark in the thumb. */
@Composable
fun FcSwitch(on: Boolean, onChange: (Boolean) -> Unit) {
    val fc = LocalFc.current
    Box(
        Modifier
            .size(48.dp, 28.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(if (on) fc.primary else fc.sc)
            .then(if (on) Modifier else Modifier.border(2.dp, fc.outline, RoundedCornerShape(14.dp)))
            .clickable { onChange(!on) },
    ) {
        if (on) {
            Box(
                Modifier.padding(start = 24.dp, top = 4.dp).size(20.dp).clip(CircleShape).background(fc.onPrimary),
                contentAlignment = Alignment.Center,
            ) { Ic("check", fc.primary, 14.dp) }
        } else {
            Box(Modifier.padding(start = 7.dp, top = 7.dp).size(14.dp).clip(CircleShape).background(fc.outline))
        }
    }
}

@Composable
fun ChoiceBar(choices: List<String>, selected: Int, width: Dp? = 186.dp, height: Dp = 36.dp, onSelect: (Int) -> Unit) {
    val fc = LocalFc.current
    Row(
        Modifier
            .then(if (width != null) Modifier.width(width) else Modifier.fillMaxWidth())
            .height(height)
            .clip(RoundedCornerShape(height / 2))
            .background(fc.sc)
            .border(1.dp, fc.os, RoundedCornerShape(height / 2))
            .padding(if (height > 40.dp) 5.dp else 3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        choices.forEachIndexed { index, label ->
            val on = index == selected
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(height / 2))
                    .background(if (on) fc.sel else Color.Transparent)
                    .clickable { onSelect(index) },
                contentAlignment = Alignment.Center,
            ) { T(label, if (height > 40.dp) 15.sp else 12.sp, if (on) FontWeight.Bold else FontWeight.Medium, if (on) fc.onSel else fc.muted) }
        }
    }
}

@Composable
fun Stepper(label: String, canDown: Boolean, canUp: Boolean, onDown: () -> Unit, onUp: () -> Unit) {
    val fc = LocalFc.current
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(
            Modifier.size(32.dp).clip(CircleShape).background(fc.sc).alpha(if (canDown) 1f else 0.36f)
                .clickable(enabled = canDown, onClick = onDown),
            contentAlignment = Alignment.Center,
        ) { T("−", 16.sp, FontWeight.Bold, fc.primary) }
        T(label, 13.sp, FontWeight.SemiBold, modifier = Modifier.width(64.dp), maxLines = 1)
        Box(
            Modifier.size(32.dp).clip(CircleShape).background(fc.sc).alpha(if (canUp) 1f else 0.36f)
                .clickable(enabled = canUp, onClick = onUp),
            contentAlignment = Alignment.Center,
        ) { T("+", 16.sp, FontWeight.Bold, fc.primary) }
    }
}

sealed interface Trail {
    data class Toggle(val on: Boolean, val change: (Boolean) -> Unit) : Trail
    data class Open(val value: String = "") : Trail
    data class Info(val value: String) : Trail
    data class Choice(val choices: List<String>, val selected: Int, val select: (Int) -> Unit) : Trail
    data class Number(val label: String, val canDown: Boolean, val canUp: Boolean, val down: () -> Unit, val up: () -> Unit) : Trail
    data object None : Trail
}

data class SRow(
    val label: String,
    val icon: String? = null,
    val tint: String = "muted",
    val description: String? = null,
    val trail: Trail = Trail.None,
    val danger: Boolean = false,
    val onClick: (() -> Unit)? = null,
)

@Composable
fun SettingsCard(rows: List<SRow>, modifier: Modifier = Modifier) {
    val fc = LocalFc.current
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(fc.surface)
            .border(1.dp, fc.os, RoundedCornerShape(22.dp)),
    ) {
        rows.forEachIndexed { index, row ->
            if (index > 0) HorizontalDivider(Modifier.padding(horizontal = 18.dp), 1.dp, fc.os)
            val click = row.onClick ?: (row.trail as? Trail.Toggle)?.let { toggle -> { toggle.change(!toggle.on) } }
            Row(
                Modifier
                    .fillMaxWidth()
                    .height(if (row.description != null) 72.dp else 60.dp)
                    .then(if (click != null) Modifier.clickable(onClick = click) else Modifier)
                    .padding(horizontal = 18.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (row.icon != null) {
                    val accent = if (row.danger) fc.red else fc.tint(row.tint).first
                    Box(
                        Modifier.size(40.dp).clip(CircleShape).background(accent.copy(alpha = 0.13f)),
                        contentAlignment = Alignment.Center,
                    ) { Ic(row.icon, accent, 19.dp) }
                }
                Column(Modifier.weight(1f)) {
                    T(row.label, 14.5.sp, FontWeight.SemiBold, if (row.danger) fc.red else fc.text, maxLines = 1)
                    if (row.description != null) {
                        Spacer(Modifier.height(3.dp))
                        T(row.description, 12.5.sp, color = fc.muted, maxLines = 2)
                    }
                }
                when (val trail = row.trail) {
                    is Trail.Toggle -> FcSwitch(trail.on, trail.change)
                    is Trail.Open -> {
                        if (trail.value.isNotEmpty()) T(trail.value, 13.sp, color = fc.muted, maxLines = 1)
                        Ic("next", fc.muted, 16.dp)
                    }
                    is Trail.Info -> T(trail.value, 13.sp, color = fc.muted, maxLines = 1)
                    is Trail.Choice -> ChoiceBar(trail.choices, trail.selected, onSelect = trail.select)
                    is Trail.Number -> Stepper(trail.label, trail.canDown, trail.canUp, trail.down, trail.up)
                    Trail.None -> {}
                }
            }
        }
    }
}

@Composable
fun InfoBox(text: androidx.compose.ui.text.AnnotatedString, modifier: Modifier = Modifier) {
    val fc = LocalFc.current
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(fc.sidebar).padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Ic("info", fc.primary, 18.dp, Modifier.padding(top = 1.dp))
        Text(text, style = TextStyle(fontSize = 13.sp, color = fc.muted, lineHeight = 18.sp, fontFamily = androidx.compose.ui.text.font.FontFamily.Default))
    }
}

@Composable
fun DeviceCard(
    name: String,
    status: String,
    icon: String,
    tint: String,
    local: Boolean = false,
    onClick: (() -> Unit)? = null,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    val fc = LocalFc.current
    val (accent, container, _) = fc.tint(tint)
    Row(
        Modifier
            .fillMaxWidth()
            .height(82.dp)
            .clip(RoundedCornerShape(22.dp))
            .background(fc.surface)
            .border(1.dp, fc.os, RoundedCornerShape(22.dp))
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(Modifier.size(46.dp).clip(CircleShape).background(container), contentAlignment = Alignment.Center) {
            Ic(icon, accent, 22.dp)
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                T(name, 15.sp, FontWeight.Bold, maxLines = 1, modifier = Modifier.weight(1f, fill = false))
                if (local) {
                    Box(
                        Modifier.height(22.dp).clip(RoundedCornerShape(11.dp)).background(fc.greenBg).padding(horizontal = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) { T("This device", 11.5.sp, FontWeight.Bold, fc.greenFg) }
                }
            }
            Spacer(Modifier.height(4.dp))
            T(status, 13.sp, color = fc.muted, maxLines = 1)
        }
        trailing()
    }
}
