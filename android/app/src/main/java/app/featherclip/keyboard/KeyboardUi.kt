package app.featherclip.keyboard

import android.graphics.BitmapFactory
import android.view.ContextThemeWrapper
import androidx.compose.foundation.ExperimentalFoundationApi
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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.emoji2.emojipicker.EmojiPickerView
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
private val FILTERS = listOf("all" to "All", "pinned" to "Pinned", "text" to "Text", "link" to "Links", "image" to "Images")

/** A key's long-press choices, or the enlarged letter shown while a key is held. */
private class Bubble(val x: Float, val y: Float, val keyWidth: Float, val options: List<String>, val selected: Int)

@Composable
fun KeyboardUi(ui: KeyboardState, kb: FeatherKeyboard) {
    FeatherTheme(ui.dark) {
        val fc = LocalFc.current
        val rowsTall = if (ui.numberRow) 5 else 4
        val height = ui.keyHeight.dp * rowsTall
        Column(
            Modifier.fillMaxWidth().background(fc.sidebar).windowInsetsPadding(WindowInsets.navigationBars),
        ) {
            Toolbar(ui, kb)
            Box(Modifier.fillMaxWidth().height(height)) {
                when (ui.panel) {
                    Panel.Keys -> OneHanded(ui, kb) { KeyGrid(rowsFor(ui), ui, kb, Modifier.fillMaxSize()) }
                    Panel.Emoji -> EmojiPanel(ui, kb)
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
                ToolIcon(R.drawable.ic_search, fc.muted) { kb.openSearch() }
                ToolIcon(R.drawable.ic_settings, fc.muted) { kb.openSettings() }
            }
            Panel.Search -> {
                ToolIcon(R.drawable.ic_back, fc.muted) { ui.query = ""; ui.panel = Panel.Clipboard; kb.loadClips() }
                Box(
                    Modifier.weight(1f).height(36.dp).clip(RoundedCornerShape(18.dp)).background(fc.surface).padding(horizontal = 14.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    if (ui.query.isEmpty()) T("Search clips", 15.sp, color = fc.muted, maxLines = 1)
                    else T(ui.query + "│", 15.sp, color = fc.text, maxLines = 1)
                }
                ToolIcon(R.drawable.ic_close, fc.muted) { ui.query = ""; kb.loadClips() }
            }
            else -> {
                ToolIcon(R.drawable.ic_clipboard, fc.primary) { kb.openClipboard() }
                Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                    val notice = ui.notice
                    val latest = ui.latest
                    when {
                        notice != null -> T(notice, 13.sp, color = fc.text, maxLines = 2, lineHeight = 16.sp)
                        ui.suggestions.isNotEmpty() -> Suggestions(ui, kb)
                        latest != null -> LatestClip(latest, kb)
                        // Nothing to suggest: the tools.
                        else -> Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                            ToolIcon(R.drawable.ic_kb_emoji, fc.muted) { kb.openEmoji() }
                            ToolIcon(R.drawable.ic_kb_cursor, if (ui.panel == Panel.Edit) fc.primary else fc.muted) {
                                if (ui.panel == Panel.Edit) kb.closePanel() else kb.openEdit()
                            }
                            ToolIcon(R.drawable.ic_kb_mic, fc.muted) { kb.voiceInput() }
                            ToolIcon(R.drawable.ic_kb_onehand, if (ui.oneHanded != "off") fc.primary else fc.muted) {
                                kb.setOneHanded(if (ui.oneHanded == "off") "right" else "off")
                            }
                        }
                    }
                }
                if (ui.switchKey) ToolIcon(R.drawable.ic_kb_keyboard, fc.muted, onLongClick = { kb.pickKeyboard() }) { kb.switchKeyboard() }
                ToolIcon(R.drawable.ic_settings, fc.muted) { kb.openSettings() }
            }
        }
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
                    val chosen = index == ui.correction || index == ui.shortcutSlot
                    val text = if (index == 0 && ui.correction > 0) "\u201C${words[0]}\u201D" else words[index]
                    T(
                        text, if (index == ui.emojiSlot) 22.sp else 16.sp, if (chosen) FontWeight.Bold else FontWeight.Normal,
                        if (chosen) fc.primary else fc.text, maxLines = 1,
                    )
                }
            }
        }
    }
}

