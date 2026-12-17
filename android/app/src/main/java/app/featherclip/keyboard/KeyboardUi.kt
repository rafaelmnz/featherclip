package app.featherclip.keyboard

import android.graphics.BitmapFactory
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.border
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import app.featherclip.ui.DarkFc
import app.featherclip.ui.LightFc
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.lazy.staggeredgrid.LazyVerticalStaggeredGrid
import androidx.compose.foundation.lazy.staggeredgrid.StaggeredGridCells
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.staggeredgrid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.featherclip.R
import app.featherclip.ui.ClipItem
import app.featherclip.ui.FeatherTheme
import app.featherclip.ui.Fc
import app.featherclip.ui.LocalFc
import app.featherclip.ui.T
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

private val TOOLBAR = 46.dp
private val STRIP = 46.dp
private val MENU_AREA = 60.dp
private val FILTERS = listOf("all" to "All", "pinned" to "Pinned", "text" to "Text", "link" to "Links", "image" to "Images")

/** A key's long-press choices, or the enlarged letter shown while a key is held. */
private class Bubble(val x: Float, val y: Float, val keyWidth: Float, val options: List<String>, val selected: Int)

/**
 * The keyboard's own colours (a dark One UI look): [Fc.bg] the keyboard, [Fc.surface] letter keys,
 * [Fc.sh] function keys, [Fc.sc] the number row, [Fc.primary] the action key, [Fc.sel]/[Fc.onSel]
 * the History pill and the latest clip, [Fc.blue] an autocorrection, [Fc.muted] symbol hints.
 */
private fun keyboardColors(dark: Boolean): Fc = if (dark) {
    DarkFc.copy(
        bg = Color(0xFF161616), sidebar = Color(0xFF161616), surface = Color(0xFF353535), sh = Color(0xFF262626),
        sc = Color(0xFF2B2B2B), text = Color(0xFFF2F2F2), muted = Color(0xFF9A9A9A), os = Color(0xFF3A3A3A),
        primary = Color(0xFF3F7EE8), onPrimary = Color.White, sel = Color(0xFF2E3A4D), onSel = Color(0xFF9CC2FF),
        blue = Color(0xFF9CC2FF), blueBg = Color(0xFF24364F), blueFg = Color(0xFFE6EFFF),
    )
} else {
    LightFc.copy(
        bg = Color(0xFFE4E6EA), sidebar = Color(0xFFE4E6EA), surface = Color.White, sh = Color(0xFFCBD0D7),
        sc = Color(0xFFF2F3F5), text = Color(0xFF1F1F1F), muted = Color(0xFF70757B), os = Color(0xFFC3C8CF),
        primary = Color(0xFF3F7EE8), onPrimary = Color.White, sel = Color(0xFFD6E4FB), onSel = Color(0xFF1A4FB0),
        blue = Color(0xFF1A5FD6), blueBg = Color(0xFFD9E6FC), blueFg = Color(0xFF0E2E66),
    )
}

/** The number row is shorter than the letter rows (40 dp keys to 46). */
private const val NUMBER_ROW_WEIGHT = 48f / 54f

@Composable
fun KeyboardUi(ui: KeyboardState, kb: FeatherKeyboard) {
    FeatherTheme(ui.dark) {
      CompositionLocalProvider(LocalFc provides keyboardColors(ui.dark)) {
        val fc = LocalFc.current
        val rowsTall = if (ui.numberRow) 4 + NUMBER_ROW_WEIGHT else 4f
        val height = ui.keyHeight.dp * rowsTall
        Column(Modifier.fillMaxWidth()) {
        // Above the keyboard, over the app: the text menu for a selection. The app doesn't see
        // this strip as keyboard (FeatherKeyboard.onComputeInsets), and it only takes touches
        // while the menu shows.
        Box(
            Modifier.fillMaxWidth().height(MENU_AREA).onGloballyPositioned { kb.menuAreaHeight = it.size.height },
            contentAlignment = Alignment.BottomCenter,
        ) { if (ui.hasSelection && !ui.trackpad && ui.panel != Panel.Edit) SelectionMenu(ui, kb) }
        Column(
            Modifier.fillMaxWidth().background(fc.bg).windowInsetsPadding(WindowInsets.navigationBars),
        ) {
            Toolbar(ui, kb)
            Box(Modifier.fillMaxWidth().height(height)) {
                when (ui.panel) {
                    Panel.Keys -> OneHanded(ui, kb) { KeyGrid(rowsFor(ui), ui, kb, Modifier.fillMaxSize()) }
                    Panel.Emoji -> CharacterPanel(ui, kb, symbols = false)
                    Panel.Symbols -> CharacterPanel(ui, kb, symbols = true)
                    Panel.Clipboard -> ClipPanel(ui, kb)
                    Panel.Edit -> EditPanel(ui, kb)
                    Panel.Search -> Column(Modifier.fillMaxSize()) {
                        SearchResults(ui, kb)
                        KeyGrid(Layouts.letters(false, false, false), ui, kb, Modifier.fillMaxWidth().weight(1f))
                    }
                }
            }
        }
        }
      }
    }
}

