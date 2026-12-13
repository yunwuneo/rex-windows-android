@file:OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class, androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import com.rex.android.core.model.normalizeExternalImageUri
import android.view.KeyEvent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.focusGroup
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.zIndex
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import com.rex.android.core.designsystem.*
import com.rex.android.core.player.formatPlaybackTime
import com.rex.android.feature.shared.FeedCard
import com.rex.android.feature.shared.UiState
import com.rex.android.feature.shared.isCollectionFolder
import com.rex.android.feature.shared.episodeCardSubtitle
import com.rex.android.feature.shared.localizedSubtitle
import com.rex.android.feature.shared.wideArtwork
import kotlinx.coroutines.CancellationException

internal val TvHorizontalSafe = 48.dp
internal val TvVerticalSafe = 27.dp
internal val TvFocusBlue = Color(0xFF9AB5FF)
internal val LocalTvDrawer = compositionLocalOf<FocusRequester?> { null }
internal val LocalTvFocus = compositionLocalOf<TvFocusTargets?> { null }

internal class TvFocusTargets(private val onFocus: (String) -> Unit) {
    private val targets = mutableStateMapOf<String, FocusRequester>()
    val hasTargets get() = targets.isNotEmpty()
    private var focused: String? = null
    fun attach(id: String, target: FocusRequester) { targets[id] = target }
    fun detach(id: String, target: FocusRequester) { if (targets[id] == target) targets.remove(id) }
    fun request(id: String?): Boolean {
        val target = id?.let(targets::get) ?: return false
        return target.tryFocus() && focused == id
    }
    fun changed(id: String, active: Boolean) {
        if (active) {
            focused = id
            onFocus(id)
        } else if (focused == id) focused = null
    }
}

internal fun FocusRequester.tryFocus() = runCatching { requestFocus() }.isSuccess

@Composable
internal fun Modifier.tvTarget(id: String): Modifier {
    val targets = LocalTvFocus.current ?: return this
    val requester = remember(targets, id) { FocusRequester() }
    DisposableEffect(targets, id, requester) {
        targets.attach(id, requester)
        onDispose { targets.detach(id, requester) }
    }
    return focusRequester(requester).onFocusChanged { targets.changed(id, it.isFocused) }
}

private val TvPivot = object : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        // Keep the frame still while moving across a fully visible row.
        val margin = (size * .04f).coerceAtMost(((containerSize - size) / 2f).coerceAtLeast(0f))
        if (offset >= margin && offset + size <= containerSize - margin) return 0f
        val anchor = (containerSize * .32f).coerceAtMost((containerSize - size - margin).coerceAtLeast(0f))
        return offset - anchor
    }
}

@Composable
internal fun TvPage(modifier: Modifier = Modifier, content: LazyListScope.() -> Unit) {
    CompositionLocalProvider(LocalBringIntoViewSpec provides TvPivot) {
        LazyColumn(modifier.fillMaxSize().focusGroup(),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            contentPadding = PaddingValues(start = 8.dp, top = 6.dp, end = 8.dp, bottom = 18.dp),
            content = content)
    }
}

@Composable
internal fun TvText(text: String, modifier: Modifier = Modifier, style: TextStyle = LocalRexTypography.current.body,
                    color: Color = LocalRexColors.current.text, lines: Int = Int.MAX_VALUE) {
    Text(text, modifier, color = color, style = style.tabular(), maxLines = lines, overflow = TextOverflow.Ellipsis)
}

@Composable
internal fun TvCaption(text: String, modifier: Modifier = Modifier, lines: Int = 2, color: Color = LocalRexColors.current.textMuted) =
    TvText(text, modifier, LocalRexTypography.current.caption, color, lines)

@Composable
internal fun TvTitle(text: String, page: Boolean = false) =
    TvText(text, style = if (page) LocalRexTypography.current.page else LocalRexTypography.current.section)

@Composable
internal fun Modifier.tvEdges(first: Boolean, last: Boolean = false): Modifier {
    val drawer = LocalTvDrawer.current
    return focusProperties {
        if (first) left = drawer ?: FocusRequester.Cancel
        if (last) right = FocusRequester.Cancel
    }
}