@Composable
private fun LatestClip(item: ClipItem, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    Row(
        Modifier.widthIn(max = 280.dp).height(34.dp).clip(RoundedCornerShape(17.dp)).background(fc.sel)
            .clickable { kb.paste(item) }.padding(start = 12.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(iconFor(item)), null, tint = fc.onSel, modifier = Modifier.size(16.dp))
        T(preview(item), 14.sp, color = fc.onSel, maxLines = 1, modifier = Modifier.weight(1f, fill = false))
        Box(Modifier.size(28.dp).clip(CircleShape).clickable { kb.dismissLatest() }, contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.ic_close), null, tint = fc.onSel, modifier = Modifier.size(14.dp))
        }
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

@Composable
private fun KeyGrid(rows: List<List<Key>>, ui: KeyboardState, kb: FeatherKeyboard, modifier: Modifier) {
    val fc = LocalFc.current
    var bubble by remember { mutableStateOf<Bubble?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var gridWidth by remember { mutableStateOf(0f) }
    val units = rows.maxOf { row -> row.sumOf { it.width.toDouble() } }.toFloat()
    Box(modifier.onGloballyPositioned { origin = it.positionInRoot(); gridWidth = it.size.width.toFloat() }) {
        Column(Modifier.fillMaxSize().padding(horizontal = 3.dp, vertical = 2.dp)) {
            for (row in rows) {
                val width = row.sumOf { it.width.toDouble() }.toFloat()
                Row(Modifier.fillMaxWidth().weight(1f)) {
                    if (width < units) Spacer(Modifier.weight((units - width) / 2))
                    for (key in row) {
                        KeyCell(key, ui, kb, origin, gridWidth, { bubble = it }, Modifier.weight(key.width).fillMaxHeight())
                    }
                    if (width < units) Spacer(Modifier.weight((units - width) / 2))
                }
            }
        }
        bubble?.let { BubbleView(it, fc) }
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
    val upper = ui.shift != Shift.Off && ui.pad == Pad.Letters && key.label.length == 1 && key.label[0].isLetter()
    val label = if (upper) key.label.uppercase() else key.label
    val step = with(density) { 9.dp.toPx() }
    val slop = with(density) { 14.dp.toPx() }

    Box(
        modifier
            .onGloballyPositioned { position = it.positionInRoot() - origin; cellWidth = it.size.width.toFloat() }
            .pointerInput(key, upper, ui.panel) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    kb.feedback()
                    when (key.action) {
                        Action.Shift -> {
                            kb.onKey(Action.Shift)
                            waitForUpOrCancellation()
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
                        Action.Space -> {
                            // Drag along the space bar to move the cursor; hold to pick a keyboard.
                            var moved = 0f
                            var steps = 0
                            var dragging = false
                            var done = false
                            val held = upWithin(500)
                            if (held == true) {
                                kb.onKey(Action.Space)
                                done = true
                            } else if (held == null) {
                                // Still down after half a second without a drag: keyboard picker.
                                kb.pickKeyboard()
                                waitForUpOrCancellation()
                                done = true
                            }
                            while (!done) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                moved = change.position.x - down.position.x
                                if (!dragging && kotlin.math.abs(moved) > slop) dragging = true
                                if (dragging) {
                                    val target = (moved / step).toInt()
                                    kb.moveCursor(target - steps)
                                    steps = target
                                }
                                change.consume()
                                if (!change.pressed) {
                                    if (!dragging) kb.onKey(Action.Space)
                                    done = true
                                }
                            }
                        }
                        else -> {
                            val previewable = key.action is Action.Text && key.label.isNotBlank() &&
                                key.label.length <= 2 && !key.function
                            if (previewable && ui.preview) show(Bubble(position.x, position.y, cellWidth, listOf(label), 0))
                            val result = upWithin(if (key.more.isEmpty()) 10_000 else ui.holdDelay)
                            val typed = (key.action as? Action.Text)?.text
                            when (result) {
                                true -> {
                                    show(null)
                                    if (typed != null) kb.type(typed) else kb.onKey(key.action)
                                }
                                false -> show(null)
                                null -> if (key.more.isEmpty()) {
                                    val up = waitForUpOrCancellation()
                                    show(null)
                                    if (up != null) {
                                        if (typed != null) kb.type(typed) else kb.onKey(key.action)
                                    }
                                } else {
                                    // Long press: choose among the key's other characters by sliding.
                                    val options = key.more.map { if (upper) it.uppercase() else it }
                                    val width = minOf(cellWidth, gridWidth / options.size)
                                    val left = (position.x + cellWidth / 2 - width / 2)
                                        .coerceIn(0f, (gridWidth - width * options.size).coerceAtLeast(0f))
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
            .padding(horizontal = 3.dp, vertical = 4.dp),
    ) {
        val enter = key.action == Action.Enter
        val background = when {
            enter -> fc.primary
            key.action == Action.Shift && ui.shift == Shift.Locked -> fc.sel
            key.function -> fc.sh
            else -> fc.surface
        }
        Box(
            Modifier.fillMaxSize().shadow(if (ui.dark) 0.dp else 0.5.dp, RoundedCornerShape(8.dp))
                .clip(RoundedCornerShape(8.dp)).background(background),
            contentAlignment = Alignment.Center,
        ) {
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
                    if (ui.panel == Panel.Search) "" else ui.spaceLabel, 12.sp, color = fc.muted, maxLines = 1,
                )
                else -> T(
                    label, if (key.function || label.length > 2) 14.sp else 21.sp,
                    if (key.function) FontWeight.SemiBold else FontWeight.Normal, tint, maxLines = 1,
                )
            }
            key.hint?.let {
                T(it, 10.sp, color = fc.muted, modifier = Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = 4.dp))
            }
        }
    }
}

// ----- Emoji -------------------------------------------------------------------------------------

@Composable
private fun EmojiPanel(ui: KeyboardState, kb: FeatherKeyboard) {
    Column(Modifier.fillMaxSize()) {
        AndroidView(
            factory = { context ->
                val theme = if (ui.dark) android.R.style.Theme_DeviceDefault else android.R.style.Theme_DeviceDefault_Light
                EmojiPickerView(ContextThemeWrapper(context, theme)).apply {
                    emojiGridColumns = 9
                    setOnEmojiPickedListener { kb.typeEmoji(it.emoji) }
                }
            },
            modifier = Modifier.fillMaxWidth().weight(1f),
        )
        KeyGrid(
            listOf(
                listOf(
                    Key("ABC", Action.Mode(Pad.Letters), 1.5f, function = true),
                    Key(" ", Action.Space, 5f),
                    Key("backspace", Action.Backspace, 1.5f, function = true),
                ),
            ),
            ui, kb, Modifier.fillMaxWidth().height(ui.keyHeight.dp),
        )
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
    LazyVerticalGrid(
        // Three columns on a phone (or a folded Fold), five on wider screens.
        GridCells.Fixed(if (LocalConfiguration.current.screenWidthDp >= 600) 5 else 3),
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(ui.clips, key = { it.id }) { ClipCard(it, kb) }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ClipCard(item: ClipItem, kb: FeatherKeyboard) {
    val fc = LocalFc.current
    var menu by remember(item.id) { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().height(92.dp).clip(RoundedCornerShape(14.dp)).background(fc.surface)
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
                    if (item.private) "Private text" else item.text.trim().take(300),
                    13.sp, color = if (item.private) fc.muted else fc.text, maxLines = 4, lineHeight = 16.sp,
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
        if (ui.clips.isEmpty()) {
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