private fun rowsFor(ui: KeyboardState): List<List<Key>> = when (ui.pad) {
    Pad.Letters -> Layouts.letters(ui.numberRow, ui.email, ui.url, ui.hints)
    Pad.Symbols -> Layouts.symbols()
    Pad.More -> Layouts.more()
    Pad.Numbers -> Layouts.numbers(phone = false)
    Pad.Phone -> Layouts.numbers(phone = true)
}

// ----- Toolbar -----------------------------------------------------------------------------------

@Composable
private fun ToolIcon(icon: Int, tint: Color, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    @OptIn(ExperimentalFoundationApi::class)
    Box(
        Modifier.size(TOOLBAR).clip(CircleShape).combinedClickable(onClick = onClick, onLongClick = onLongClick),
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(icon), null, tint = tint, modifier = Modifier.size(21.dp)) }
}

@Composable
private fun Toolbar(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    Row(
        Modifier.fillMaxWidth().height(TOOLBAR).padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        when (ui.panel) {
            Panel.Clipboard -> {
                ToolIcon(R.drawable.ic_kb_keyboard, fc.muted) { kb.closePanel() }
                LazyRow(
                    Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    items(FILTERS) { (key, label) ->
                        Choice(label, ui.clipFilter == key) { ui.clipFilter = key; kb.loadClips() }
                    }
                }
                ToolIcon(R.drawable.ic_search, fc.muted) { kb.openSearch(Panel.Clipboard) }
                ToolIcon(R.drawable.ic_settings, fc.muted) { kb.openSettings() }
            }
            Panel.Search -> {
                ToolIcon(R.drawable.ic_back, fc.muted) { kb.leaveSearch() }
                Box(
                    Modifier.weight(1f).height(36.dp).clip(RoundedCornerShape(18.dp)).background(fc.surface).padding(horizontal = 14.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    val what = when (ui.searchTarget) { Panel.Emoji -> "emoji"; Panel.Symbols -> "symbols"; else -> "clips" }
                    if (ui.query.isEmpty()) T("Search $what", 15.sp, color = fc.muted, maxLines = 1)
                    else T(ui.query + "│", 15.sp, color = fc.text, maxLines = 1)
                }
                ToolIcon(R.drawable.ic_close, fc.muted) { ui.query = ""; kb.searchChanged() }
            }
            else -> {
                val notice = ui.notice
                val latest = ui.latest
                when {
                    notice != null -> Box(Modifier.weight(1f).padding(horizontal = 12.dp), contentAlignment = Alignment.CenterStart) {
                        T(notice, 13.sp, color = fc.text, maxLines = 2, lineHeight = 16.sp)
                    }
                    // A fresh copy first: ten seconds, or until it's pasted or dismissed.
                    latest != null -> LatestClip(latest, ui, kb, Modifier.weight(1f))
                    ui.suggestions.isNotEmpty() && !ui.suggestionsHidden -> {
                        Box(
                            Modifier.padding(start = 2.dp, end = 6.dp).size(34.dp).clip(CircleShape).background(fc.sh)
                                .clickable { kb.hideSuggestions() },
                            contentAlignment = Alignment.Center,
                        ) { Icon(painterResource(R.drawable.ic_kb_previous), null, tint = fc.text, modifier = Modifier.size(16.dp)) }
                        Box(Modifier.weight(1f).fillMaxHeight()) { Suggestions(ui, kb) }
                    }
                    else -> Tools(ui, kb, Modifier.weight(1f))
                }
            }
        }
    }
}

/** The strip when nothing else needs it: clipboard history, emoji, GIFs, symbols, cut, copy, paste and settings. */
@Composable
private fun Tools(ui: KeyboardState, kb: FeatherKeyboard, modifier: Modifier) {
    val fc = LocalFc.current
    Row(modifier.fillMaxHeight(), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.padding(start = 2.dp, end = 4.dp).height(32.dp).clip(RoundedCornerShape(16.dp)).background(fc.sel)
                .clickable { kb.feedback(); kb.openClipboard() }.padding(start = 8.dp, end = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Icon(painterResource(R.drawable.ic_clipboard), null, tint = fc.onSel, modifier = Modifier.size(17.dp))
            T("History", 13.sp, FontWeight.Medium, fc.onSel, maxLines = 1)
        }
        SmallTool(R.drawable.ic_kb_emoji, if (ui.panel == Panel.Emoji) fc.primary else fc.text) { kb.openEmoji() }
        SmallToolText("GIF", fc.text, boxed = true) { kb.openGif() }
        SmallToolText("#+=", if (ui.panel == Panel.Symbols) fc.primary else fc.text) { kb.openSymbols() }
        Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(20.dp).background(fc.os))
        SmallTool(R.drawable.ic_cut, fc.text) { kb.editAction(android.R.id.cut) }
        SmallTool(R.drawable.ic_copy, fc.text) { kb.editAction(android.R.id.copy) }
        SmallTool(R.drawable.ic_kb_paste, fc.text) { kb.editAction(android.R.id.paste) }
        Spacer(Modifier.weight(1f))
        SmallTool(R.drawable.ic_settings, fc.text) { kb.openSettings() }
    }
}

@Composable
private fun SmallTool(icon: Int, tint: Color, onClick: () -> Unit) {
    Box(
        Modifier.width(38.dp).height(36.dp).clip(RoundedCornerShape(10.dp)).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(icon), null, tint = tint, modifier = Modifier.size(22.dp)) }
}