@Composable
internal fun TvTile(
    id: String, modifier: Modifier = Modifier, selected: Boolean = false, enabled: Boolean = true,
    focusedScale: Float = 1.06f, corner: Dp = 14.dp, onLongClick: (() -> Unit)? = null, onClick: () -> Unit,
    highlight: Boolean = false, flat: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = LocalRexColors.current
    val reduced = LocalRexReducedMotion.current
    var focused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(
        if (focused && !reduced) focusedScale else 1f,
        if (reduced) snap() else tween(160, easing = FastOutSlowInEasing), label = "TV focus",
    )
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(corner)
    val menu = if (onLongClick == null) Modifier else Modifier.onPreviewKeyEvent {
        val event = it.nativeKeyEvent
        if (event.keyCode != KeyEvent.KEYCODE_MENU) false else {
            if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) onLongClick()
            true
        }
    }
    val filled = focused && highlight
    val background = when {
        filled -> colors.accent
        selected || focused -> colors.accentSoft
        flat -> Color.Transparent
        else -> colors.surface
    }
    Box(modifier.tvTarget(id).testTag(TvTags.card(id)).onFocusChanged { focused = it.isFocused }
        .then(menu).zIndex(if (focused) 1f else 0f)
        .semantics { this.selected = selected }
        .graphicsLayer { scaleX = scale; scaleY = scale; alpha = if (enabled) 1f else .55f }
        .clip(shape).background(background)
        .combinedClickable(enabled = enabled, role = Role.Button, onClick = onClick, onLongClick = onLongClick)) {
        val foreground = if (filled) colors.copy(text = colors.onAccent, textMuted = colors.onAccent) else colors
        CompositionLocalProvider(LocalRexColors provides foreground) { content() }
        if (focused && !filled) {
            Box(Modifier.matchParentSize().border(3.dp, colors.accent, shape).padding(3.dp)
                .border(1.5.dp, colors.page, androidx.compose.foundation.shape.RoundedCornerShape(corner - 3.dp)))
        }
    }
}

@Composable
internal fun TvButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, id: String = text,
                      selected: Boolean = false, enabled: Boolean = true, longClick: (() -> Unit)? = null) {
    TvTile(id, modifier.heightIn(min = 44.dp), selected, enabled, 1.025f, 10.dp, longClick, onClick, highlight = true) {
        TvText(text, Modifier.align(Alignment.Center).padding(horizontal = 14.dp, vertical = 8.dp),
            LocalRexTypography.current.bodyStrong, lines = 2)
    }
}

@Composable
internal fun TvRail(count: Int, modifier: Modifier = Modifier, rows: Int = 1, height: Dp = Dp.Unspecified,
                    key: ((Int) -> Any)? = null, content: @Composable (Int, Modifier) -> Unit) {
    if (count == 0) return
    val rail = modifier.fillMaxWidth().focusGroup()
    val padding = PaddingValues(horizontal = 8.dp, vertical = 10.dp)
    if (rows == 1) {
        LazyRow(rail, contentPadding = padding, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            items(count, key) { index -> content(index, Modifier.tvEdges(index == 0, index == count - 1)) }
        }
    } else {
        LazyHorizontalGrid(GridCells.Fixed(rows), rail.height(height), contentPadding = padding,
            horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            items(count, key) { index ->
                content(index, Modifier.tvEdges(index < rows, index / rows == (count - 1) / rows))
            }
        }
    }
}

@Composable
internal fun TvArtwork(url: String?, modifier: Modifier, crop: ContentScale = ContentScale.Crop) {
    Box(modifier.background(LocalRexColors.current.group)) {
        normalizeExternalImageUri(url)?.let { AsyncImage(it, null, Modifier.matchParentSize(), contentScale = crop) }
    }
}

internal val FeedCard.focusId get() = "${item?.catalogId ?: script?.installId ?: personCatalog.orEmpty()}:$id"

