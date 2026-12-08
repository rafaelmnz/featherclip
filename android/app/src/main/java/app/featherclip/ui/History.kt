package app.featherclip.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.staggeredgrid.LazyVerticalStaggeredGrid
import androidx.compose.foundation.lazy.staggeredgrid.StaggeredGridCells
import androidx.compose.foundation.lazy.staggeredgrid.StaggeredGridItemSpan
import androidx.compose.foundation.lazy.staggeredgrid.items
import androidx.compose.foundation.lazy.staggeredgrid.rememberLazyStaggeredGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.featherclip.Native
import app.featherclip.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

val FILTERS = listOf(
    Triple<String?, String, String>(null, "All types", "filter"),
    Triple("text", "Text", "text"),
    Triple("link", "Link", "link"),
    Triple("html", "HTML", "html"),
    Triple("image", "Image", "image"),
    Triple("file", "File", "file"),
)

@Composable
fun FilterChips(state: AppState, modifier: Modifier = Modifier) {
    val fc = LocalFc.current
    Row(
        modifier.horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        for ((kind, label, icon) in FILTERS) {
            val tint = if (kind == null) fc.muted else fc.tint(kind).first
            Chip(label, icon, tint, state.filter == kind) {
                state.filter = kind
                state.refresh()
            }
        }
    }
}

@Composable
fun SearchBar(state: AppState, modifier: Modifier = Modifier, height: Dp = 48.dp, onFocus: (Boolean) -> Unit = {}) {
    val fc = LocalFc.current
    var focused by remember { mutableStateOf(false) }
    val active = focused || state.query.isNotEmpty()
    Row(
        modifier
            .height(height)
            .then(if (active) Modifier.shadow(6.dp, RoundedCornerShape(height / 2), spotColor = fc.primary.copy(alpha = 0.3f)) else Modifier)
            .clip(RoundedCornerShape(height / 2))
            .background(if (active) fc.surface else fc.sc)
            .border(if (active) 1.5.dp else 1.dp, if (active) fc.primary else fc.os, RoundedCornerShape(height / 2))
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Ic("search", fc.primary, 18.dp)
        Box(Modifier.weight(1f)) {
            if (state.query.isEmpty()) T("Search clipboard", 15.sp, color = fc.muted, maxLines = 1)
            BasicTextField(
                value = state.query,
                onValueChange = {
                    state.query = it
                    state.refresh()
                },
                singleLine = true,
                textStyle = TextStyle(fontSize = 15.sp, color = fc.text, fontFamily = FontFamily.Default),
                cursorBrush = SolidColor(fc.primary),
                modifier = Modifier.fillMaxWidth().onFocusChanged {
                    focused = it.isFocused
                    onFocus(it.isFocused)
                },
            )
        }
        if (state.query.isNotEmpty()) {
            Box(Modifier.size(28.dp).clip(CircleShape).clickable {
                state.query = ""
                state.refresh()
            }, contentAlignment = Alignment.Center) { Ic("close", fc.muted, 18.dp) }
        }
    }
}

/** Highlights search words in a clip's text. */
fun highlight(text: String, query: String, background: Color, foreground: Color): AnnotatedString {
    val words = query.split(' ').filter { it.isNotBlank() }
    if (words.isEmpty()) return AnnotatedString(text)
    val lower = text.lowercase()
    val marks = BooleanArray(text.length)
    for (word in words) {
        var index = lower.indexOf(word.lowercase())
        while (index >= 0) {
            for (i in index until (index + word.length).coerceAtMost(text.length)) marks[i] = true
            index = lower.indexOf(word.lowercase(), index + word.length)
        }
    }
    return buildAnnotatedString {
        var i = 0
        while (i < text.length) {
            val start = i
            val marked = marks[i]
            while (i < text.length && marks[i] == marked) i++
            if (marked) withStyle(SpanStyle(background = background, color = foreground)) { append(text, start, i) }
            else append(text, start, i)
        }
    }
}

@Composable
private fun Badge(text: String) {
    Box(
        Modifier.height(24.dp).clip(RoundedCornerShape(12.dp)).background(Color(0xCC1F1F1F)).padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) { T(text, 12.sp, FontWeight.SemiBold, Color.White, maxLines = 1) }
}

fun imageBadges(item: ClipItem) = listOfNotNull(
    item.imageFormat.ifEmpty { null },
    if (item.width > 0) "${item.width} × ${item.height}" else null,
    formatSize(item.imageSize),
)