@Composable
private fun SmallToolText(text: String, tint: Color, boxed: Boolean = false, onClick: () -> Unit) {
    Box(
        Modifier.width(38.dp).height(36.dp).clip(RoundedCornerShape(10.dp)).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (boxed) {
            Box(
                Modifier.border(1.6.dp, tint, RoundedCornerShape(4.dp)).padding(horizontal = 3.dp, vertical = 1.dp),
                contentAlignment = Alignment.Center,
            ) { T(text, 9.sp, FontWeight.Bold, tint, maxLines = 1) }
        } else {
            T(text, 13.sp, FontWeight.SemiBold, tint, maxLines = 1)
        }
    }
}

@Composable
private fun ToolText(text: String, tint: Color, onClick: () -> Unit) {
    Box(Modifier.size(TOOLBAR).clip(CircleShape).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        T(text, 20.sp, FontWeight.SemiBold, tint)
    }
}

@Composable
private fun Choice(label: String, selected: Boolean, onClick: () -> Unit) {
    val fc = LocalFc.current
    Box(
        Modifier.height(32.dp).clip(RoundedCornerShape(16.dp)).background(if (selected) fc.sel else Color.Transparent)
            .clickable(onClick = onClick).padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) { T(label, 14.sp, FontWeight.SemiBold, if (selected) fc.onSel else fc.muted) }
}

@Composable
private fun Suggestions(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    // Three slots, the likeliest in the middle.
    val words = ui.suggestions
    val slots = when (words.size) {
        1 -> listOf(null, 0, null)
        2 -> listOf(0, 1, null)
        else -> listOf(0, 1, 2)
    }
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
        slots.forEachIndexed { position, index ->
            if (position > 0) Box(Modifier.width(1.dp).height(20.dp).background(fc.os))
            Box(
                Modifier.weight(1f).fillMaxHeight().then(if (index != null) Modifier.clickable { kb.pick(index) } else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                if (index != null) {
                    // The middle is the best pick, in bold; blue when space will put it in.
                    val best = position == 1
                    val blue = index == ui.correction || index == ui.shortcutSlot
                    val text = if (index == 0 && ui.correction > 0) "\u201C${words[0]}\u201D" else words[index]
                    T(
                        text, if (index == ui.emojiSlot) 22.sp else 16.sp, if (best) FontWeight.SemiBold else FontWeight.Normal,
                        if (blue) fc.blue else fc.text, maxLines = 1,
                    )
                }
            }
        }
    }
}

/** The clip just copied, ready to paste, with a line that runs down its ten seconds. */
@Composable
private fun LatestClip(item: ClipItem, ui: KeyboardState, kb: FeatherKeyboard, modifier: Modifier) {
    val fc = LocalFc.current
    val left = remember(item.id) { Animatable(1f) }
    LaunchedEffect(item.id, ui.latestUntil) {
        val remaining = (ui.latestUntil - System.currentTimeMillis()).coerceAtLeast(0)
        left.snapTo((remaining / 10_000f).coerceIn(0f, 1f))
        left.animateTo(0f, tween(remaining.toInt(), easing = LinearEasing))
        kb.dismissLatest()
    }
    Box(
        modifier.padding(horizontal = 4.dp).height(34.dp).clip(RoundedCornerShape(17.dp)).background(fc.blueBg)
            .clickable { kb.paste(item) },
    ) {
        Row(
            Modifier.fillMaxSize().padding(start = 12.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(painterResource(R.drawable.ic_kb_paste), null, tint = fc.blue, modifier = Modifier.size(16.dp))
            T(preview(item), 14.sp, color = fc.blueFg, maxLines = 1, modifier = Modifier.weight(1f))
            Box(Modifier.clip(RoundedCornerShape(10.dp)).background(fc.bg.copy(alpha = 0.35f)).padding(horizontal = 8.dp, vertical = 3.dp)) {
                T("Tap to paste", 11.sp, color = fc.blue, maxLines = 1)
            }
            Box(Modifier.size(24.dp).clip(CircleShape).clickable { kb.dismissLatest() }, contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_close), null, tint = fc.blue, modifier = Modifier.size(14.dp))
            }
        }
        Box(Modifier.align(Alignment.BottomStart).fillMaxWidth(left.value).height(2.dp).background(fc.blue))
    }
}

private fun iconFor(item: ClipItem) = when {
    item.private -> R.drawable.ic_key
    item.kind == "link" -> R.drawable.ic_link
    item.kind == "image" -> R.drawable.ic_image
    else -> R.drawable.ic_text
}

private fun preview(item: ClipItem): String = when {
    item.private -> "Paste code or password"
    item.kind == "image" -> "Image · ${item.width}×${item.height}"
    else -> item.text.trim().lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.joinToString(" ").take(200)
}

// ----- Keys --------------------------------------------------------------------------------------

private suspend fun AwaitPointerEventScope.upWithin(ms: Long): Boolean? =
    withTimeoutOrNull(ms) { waitForUpOrCancellation() != null }

private enum class Press { Up, Cancel, Hold, Drag }