@Composable
internal fun TvMediaCard(card: FeedCard, id: String, modifier: Modifier = Modifier, width: Dp = 132.dp,
                         height: Dp = 198.dp, wide: Boolean = false, person: Boolean = false,
                         progress: Boolean = false, feature: Boolean = false,
                         onLongClick: (() -> Unit)? = null, subtitle: String? = null, onClick: () -> Unit) {
    val item = card.item
    val collection = item?.isCollectionFolder == true
    val artworkHeight = if (collection) width * (9f / 16) else height
    val artwork = if (wide || collection) card.wideArtwork else card.poster
    val timeline = item?.userData?.playbackPositionTicks?.raw ?: 0L
    val duration = item?.runTimeTicks?.raw ?: 0L
    TvTile(id, modifier.width(width), focusedScale = if (feature) 1.03f else 1.06f,
        onLongClick = onLongClick, onClick = onClick) {
        Column(horizontalAlignment = if (person) Alignment.CenterHorizontally else Alignment.Start) {
            Box(Modifier.fillMaxWidth().height(artworkHeight), contentAlignment = Alignment.Center) {
                val art = if (person) Modifier.size(height).clip(CircleShape) else Modifier.matchParentSize()
                TvArtwork(artwork, art)
                if (person && card.poster == null) TvTitle(card.title.take(1))
                if (progress && duration > 0) {
                    if (timeline > 0) TvCaption(stringResource(R.string.tv_remaining,
                        formatPlaybackTime((duration - timeline).coerceAtLeast(0) / 10_000)),
                        Modifier.align(Alignment.BottomStart).padding(8.dp).rexOverlaySurface(1).padding(4.dp))
                    Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp)
                        .background(LocalRexColors.current.group)) {
                        Spacer(Modifier.fillMaxWidth((timeline.toDouble() / duration).toFloat().coerceIn(0f, 1f))
                            .fillMaxHeight().background(TvFocusBlue))
                    }
                }
            }
            Column(Modifier.padding(horizontal = 8.dp, vertical = 5.dp)) {
                TvText(card.title, style = LocalRexTypography.current.bodyStrong, lines = 1)
                val meta = subtitle ?: listOfNotNull(card.year, card.rating?.takeIf { it > 0 }?.let { "★ %.1f".format(it) },
                    card.episodeCardSubtitle() ?: card.script?.reason ?: card.localizedSubtitle()).joinToString(" · ")
                if (meta.isNotEmpty() || !collection) TvCaption(meta.ifEmpty { " " }, lines = 1)
                if (feature && !card.overview.isNullOrBlank()) TvText(card.overview.orEmpty(), lines = 2)
            }
        }
    }
}

@Composable
internal fun TvCardRail(cards: List<FeedCard>, id: String, wide: Boolean = false, person: Boolean = false,
                        subtitle: @Composable (FeedCard) -> String? = { null }, choose: (FeedCard) -> Unit) {
    TvRail(cards.size, key = { "${cards[it].focusId}:$it" }) { index, edge ->
        val card = cards[index]
        TvMediaCard(card, "$id:${card.focusId}:$index", edge,
            if (person) 128.dp else if (wide || card.item?.isCollectionFolder == true) 232.dp else 132.dp,
            if (person) 104.dp else if (wide) 131.dp else 198.dp,
            wide = wide, person = person, progress = wide && card.item?.userData != null,
            subtitle = subtitle(card)) { choose(card) }
    }
}

@Composable
internal fun TvNotice(message: String, action: String? = null, onAction: () -> Unit = {}, id: String = message) {
    if (action == null) TvCaption(message, Modifier.padding(8.dp))
    else TvTile(id, Modifier.fillMaxWidth().heightIn(min = 84.dp).tvEdges(true), focusedScale = 1.03f,
        onClick = onAction) {
        Column(Modifier.align(Alignment.CenterStart).padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TvText(message, lines = 2)
            TvCaption(action, color = TvFocusBlue)
        }
    }
}

@Composable
internal fun TvDialog(
    title: String,
    close: () -> Unit,
    closeEnabled: Boolean = true,
    status: String? = null,
    footer: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    val contentFocus = remember { FocusRequester() }
    val footerFocus = remember { FocusRequester() }
    var contentHasFocus by remember { mutableStateOf(false) }
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        CompositionLocalProvider(LocalTvDrawer provides null, LocalTvFocus provides null) {
            BoxWithConstraints(Modifier.padding(horizontal = TvHorizontalSafe, vertical = TvVerticalSafe)) {
                val limit = maxHeight
                Column(Modifier.widthIn(max = 680.dp).fillMaxWidth().heightIn(max = limit)
                    .rexOverlaySurface(3).padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    TvTitle(title)
                    Column(Modifier.weight(1f, fill = false).fillMaxWidth().focusRequester(contentFocus)
                        .onFocusChanged { contentHasFocus = it.hasFocus }
                        .focusGroup().verticalScroll(rememberScrollState()).padding(6.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp)) { content() }
                    status?.let { TvCaption(it) }
                    Row(Modifier.fillMaxWidth().focusRequester(footerFocus).focusGroup()
                        .padding(horizontal = 4.dp, vertical = 2.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End)) {
                        footer()
                        TvButton(stringResource(R.string.tv_close), close, id = "dialog-close", enabled = closeEnabled)
                    }
                }
            }
            LaunchedEffect(contentFocus, footerFocus) {
                withFrameNanos { }
                contentFocus.tryFocus()
                withFrameNanos { }
                if (!contentHasFocus) footerFocus.tryFocus()
            }
        }
    }
}