@Composable
fun Checker(modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit) {
    Box(modifier) {
        Image(painterResource(R.drawable.checkerboard), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        content()
    }
}

@Composable
fun ClipImage(state: AppState, item: ClipItem, maxWidth: Int, modifier: Modifier = Modifier) {
    // Start from the cached thumbnail, so a tile scrolled back into view is never blank for a frame.
    val bitmap by produceState(state.cachedImage(item, maxWidth), item.fingerprint, maxWidth) { value = state.image(item, maxWidth) }
    bitmap?.let { Image(it, null, modifier, contentScale = ContentScale.Fit) }
}

data class LinkPreview(val title: String, val description: String, val image: ImageBitmap?)

@Composable
fun rememberPreview(state: AppState, item: ClipItem): LinkPreview? {
    // Keyed by content too: an edited link keeps its id but needs a new preview.
    val preview by produceState<LinkPreview?>(null, item.uid, item.fingerprint) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                val json = Native.obj("linkPreview", "id" to item.id, "uid" to item.uid, "fingerprint" to item.fingerprint)
                val image = if (json.optBoolean("image")) state.linkImage(item.uid, item.fingerprint) else null
                LinkPreview(json.optString("title"), json.optString("description"), image)
            }.getOrNull()
        }
    }
    return preview
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Tile(
    state: AppState,
    item: ClipItem,
    active: Boolean = false,
    modifier: Modifier = Modifier,
    imageHeight: Dp = 184.dp,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val fc = LocalFc.current
    val (accent, container, onContainer) = fc.tint(item.kind)
    val shape = RoundedCornerShape(20.dp)
    Column(
        modifier
            .fillMaxWidth()
            .shadow(if (active) 6.dp else 1.dp, shape, spotColor = if (active) fc.primary else Color.Black)
            .clip(shape)
            .background(fc.surface)
            .border(if (active) 2.5.dp else 1.dp, if (active) fc.primary else fc.os, shape)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick),
    ) {
        // Tonal header: type, age, type badge, pin.
        Box(Modifier.fillMaxWidth().height(52.dp).background(container)) {
            Column(Modifier.padding(start = 16.dp, top = 7.dp)) {
                T(kindLabel(item.kind), 15.5.sp, FontWeight.Bold, onContainer)
                T(age(item.savedAt, state.now), 12.sp, FontWeight.Medium, onContainer.copy(alpha = 0.75f))
            }
            Box(
                Modifier.align(Alignment.TopEnd).padding(top = 9.dp, end = if (item.pinned) 40.dp else 14.dp)
                    .size(34.dp).clip(CircleShape).background(fc.surface.copy(alpha = 0.78f)),
                contentAlignment = Alignment.Center,
            ) { Ic(item.kind, accent, 19.dp) }
            if (item.pinned) {
                Box(
                    Modifier.align(Alignment.TopEnd).padding(top = 14.dp, end = 10.dp).size(24.dp).clip(CircleShape).background(fc.primary),
                    contentAlignment = Alignment.Center,
                ) { Ic("pin", fc.onPrimary, 13.dp) }
            }
        }
        when (item.kind) {
            "image" -> Checker(Modifier.fillMaxWidth().height(imageHeight)) {
                // Grid tiles are at most ~250 dp wide: 640 px covers them sharply at a third of the memory.
                ClipImage(state, item, 640, Modifier.fillMaxSize())
                Row(
                    Modifier.align(Alignment.BottomCenter).padding(bottom = 10.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    // Grid columns fit two badges (type and size in pixels).
                    imageBadges(item).take(if (imageHeight < 184.dp) 2 else 3).forEach { Badge(it) }
                }
            }
            "link" -> LinkBody(state, item)
            "file" -> FileBody(state, item)
            else -> TextBody(state, item)
        }
    }
}

@Composable
private fun TextBody(state: AppState, item: ClipItem) {
    val fc = LocalFc.current
    val mono = item.kind == "html" || item.text.trimStart().startsWith("$") || item.text.startsWith("cargo ")
    Column(Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 9.dp)) {
        Text(
            highlight(item.text.take(600), state.query, fc.sel, fc.onSel),
            style = TextStyle(
                fontSize = if (mono) 13.5.sp else 15.sp,
                lineHeight = 20.sp,
                color = fc.text,
                fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
            ),
            maxLines = 6,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(12.dp))
        T(if (item.private) "Private · hidden" else if (item.chars == 1L) "1 character" else "${item.chars} characters", 12.5.sp, FontWeight.Medium, fc.muted)
    }
}