/** How a press goes: lifted, cancelled, held for [hold] ms, or slid sideways past [slop]. */
private suspend fun AwaitPointerEventScope.press(id: PointerId, start: Offset, hold: Long, slop: Float): Press =
    withTimeoutOrNull(hold) {
        var result: Press? = null
        while (result == null) {
            val event = awaitPointerEvent()
            val change = event.changes.firstOrNull { it.id == id }
            result = when {
                change == null -> Press.Cancel
                !change.pressed -> Press.Up.also { change.consume() }
                kotlin.math.abs(change.position.x - start.x) > slop -> Press.Drag
                else -> null
            }
        }
        result
    } ?: Press.Hold

@Composable
private fun KeyGrid(rows: List<List<Key>>, ui: KeyboardState, kb: FeatherKeyboard, modifier: Modifier) {
    val fc = LocalFc.current
    var bubble by remember { mutableStateOf<Bubble?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var gridWidth by remember { mutableStateOf(0f) }
    val units = rows.maxOf { row -> row.sumOf { it.width.toDouble() } }.toFloat()
    Box(modifier.onGloballyPositioned { origin = it.positionInRoot(); gridWidth = it.size.width.toFloat() }) {
        Column(Modifier.fillMaxSize().padding(horizontal = 3.dp)) {
            for (row in rows) {
                val width = row.sumOf { it.width.toDouble() }.toFloat()
                Row(Modifier.fillMaxWidth().weight(if (row.all { it.number }) NUMBER_ROW_WEIGHT else 1f)) {
                    if (width < units) Spacer(Modifier.weight((units - width) / 2))
                    for (key in row) {
                        KeyCell(key, ui, kb, origin, gridWidth, { bubble = it }, Modifier.weight(key.width).fillMaxHeight())
                    }
                    if (width < units) Spacer(Modifier.weight((units - width) / 2))
                }
            }
        }
        bubble?.let { BubbleView(it, fc) }
        if (ui.trackpad) {
            Row(
                Modifier.align(Alignment.Center).clip(RoundedCornerShape(22.dp)).background(fc.primary)
                    .padding(horizontal = 18.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(painterResource(R.drawable.ic_kb_previous), null, tint = fc.onPrimary, modifier = Modifier.size(18.dp))
                T(if (ui.trackSelecting) "Selecting text" else "Moving the cursor", 15.sp, FontWeight.SemiBold, fc.onPrimary)
                Icon(painterResource(R.drawable.ic_kb_go), null, tint = fc.onPrimary, modifier = Modifier.size(18.dp))
            }
        }
    }
}

@Composable
private fun BubbleView(b: Bubble, fc: Fc) {
    val density = LocalDensity.current
    val height = with(density) { 54.dp.toPx() }
    val cell = b.keyWidth
    val width = cell * b.options.size
    Row(
        Modifier
            .offset { IntOffset(b.x.roundToInt(), (b.y - height).roundToInt().coerceAtLeast(-height.roundToInt())) }
            .width(with(density) { width.toDp() })
            .height(with(density) { height.toDp() })
            .shadow(6.dp, RoundedCornerShape(12.dp))
            .clip(RoundedCornerShape(12.dp))
            .background(fc.surface),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        b.options.forEachIndexed { index, option ->
            val on = index == b.selected && b.options.size > 1
            Box(
                Modifier.weight(1f).fillMaxHeight().padding(3.dp).clip(RoundedCornerShape(9.dp))
                    .background(if (on) fc.primary else Color.Transparent),
                contentAlignment = Alignment.Center,
            ) { T(option, if (option.length > 2) 15.sp else 24.sp, color = if (on) fc.onPrimary else fc.text, maxLines = 1) }
        }
    }
}

@Composable
private fun KeyCell(
    key: Key, ui: KeyboardState, kb: FeatherKeyboard, origin: Offset, gridWidth: Float,
    show: (Bubble?) -> Unit, modifier: Modifier,
) {
    val fc = LocalFc.current
    val density = LocalDensity.current
    var position by remember { mutableStateOf(Offset.Zero) }
    var cellWidth by remember { mutableStateOf(0f) }
    val upper = (ui.shift != Shift.Off || ui.shiftHeld) && ui.pad == Pad.Letters && key.label.length == 1 && key.label[0].isLetter()
    val label = if (upper) key.label.uppercase() else key.label
    val step = with(density) { 8.dp.toPx() }
    val slop = with(density) { 12.dp.toPx() }
    val keySlop = with(density) { 22.dp.toPx() }
    // Read inside the gesture, which outlives recompositions (restarting it would drop a key
    // pressed while another letter changes Shift).
    val currentUpper by rememberUpdatedState(upper)
    val currentLabel by rememberUpdatedState(label)
    val currentGridWidth by rememberUpdatedState(gridWidth)

    Box(
        modifier
            .onGloballyPositioned { position = it.positionInRoot() - origin; cellWidth = it.size.width.toFloat() }
            .pointerInput(key) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    if (ui.trackpad && key.action != Action.Shift) {
                        // A second finger while the cursor moves: select text (as on iPhone).
                        kb.extraFinger(true)
                        waitForUpOrCancellation()
                        kb.extraFinger(false)
                        return@awaitEachGesture
                    }
                    kb.feedback()

                    /** The keyboard as a touchpad until the finger lifts (Settings: from any key). */
                    suspend fun AwaitPointerEventScope.touchpad(start: Offset) {
                        show(null)
                        kb.trackpad(true)
                        kb.feedback()
                        val lineStep = with(density) { ui.keyHeight.dp.toPx() }
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            change.consume()
                            val select = ui.shiftHeld || kb.extraFingers > 0
                            if (ui.shiftHeld) kb.shiftUsedForSelection()
                            kb.trackTo(
                                ((change.position.x - start.x) / step).toInt(),
                                ((change.position.y - start.y) / lineStep).toInt(),
                                select,
                            )
                            if (!change.pressed) break
                        }
                        kb.trackpad(false)
                    }

                    when (key.action) {
                        Action.Shift -> {
                            kb.shiftDown()
                            waitForUpOrCancellation()
                            kb.shiftUp()
                        }
                        Action.Backspace -> {
                            kb.backspace()
                            if (upWithin(400) == null) {
                                val (first, fastest) = ui.backspaceRepeat
                                var delay = first
                                while (upWithin(delay) == null) {
                                    kb.backspace()
                                    delay = (delay - 4).coerceAtLeast(fastest)
                                }
                            }
                        }
                        Action.Space -> when (press(down.id, down.position, ui.holdDelay + 100, slop)) {
                            Press.Up -> kb.onKey(Action.Space)
                            Press.Cancel -> {}
                            // Hold or slide the space bar: move the cursor.
                            Press.Hold, Press.Drag -> touchpad(down.position)
                        }
                        else -> {
                            val typed = (key.action as? Action.Text)?.text
                            val letter = typed != null && !key.function && key.label.isNotBlank()
                            val previewable = letter && key.label.length <= 2
                            if (previewable && ui.preview) show(Bubble(position.x, position.y, cellWidth, listOf(currentLabel), 0))
                            fun commit() = if (typed != null) kb.type(typed) else kb.onKey(key.action)
                            // Sliding sideways from a letter moves the cursor, like the space bar.
                            val result = press(down.id, down.position, if (key.more.isEmpty()) 60_000 else ui.holdDelay, if (letter) keySlop else Float.MAX_VALUE)
                            when (result) {
                                Press.Up -> { show(null); commit() }
                                Press.Cancel -> show(null)
                                Press.Drag -> touchpad(down.position)
                                Press.Hold -> if (key.more.isEmpty()) {
                                    val up = waitForUpOrCancellation()
                                    show(null)
                                    if (up != null) commit()
                                } else {
                                    // Long press: choose among the key's other characters by sliding.
                                    val options = key.more.map { if (currentUpper) it.uppercase() else it }
                                    val width = minOf(cellWidth, currentGridWidth / options.size)
                                    val left = (position.x + cellWidth / 2 - width / 2)
                                        .coerceIn(0f, (currentGridWidth - width * options.size).coerceAtLeast(0f))
                                    var selected = 0
                                    show(Bubble(left, position.y, width, options, selected))
                                    kb.feedback()
                                    while (true) {
                                        val event = awaitPointerEvent()
                                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                        change.consume()
                                        val x = position.x + change.position.x
                                        val index = ((x - left) / width).toInt().coerceIn(0, options.size - 1)
                                        if (index != selected) {
                                            selected = index
                                            show(Bubble(left, position.y, width, options, selected))
                                        }
                                        if (!change.pressed) {
                                            kb.type(key.more[selected])
                                            break
                                        }
                                    }
                                    show(null)
                                }
                            }
                        }
                    }
                }
            }
            .padding(horizontal = 2.5.dp, vertical = 4.dp),
    ) {
        val enter = key.action == Action.Enter
        val background = when {
            enter -> fc.primary
            key.action == Action.Shift && ui.shift == Shift.Locked -> fc.sel
            key.function -> fc.sh
            key.number -> fc.sc
            else -> fc.surface
        }
        Box(
            Modifier.fillMaxSize().shadow(if (ui.dark || ui.trackpad) 0.dp else 0.5.dp, RoundedCornerShape(9.dp))
                .clip(RoundedCornerShape(9.dp)).background(if (ui.trackpad) fc.sh.copy(alpha = 0.6f) else background),
            contentAlignment = Alignment.Center,
        ) {
            // While the space bar moves the cursor the keys go blank and grey.
            if (!ui.trackpad) {
                val tint = if (enter) fc.onPrimary else fc.text
                when (key.action) {
                    Action.Shift -> Icon(
                        painterResource(if (ui.shift == Shift.Off) R.drawable.ic_kb_shift else R.drawable.ic_kb_shift_on),
                        null, tint = if (ui.shift == Shift.Off) fc.text else fc.primary, modifier = Modifier.size(20.dp),
                    )
                    Action.Backspace -> Icon(painterResource(R.drawable.ic_kb_backspace), null, tint = tint, modifier = Modifier.size(22.dp))
                    Action.Emoji -> Icon(painterResource(R.drawable.ic_kb_emoji), null, tint = tint, modifier = Modifier.size(21.dp))
                    Action.Enter -> Icon(
                        painterResource(
                            when (ui.enter) {
                                Enter.Newline -> R.drawable.ic_kb_enter
                                Enter.Go, Enter.Next -> R.drawable.ic_kb_go
                                Enter.Previous -> R.drawable.ic_kb_previous
                                Enter.Search -> R.drawable.ic_search
                                Enter.Send -> R.drawable.ic_kb_send
                                Enter.Done -> R.drawable.ic_check
                            },
                        ),
                        null, tint = tint, modifier = Modifier.size(21.dp),
                    )
                    Action.Space -> T(
                        if (ui.panel == Panel.Search) "" else ui.spaceLabel, 13.sp, color = fc.muted, maxLines = 1,
                    )
                    else -> T(
                        label,
                        when {
                            key.number -> 18.sp
                            label.length > 1 -> 15.sp
                            else -> 21.sp
                        },
                        if (key.function && label.length > 1) FontWeight.SemiBold else FontWeight.Normal, tint, maxLines = 1,
                    )
                }
                key.hint?.let {
                    T(it, 10.5.sp, color = fc.muted, modifier = Modifier.align(Alignment.TopEnd).padding(top = 3.dp, end = 5.dp))
                }
            }
        }
    }
}