@Composable
internal fun TvInput(label: String, value: String, change: (String) -> Unit, modifier: Modifier = Modifier,
                     password: Boolean = false, ime: ImeAction = ImeAction.Done,
                     showLabel: Boolean = false, onDone: (() -> Unit)? = null) {
    var editing by remember { mutableStateOf(false) }
    val trigger = remember { FocusRequester() }
    val colors = LocalRexColors.current
    TvTile("input:$label", modifier.focusRequester(trigger).heightIn(min = 48.dp),
        focusedScale = 1.015f, corner = 10.dp, onClick = { editing = true }) {
        Column(Modifier.align(Alignment.CenterStart).padding(horizontal = 14.dp, vertical = 8.dp)) {
            if (showLabel && value.isNotEmpty()) TvCaption(label, lines = 1)
            val display = when {
                value.isEmpty() -> label
                password -> "•".repeat(value.length.coerceAtMost(16))
                else -> value
            }
            TvText(display, lines = 1, color = if (value.isEmpty()) colors.textMuted else colors.text)
        }
    }
    if (!editing) return
    // Keep the text editor outside the browsing focus tree. Cursor keys belong to
    // the IME only while this field is explicitly being edited.
    val editor = remember { FocusRequester() }
    fun finish(submit: Boolean) {
        editing = false
        trigger.tryFocus()
        if (submit) onDone?.invoke()
    }
    Dialog(onDismissRequest = { finish(false) }) {
        val keyboard = LocalSoftwareKeyboardController.current
        var focused by remember { mutableStateOf(false) }
        CompositionLocalProvider(LocalTvDrawer provides null, LocalTvFocus provides null) {
            Column(Modifier.fillMaxWidth().rexOverlaySurface(3).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TvTitle(label)
                BasicTextField(value, change, Modifier.fillMaxWidth().focusRequester(editor)
                    .onFocusChanged { focused = it.isFocused }
                    .onPreviewKeyEvent {
                        val event = it.nativeKeyEvent
                        if (tvRemote(event.keyCode) != TvRemote.OK) false else {
                            if (event.action == KeyEvent.ACTION_DOWN) keyboard?.show()
                            true
                        }
                    }
                    .background(colors.group, LocalRexShapes.current.control)
                    .border(if (focused) 3.dp else 1.dp, if (focused) colors.accent else colors.line, LocalRexShapes.current.control)
                    .padding(14.dp),
                    singleLine = true, textStyle = LocalRexTypography.current.body.tabular().copy(color = colors.text),
                    cursorBrush = SolidColor(colors.accent),
                    visualTransformation = if (password) PasswordVisualTransformation() else VisualTransformation.None,
                    keyboardOptions = KeyboardOptions(keyboardType = if (password) KeyboardType.Password else KeyboardType.Text,
                        imeAction = ime),
                    keyboardActions = KeyboardActions(onDone = { finish(true) }, onSearch = { finish(true) }))
                TvButton(stringResource(if (ime == ImeAction.Search) R.string.tv_search else R.string.tv_done),
                    { finish(true) }, Modifier.align(Alignment.End))
            }
        }
        LaunchedEffect(editor) {
            withFrameNanos { }
            editor.tryFocus()
            keyboard?.show()
        }
    }
}

internal suspend fun <T> tvRequest(block: suspend () -> T): UiState<T> = try {
    UiState(data = block())
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    UiState(error = e as? com.rex.android.core.nativebridge.RexAppError
        ?: com.rex.android.core.nativebridge.RexAppError("tv.request", e.localizedMessage.orEmpty()))
}