@Composable
private fun LinkBody(state: AppState, item: ClipItem) {
    val fc = LocalFc.current
    val preview = rememberPreview(state, item)
    Column(Modifier.fillMaxWidth()) {
        preview?.image?.let {
            Image(it, null, Modifier.fillMaxWidth().height(124.dp), contentScale = ContentScale.Crop)
        }
        Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 9.dp)) {
            val title = preview?.title?.takeIf { it.isNotBlank() }
            if (title != null) T(title, 14.5.sp, FontWeight.Bold, maxLines = 1)
            Text(
                highlight(item.text.removePrefix("https://").removePrefix("http://"), state.query, fc.sel, fc.onSel),
                style = TextStyle(fontSize = if (title != null) 12.5.sp else 15.sp, color = if (title != null) fc.muted else fc.text),
                maxLines = if (title != null) 1 else 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun FileBody(state: AppState, item: ClipItem) {
    val fc = LocalFc.current
    val transfer = state.transfers[item.uid]
    val receiving = !item.fileReady
    Column(Modifier.fillMaxWidth()) {
        Box(Modifier.fillMaxWidth().height(if (receiving) 92.dp else 90.dp).background(fc.bg), contentAlignment = Alignment.Center) {
            Box(
                Modifier.size(64.dp, 76.dp).clip(RoundedCornerShape(14.dp)).background(fc.purpleBg),
                contentAlignment = Alignment.Center,
            ) { Ic("file", fc.purple, 34.dp) }
            if (item.extension.isNotEmpty()) {
                Box(
                    Modifier.align(Alignment.Center).offset(y = 38.dp).clip(RoundedCornerShape(9.dp)).background(fc.purple)
                        .padding(horizontal = 8.dp, vertical = 2.dp),
                ) { T(item.extension, 11.sp, FontWeight.ExtraBold, fc.surface) }
            }
        }
        if (receiving) {
            val fraction = transfer?.let { if (it.total > 0) it.received.toFloat() / it.total else 0f } ?: 0f
            Box(
                Modifier.padding(start = 14.dp, end = 14.dp, top = 16.dp).fillMaxWidth().height(6.dp)
                    .clip(RoundedCornerShape(3.dp)).background(fc.sc),
            ) {
                Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().clip(RoundedCornerShape(3.dp)).background(fc.purple))
            }
        }
        Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 9.dp)) {
            Text(
                highlight(item.text, state.query, fc.sel, fc.onSel),
                style = TextStyle(fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = fc.text, fontFamily = FontFamily.Default),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val meta = if (receiving) {
                val percent = transfer?.let { if (it.total > 0) (it.received * 100 / it.total) else 0 } ?: 0
                "Receiving · $percent%"
            } else {
                listOf(item.extension.ifEmpty { item.fileType }, formatSize(item.fileSize)).joinToString(" · ")
            }
            T(meta, 12.5.sp, color = fc.muted, maxLines = 1)
        }
    }
}

/**
 * History grid with Pinned / Recent sections (or search results): 2 columns on the cover
 * screen, 3 on the unfolded screen. Tiles keep their natural height (staggered).
 */
@Composable
fun HistoryList(
    state: AppState,
    modifier: Modifier = Modifier,
    padding: PaddingValues = PaddingValues(start = 16.dp, end = 16.dp, top = 2.dp, bottom = 120.dp),
    activeId: Int? = null,
    columns: Int = 2,
    onClick: (ClipItem) -> Unit,
    onLongClick: (ClipItem) -> Unit,
) {
    val items = state.items
    val grid = rememberLazyStaggeredGridState()
    // A new clip at the top stays visible when the grid is near the top.
    LaunchedEffect(items.firstOrNull()?.id, items.count { it.pinned } > 0, state.query, state.filter) {
        if (grid.firstVisibleItemIndex <= 2 * columns) grid.animateScrollToItem(0)
    }
    val imageHeight = if (columns >= 3) 170.dp else 150.dp
    LazyVerticalStaggeredGrid(
        columns = StaggeredGridCells.Fixed(columns),
        modifier = modifier,
        state = grid,
        contentPadding = padding,
        verticalItemSpacing = 12.dp,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (state.loaded && items.isEmpty()) {
            item(span = StaggeredGridItemSpan.FullLine) { EmptyHistory(state) }
        }
        // contentType lets the grid reuse an image tile's layout for another image tile.
        fun tiles(list: List<ClipItem>) = items(list, key = { it.id }, contentType = { it.kind }) {
            Tile(state, it, it.id == activeId, imageHeight = imageHeight, onClick = { onClick(it) }, onLongClick = { onLongClick(it) })
        }
        if (state.query.isNotEmpty()) {
            item(span = StaggeredGridItemSpan.FullLine) { Section(if (items.size == 1) "1 result" else "${items.size} results") }
            tiles(items)
        } else {
            val pinned = items.filter { it.pinned }
            val recent = items.filterNot { it.pinned }
            if (pinned.isNotEmpty()) {
                item(span = StaggeredGridItemSpan.FullLine) { Section("Pinned") }
                tiles(pinned)
            }
            if (recent.isNotEmpty()) {
                if (pinned.isNotEmpty()) item(span = StaggeredGridItemSpan.FullLine) { Section("Recent", Modifier.padding(top = 6.dp)) }
                tiles(recent)
            }
        }
    }
}