// ----- Emoji and symbols ------------------------------------------------------------------------

@Composable
private fun CharacterPanel(ui: KeyboardState, kb: FeatherKeyboard, symbols: Boolean) {
    val fc = LocalFc.current
    val context = LocalContext.current
    val groups = remember(symbols) { Characters.groups(context, symbols) }
    val recents = remember(symbols, ui.panel) { Characters.recents(context, symbols) }
    Column(Modifier.fillMaxSize()) {
        LazyVerticalGrid(
            GridCells.Adaptive(46.dp),
            Modifier.fillMaxWidth().weight(1f),
            contentPadding = PaddingValues(horizontal = 6.dp),
        ) {
            if (recents.isNotEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }, key = "recent") { GroupTitle("Most recent") }
                items(recents, key = { "r$it" }) { glyph -> Glyph(glyph, symbols, kb) }
            }
            for (group in groups) {
                item(span = { GridItemSpan(maxLineSpan) }, key = "t" + group.title) { GroupTitle(group.title) }
                items(group.glyphs, key = { group.title + it.text }) { glyph -> Glyph(glyph.text, symbols, kb) }
            }
        }
        Row(Modifier.fillMaxWidth().height(ui.keyHeight.dp).padding(horizontal = 3.dp, vertical = 4.dp)) {
            PanelButton("ABC", null, fc, Modifier.weight(1.4f)) { kb.closePanel() }
            PanelButton(null, R.drawable.ic_kb_emoji, fc, Modifier.weight(1f), on = !symbols) { kb.openEmoji() }
            PanelButton("Ω", null, fc, Modifier.weight(1f), on = symbols) { kb.openSymbols() }
            PanelButton(null, R.drawable.ic_search, fc, Modifier.weight(1f)) {
                kb.openSearch(if (symbols) Panel.Symbols else Panel.Emoji)
            }
            PanelButton(" ", null, fc, Modifier.weight(2.2f)) { kb.onKey(Action.Space) }
            PanelButton(null, R.drawable.ic_kb_backspace, fc, Modifier.weight(1.4f), repeat = true, kb = kb) { kb.backspace() }
        }
    }
}

