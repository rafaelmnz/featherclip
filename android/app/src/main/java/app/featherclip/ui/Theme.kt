package app.featherclip.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

/** FeatherClip's Google Material 3 tonal palette (same tokens as the desktop app). */
@Immutable
data class Fc(
    val dark: Boolean,
    val bg: Color, val sidebar: Color, val surface: Color, val sc: Color, val sh: Color,
    val outline: Color, val os: Color, val text: Color, val muted: Color,
    val primary: Color, val onPrimary: Color, val sel: Color, val onSel: Color,
    val blue: Color, val blueBg: Color, val blueFg: Color,
    val green: Color, val greenBg: Color, val greenFg: Color,
    val yellow: Color, val yellowBg: Color, val yellowFg: Color,
    val red: Color, val redBg: Color, val redFg: Color,
    val purple: Color, val purpleBg: Color, val purpleFg: Color,
    val scrim: Color,
) {
    /** Accent, container and on-container colours for a tint name. */
    fun tint(name: String): Triple<Color, Color, Color> = when (name) {
        "blue", "text" -> Triple(blue, blueBg, blueFg)
        "green", "link" -> Triple(green, greenBg, greenFg)
        "yellow", "html" -> Triple(yellow, yellowBg, yellowFg)
        "red", "image" -> Triple(red, redBg, redFg)
        "purple", "file" -> Triple(purple, purpleBg, purpleFg)
        else -> Triple(muted, sc, text)
    }
}

private fun c(hex: Long) = Color(hex)

val LightFc = Fc(
    dark = false,
    bg = c(0xFFF8FAFD), sidebar = c(0xFFF0F4F9), surface = c(0xFFFFFFFF), sc = c(0xFFE9EEF6), sh = c(0xFFDDE3EA),
    outline = c(0xFFC4C7C5), os = c(0xFFE1E3E1), text = c(0xFF1F1F1F), muted = c(0xFF444746),
    primary = c(0xFF0B57D0), onPrimary = c(0xFFFFFFFF), sel = c(0xFFC2E7FF), onSel = c(0xFF001D35),
    blue = c(0xFF1A73E8), blueBg = c(0xFFD3E3FD), blueFg = c(0xFF041E49),
    green = c(0xFF1E8E3E), greenBg = c(0xFFC4EED0), greenFg = c(0xFF072711),
    yellow = c(0xFFE37400), yellowBg = c(0xFFFEF0C7), yellowFg = c(0xFF3B2500),
    red = c(0xFFD93025), redBg = c(0xFFFCE8E6), redFg = c(0xFF410E0B),
    purple = c(0xFF8430CE), purpleBg = c(0xFFF3E8FD), purpleFg = c(0xFF2C0A4F),
    scrim = c(0x52000000),
)

val DarkFc = Fc(
    dark = true,
    bg = c(0xFF131314), sidebar = c(0xFF1E1F20), surface = c(0xFF1E1F20), sc = c(0xFF282A2C), sh = c(0xFF333537),
    outline = c(0xFF444746), os = c(0xFF333537), text = c(0xFFE3E3E3), muted = c(0xFFC4C7C5),
    primary = c(0xFFA8C7FA), onPrimary = c(0xFF062E6F), sel = c(0xFF004A77), onSel = c(0xFFC2E7FF),
    blue = c(0xFFA8C7FA), blueBg = c(0xFF0842A0), blueFg = c(0xFFD3E3FD),
    green = c(0xFF6DD58C), greenBg = c(0xFF0F5223), greenFg = c(0xFFC4EED0),
    yellow = c(0xFFFDD663), yellowBg = c(0xFF593E00), yellowFg = c(0xFFFEF0C7),
    red = c(0xFFF2B8B5), redBg = c(0xFF690D07), redFg = c(0xFFFCE8E6),
    purple = c(0xFFD7AEFB), purpleBg = c(0xFF5B2187), purpleFg = c(0xFFF3E8FD),
    scrim = c(0x80000000),
)

val LocalFc = staticCompositionLocalOf { LightFc }

@Composable
fun FeatherTheme(dark: Boolean, content: @Composable () -> Unit) {
    val fc = if (dark) DarkFc else LightFc
    val scheme = if (dark) {
        darkColorScheme(
            primary = fc.primary, onPrimary = fc.onPrimary, primaryContainer = fc.sel, onPrimaryContainer = fc.onSel,
            background = fc.bg, onBackground = fc.text, surface = fc.surface, onSurface = fc.text,
            surfaceVariant = fc.sc, onSurfaceVariant = fc.muted, outline = fc.outline, outlineVariant = fc.os,
            surfaceContainer = fc.sc, surfaceContainerHigh = fc.sh, surfaceContainerLow = fc.sidebar, error = fc.red,
        )
    } else {
        lightColorScheme(
            primary = fc.primary, onPrimary = fc.onPrimary, primaryContainer = fc.sel, onPrimaryContainer = fc.onSel,
            background = fc.bg, onBackground = fc.text, surface = fc.surface, onSurface = fc.text,
            surfaceVariant = fc.sc, onSurfaceVariant = fc.muted, outline = fc.outline, outlineVariant = fc.os,
            surfaceContainer = fc.sc, surfaceContainerHigh = fc.sh, surfaceContainerLow = fc.sidebar, error = fc.red,
        )
    }
    CompositionLocalProvider(LocalFc provides fc) {
        MaterialTheme(colorScheme = scheme, content = content)
    }
}