@Composable
private fun EmptyHistory(state: AppState) {
    val fc = LocalFc.current
    Column(
        Modifier.fillMaxWidth().padding(top = 48.dp, start = 24.dp, end = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(64.dp).clip(CircleShape).background(fc.sc), contentAlignment = Alignment.Center) {
            Ic(if (state.query.isEmpty()) "clipboard" else "search", fc.primary, 30.dp)
        }
        T(if (state.query.isEmpty()) "Nothing copied yet" else "No matches", 16.sp, FontWeight.Bold)
        T(
            if (state.query.isEmpty()) "Copy something in any app, or tap + to add a photo or a file."
            else "Try other words, or another type.",
            13.5.sp, color = fc.muted,
        )
    }
}

/** The + button: adds a photo or any file (images become image clips, the rest file clips). */
@Composable
fun BoxScope.AddButton(onAdd: () -> Unit, modifier: Modifier = Modifier) {
    val fc = LocalFc.current
    Box(
        modifier.align(Alignment.BottomEnd).padding(end = 16.dp, bottom = 40.dp).size(56.dp)
            .shadow(6.dp, RoundedCornerShape(16.dp))
            .clip(RoundedCornerShape(16.dp))
            .background(fc.sel)
            .clickable(onClick = onAdd),
        contentAlignment = Alignment.Center,
    ) { Ic("add", fc.onSel, 24.dp) }
}