@Composable
private fun GroupTitle(title: String) {
    T(title, 12.sp, FontWeight.SemiBold, LocalFc.current.muted, Modifier.padding(start = 6.dp, top = 10.dp, bottom = 4.dp))
}

@Composable
private fun Glyph(glyph: String, symbol: Boolean, kb: FeatherKeyboard) {
    Box(
        Modifier.fillMaxWidth().height(46.dp).clip(RoundedCornerShape(10.dp)).clickable { kb.feedback(); kb.typeCharacter(glyph, symbol) },
        contentAlignment = Alignment.Center,
    ) { T(glyph, if (symbol) 22.sp else 26.sp, color = LocalFc.current.text, maxLines = 1) }
}

/** A button in the panels' bottom rows and the text editing panel. */
@Composable
private fun PanelButton(
    label: String?, icon: Int?, fc: Fc, modifier: Modifier, on: Boolean = false, repeat: Boolean = false,
    kb: FeatherKeyboard? = null, onClick: () -> Unit,
) {
    Box(
        modifier.fillMaxHeight().padding(3.dp).clip(RoundedCornerShape(8.dp))
            .background(if (on) fc.sel else fc.sh)
            .pointerInput(onClick) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false).consume()
                    kb?.feedback()
                    onClick()
                    if (repeat && upWithin(400) == null) {
                        while (upWithin(60) == null) onClick()
                    } else {
                        waitForUpOrCancellation()
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) Icon(painterResource(icon), null, tint = if (on) fc.onSel else fc.text, modifier = Modifier.size(21.dp))
        else T(label.orEmpty(), 16.sp, FontWeight.SemiBold, if (on) fc.onSel else fc.text, maxLines = 1)
    }
}

// ----- Clipboard ---------------------------------------------------------------------------------

@Composable
private fun ClipPanel(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    if (ui.clipsLoaded && ui.clips.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            T(if (ui.clipFilter == "pinned") "No pinned clips" else "Nothing here yet", 15.sp, color = fc.muted)
        }
        return
    }
    // Three columns on a phone (or a folded Fold), five on wider screens. Each clip is as tall
    // as it needs: a short text is one line, an image keeps its shape.
    val columns = if (LocalConfiguration.current.screenWidthDp >= 600) 5 else 3
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val column = (maxWidth - 16.dp - 8.dp * (columns - 1)) / columns
        LazyVerticalStaggeredGrid(
            StaggeredGridCells.Fixed(columns),
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalItemSpacing = 8.dp,
        ) {
            items(ui.clips, key = { it.id }) { ClipCard(it, kb, clipHeight(it, column)) }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ClipCard(item: ClipItem, kb: FeatherKeyboard, height: Dp) {
    val fc = LocalFc.current
    var menu by remember(item.id) { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(14.dp)).background(fc.surface)
            .combinedClickable(onClick = { if (menu) menu = false else kb.paste(item) }, onLongClick = { menu = true }),
    ) {
        if (item.kind == "image") {
            val image by produceState<ImageBitmap?>(null, item.id) { value = withContext(Dispatchers.IO) { thumb(kb, item) } }
            image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                ?: Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { T(preview(item), 12.sp, color = fc.muted) }
        } else {
            Row(Modifier.fillMaxSize().padding(10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (item.private || item.kind == "link") {
                    Icon(painterResource(iconFor(item)), null, tint = fc.muted, modifier = Modifier.size(14.dp).padding(top = 2.dp))
                }
                T(
                    if (item.private) "Private text" else item.text.trim().take(400),
                    13.sp, color = if (item.private) fc.muted else fc.text, maxLines = TEXT_LINES, lineHeight = 16.sp,
                )
            }
        }
        if (item.pinned) {
            Box(
                Modifier.align(Alignment.TopEnd).padding(5.dp).size(20.dp).clip(CircleShape).background(fc.primary),
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_pin), null, tint = fc.onPrimary, modifier = Modifier.size(12.dp)) }
        }
        if (menu) {
            Row(Modifier.fillMaxSize().background(fc.sh), verticalAlignment = Alignment.CenterVertically) {
                MenuAction(R.drawable.ic_pin, if (item.pinned) "Unpin" else "Pin", fc.text) { menu = false; kb.togglePin(item) }
                MenuAction(R.drawable.ic_delete, "Delete", fc.red) { menu = false; kb.delete(item) }
                MenuAction(R.drawable.ic_close, "Cancel", fc.muted) { menu = false }
            }
        }
    }
}

@Composable
private fun RowScope.MenuAction(icon: Int, label: String, tint: Color, onClick: () -> Unit) {
    Column(
        Modifier.weight(1f).fillMaxHeight().clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(painterResource(icon), null, tint = tint, modifier = Modifier.size(20.dp))
        Spacer(Modifier.height(4.dp))
        T(label, 11.sp, FontWeight.SemiBold, tint)
    }
}

private fun thumb(kb: FeatherKeyboard, item: ClipItem): ImageBitmap? = runCatching {
    val bytes = kb.thumbnail(item) ?: return null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (bounds.outWidth / (sample * 2) >= 320) sample *= 2
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })?.asImageBitmap()
}.getOrNull()

@Composable
private fun SearchResults(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    Box(Modifier.fillMaxWidth().height(STRIP), contentAlignment = Alignment.CenterStart) {
        if (ui.searchTarget != Panel.Clipboard) {
            val symbols = ui.searchTarget == Panel.Symbols
            if (ui.characterResults.isEmpty()) {
                T(
                    if (ui.query.isEmpty()) "Type a name, like heart or arrow" else "Nothing matches",
                    14.sp, color = fc.muted, modifier = Modifier.padding(start = 16.dp),
                )
            } else {
                LazyRow(contentPadding = PaddingValues(horizontal = 6.dp)) {
                    items(ui.characterResults.take(80), key = { it.text }) { glyph ->
                        Box(Modifier.width(48.dp)) { Glyph(glyph.text, symbols, kb) }
                    }
                }
            }
        } else if (ui.clips.isEmpty()) {
            T(if (ui.query.isEmpty()) "Type to search your clips" else "No clips match", 14.sp, color = fc.muted, modifier = Modifier.padding(start = 16.dp))
        } else {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(ui.clips.take(40), key = { it.id }) { item ->
                    Row(
                        Modifier.widthIn(max = 220.dp).height(36.dp).clip(RoundedCornerShape(18.dp)).background(fc.surface)
                            .clickable { kb.paste(item) }.padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(painterResource(iconFor(item)), null, tint = fc.muted, modifier = Modifier.size(14.dp))
                        T(preview(item), 14.sp, color = fc.text, maxLines = 1)
                    }
                }
            }
        }
    }
}

// ----- One-handed and text editing --------------------------------------------------------------