/** Long-press menu: Copy, Cut, Edit, Pin, Delete (+ Copy text for images, Open for files and links). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ClipActions(state: AppState, item: ClipItem, onDismiss: () -> Unit, onEdit: () -> Unit, onOpen: () -> Unit) {
    val fc = LocalFc.current
    val (accent, container, _) = fc.tint(item.kind)
    val sheet = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = fc.surface, scrimColor = fc.scrim) {
        Column(Modifier.navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 12.dp)) {
            Row(Modifier.padding(start = 8.dp, end = 8.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Box(Modifier.size(40.dp).clip(CircleShape).background(container), contentAlignment = Alignment.Center) { Ic(item.kind, accent, 20.dp) }
                Column(Modifier.weight(1f)) {
                    T(if (item.kind == "image") "Image" else item.text.lineSequence().firstOrNull().orEmpty(), 15.sp, FontWeight.Bold, maxLines = 1)
                    T("${kindLabel(item.kind)} · ${age(item.savedAt, state.now)}", 12.5.sp, color = fc.muted, maxLines = 1)
                }
            }
            val actions = buildList {
                when (item.kind) {
                    "file" -> add(Triple("Open", "file") { onOpen() })
                    "image" -> {
                        add(Triple("Open image", "image") { onOpen() })
                        add(Triple("Copy", "copy") { state.copy(item) })
                        add(Triple("Copy text", "text") { state.copyText(item) })
                    }
                    else -> {
                        add(Triple("Copy", "copy") { state.copy(item) })
                        add(Triple("Cut", "cut") { state.cut(item) })
                        if (item.kind == "link") add(Triple("Open link", "link") { onOpen() })
                        // Private text is never shown in an editable field (keyboards learn from it).
                        if (!item.private) add(Triple("Edit", "edit") { onEdit() })
                    }
                }
                add(Triple(if (item.pinned) "Unpin" else "Pin", "pin") { state.togglePin(item) })
                add(Triple("Delete", "delete") { state.delete(item) })
            }
            for ((label, icon, action) in actions) {
                val danger = icon == "delete"
                Row(
                    Modifier.fillMaxWidth().height(52.dp).clip(RoundedCornerShape(14.dp)).clickable {
                        onDismiss()
                        action()
                    }.padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    Ic(icon, if (danger) fc.red else fc.primary, 20.dp)
                    T(label, 15.sp, FontWeight.SemiBold, if (danger) fc.red else fc.text)
                }
            }
        }
    }
}

@Composable
fun EditDialog(state: AppState, item: ClipItem, onDismiss: () -> Unit) {
    val fc = LocalFc.current
    var body by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(item.id) {
        body = withContext(Dispatchers.IO) { runCatching { Native.obj("clip", "id" to item.id).optString("body") }.getOrNull() }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = fc.surface,
        title = { T("Edit clip", 20.sp, FontWeight.Bold) },
        text = {
            OutlinedTextField(
                value = body.orEmpty(),
                onValueChange = { body = it },
                modifier = Modifier.fillMaxWidth().heightIn(min = 140.dp, max = 360.dp),
                textStyle = TextStyle(fontSize = 15.sp, color = fc.text),
            )
        },
        confirmButton = {
            TextButton(enabled = !body.isNullOrBlank(), onClick = {
                body?.let { state.edit(item, it) }
                onDismiss()
            }) { Text("Save") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

/** Large preview of the selected clip (unfolded layout). */
@Composable
fun DetailPane(state: AppState, item: ClipItem?, onEdit: (ClipItem) -> Unit, onOpen: (ClipItem) -> Unit, modifier: Modifier = Modifier) {
    val fc = LocalFc.current
    val shape = RoundedCornerShape(28.dp)
    Column(modifier.clip(shape).background(fc.surface).border(1.dp, fc.os, shape)) {
        if (item == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                T("Select a clip to see it here", 14.sp, color = fc.muted)
            }
            return@Column
        }
        val (_, container, onContainer) = fc.tint(item.kind)
        Row(Modifier.fillMaxWidth().height(64.dp).background(container).padding(start = 20.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                T(kindLabel(item.kind), 17.sp, FontWeight.Bold, onContainer)
                T(age(item.savedAt, state.now), 12.5.sp, color = onContainer.copy(alpha = 0.75f))
            }
            IconBtn("pin", if (item.pinned) fc.primary else onContainer) { state.togglePin(item) }
            if (item.kind != "image" && item.kind != "file" && !item.private) IconBtn("edit", onContainer) { onEdit(item) }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when (item.kind) {
                "image" -> Checker(Modifier.fillMaxSize()) { ClipImage(state, item, 1600, Modifier.fillMaxSize().padding(16.dp)) }
                "file" -> Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.size(96.dp, 114.dp).clip(RoundedCornerShape(20.dp)).background(fc.purpleBg), contentAlignment = Alignment.Center) {
                        Ic("file", fc.purple, 52.dp)
                    }
                    Spacer(Modifier.height(16.dp))
                    T(item.text, 16.sp, FontWeight.Bold, maxLines = 2, modifier = Modifier.padding(horizontal = 24.dp))
                    T(listOf(item.fileType, formatSize(item.fileSize)).joinToString(" · "), 13.sp, color = fc.muted)
                }
                else -> {
                    var full by remember(item.id) { mutableStateOf(item.text) }
                    LaunchedEffect(item.id) {
                        full = withContext(Dispatchers.IO) {
                            runCatching { Native.obj("clip", "id" to item.id).optString("body") }.getOrDefault(item.text)
                        }
                    }
                    androidx.compose.foundation.text.selection.SelectionContainer {
                        Text(
                            full,
                            Modifier.fillMaxSize().padding(20.dp).verticalScroll(rememberScrollState()),
                            style = TextStyle(
                                fontSize = 16.sp, lineHeight = 23.sp, color = fc.text,
                                fontFamily = if (item.kind == "html") FontFamily.Monospace else FontFamily.Default,
                            ),
                        )
                    }
                }
            }
        }
        if (item.kind == "image") {
            Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                imageBadges(item).forEach { Badge(it) }
            }
        }
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            when (item.kind) {
                "file" -> Pill("Open", icon = "file") { onOpen(item) }
                "image" -> {
                    Pill("Copy", icon = "copy") { state.copy(item) }
                    Pill("Copy text", "tonal", icon = "text") { state.copyText(item) }
                }
                "link" -> {
                    Pill("Copy", icon = "copy") { state.copy(item) }
                    Pill("Open link", "tonal", icon = "link") { onOpen(item) }
                }
                else -> {
                    Pill("Copy", icon = "copy") { state.copy(item) }
                    Pill("Cut", "tonal", icon = "cut") { state.cut(item) }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 14.dp), horizontalArrangement = Arrangement.End) {
            IconBtn("delete", fc.red, tonal = true, size = 19.dp) { state.delete(item) }
        }
    }
}