/** One-handed mode: the keys shrink to one side, with buttons to switch sides or go back. */
@Composable
private fun OneHanded(ui: KeyboardState, kb: FeatherKeyboard, keys: @Composable () -> Unit) {
    val fc = LocalFc.current
    if (ui.oneHanded == "off") {
        keys()
        return
    }
    Row(Modifier.fillMaxSize()) {
        @Composable
        fun Side() = Column(
            Modifier.weight(0.16f).fillMaxHeight(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceEvenly,
        ) {
            ToolIcon(R.drawable.ic_kb_expand, fc.muted) { kb.setOneHanded("off") }
            ToolIcon(if (ui.oneHanded == "right") R.drawable.ic_kb_previous else R.drawable.ic_kb_go, fc.muted) {
                kb.setOneHanded(if (ui.oneHanded == "right") "left" else "right")
            }
        }
        if (ui.oneHanded == "right") Side()
        Box(Modifier.weight(0.84f).fillMaxHeight()) { keys() }
        if (ui.oneHanded == "left") Side()
    }
}

@Composable
private fun EditPanel(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    @Composable
    fun RowScope.Button(label: String?, icon: Int?, on: Boolean = false, weight: Float = 1f, repeat: Boolean = false, onClick: () -> Unit) {
        Box(
            Modifier.weight(weight).fillMaxHeight().padding(3.dp).clip(RoundedCornerShape(10.dp))
                .background(if (on) fc.sel else fc.surface)
                .pointerInput(onClick) {
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false).consume()
                        kb.feedback()
                        onClick()
                        if (repeat && upWithin(400) == null) {
                            while (upWithin(60) == null) onClick()
                        } else {
                            waitForUpOrCancellation()
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            if (icon != null) Icon(painterResource(icon), null, tint = if (on) fc.onSel else fc.text, modifier = Modifier.size(22.dp))
            else T(label.orEmpty(), 14.sp, FontWeight.SemiBold, if (on) fc.onSel else fc.text, maxLines = 1)
        }
    }
    val KEYCODE_LEFT = android.view.KeyEvent.KEYCODE_DPAD_LEFT
    val KEYCODE_RIGHT = android.view.KeyEvent.KEYCODE_DPAD_RIGHT
    Column(Modifier.fillMaxSize().padding(horizontal = 6.dp, vertical = 4.dp)) {
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Button("Home", null) { kb.editKey(android.view.KeyEvent.KEYCODE_MOVE_HOME) }
            Button(null, R.drawable.ic_up, repeat = true) { kb.editKey(android.view.KeyEvent.KEYCODE_DPAD_UP) }
            Button("End", null) { kb.editKey(android.view.KeyEvent.KEYCODE_MOVE_END) }
            Button("Select all", null) { kb.editAction(android.R.id.selectAll) }
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Button(null, R.drawable.ic_kb_previous, repeat = true) { kb.editKey(KEYCODE_LEFT) }
            Button(if (ui.selecting) "Selecting" else "Select", null, on = ui.selecting) { ui.selecting = !ui.selecting }
            Button(null, R.drawable.ic_kb_go, repeat = true) { kb.editKey(KEYCODE_RIGHT) }
            Button("Copy", null) { kb.editAction(android.R.id.copy) }
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Spacer(Modifier.weight(1f))
            Button(null, R.drawable.ic_down, repeat = true) { kb.editKey(android.view.KeyEvent.KEYCODE_DPAD_DOWN) }
            Spacer(Modifier.weight(1f))
            Button("Cut", null) { kb.editAction(android.R.id.cut) }
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Button("ABC", null, weight = 1.5f) { kb.closePanel() }
            Button(null, R.drawable.ic_kb_backspace, weight = 1.5f, repeat = true) { kb.backspace() }
            Button("Paste", null) { kb.editAction(android.R.id.paste) }
        }
    }
}

private const val TEXT_LINES = 6

/** A clip card's height: text by its line count (up to six), an image by its shape. */
private fun clipHeight(item: ClipItem, column: Dp): Dp {
    if (item.kind == "image" && item.width > 0 && item.height > 0) {
        return (column * (item.height.toFloat() / item.width)).coerceIn(64.dp, 220.dp)
    }
    if (item.private) return 40.dp
    // About 6.5 dp per character at 13 sp, less the card's padding.
    val perLine = ((column.value - 20) / 6.5f).toInt().coerceAtLeast(8)
    val lines = item.text.trim().lineSequence().take(TEXT_LINES).sumOf { line -> (line.length + perLine - 1) / perLine.coerceAtLeast(1) }
        .coerceIn(1, TEXT_LINES)
    return 20.dp + 16.dp * lines
}

/** Text is selected: a floating menu like the app's own (apps don't open theirs for a keyboard's selection). */
@Composable
private fun SelectionMenu(ui: KeyboardState, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    var more by remember { mutableStateOf(false) }
    val actions = if (more) {
        listOf<Pair<String, () -> Unit>>(
            "Select all" to { kb.editAction(android.R.id.selectAll) },
            "Share" to { kb.shareSelection() },
        )
    } else {
        listOf<Pair<String, () -> Unit>>(
            "Cut" to { kb.editAction(android.R.id.cut) },
            "Copy" to { kb.editAction(android.R.id.copy) },
            "Paste" to { kb.editAction(android.R.id.paste) },
            "Translate" to { kb.translateSelection() },
        )
    }
    Row(
        Modifier.padding(bottom = 6.dp).height(48.dp).shadow(8.dp, RoundedCornerShape(24.dp)).clip(RoundedCornerShape(24.dp))
            .background(if (ui.dark) fc.sh else fc.surface).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (more) {
            Box(Modifier.size(40.dp).clip(CircleShape).clickable { more = false }, contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_back), null, tint = fc.text, modifier = Modifier.size(18.dp))
            }
        }
        for ((label, action) in actions) {
            Box(
                Modifier.fillMaxHeight().clip(RoundedCornerShape(20.dp)).clickable { kb.feedback(); more = false; action() }
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.Center,
            ) { T(label, 15.sp, color = fc.text, maxLines = 1) }
        }
        if (!more) {
            Box(Modifier.size(40.dp).clip(CircleShape).clickable { more = true }, contentAlignment = Alignment.Center) {
                T("⋮", 18.sp, FontWeight.Bold, fc.text)
            }
        }
    }
}
