package com.rex.android.feature.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.player.formatPlaybackTime
import com.rex.android.feature.shared.*
import com.rex.android.feature.shared.R as SharedR
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

internal object MobileTags {
    const val editor = "home_editor_bar"
    const val stylePicker = "style_picker_sheet"
    const val drawer = "player_drawer"
    const val dualBitmap = "player_dual_bitmap_warning"
    const val engineSwitch = "player_engine_switch_btn"
    fun board(style: BoardWidgetStyle, id: String): String =
        "board_section_${rexUiJson.encodeToJsonElement(style).let { (it as JsonPrimitive).content }}_$id"
}

internal val BoardWidgetStyle.label get() = when (this) {
    BoardWidgetStyle.BANNER -> R.string.layout_banner
    BoardWidgetStyle.STACK -> R.string.layout_stack
    BoardWidgetStyle.STACK_EDITORIAL -> R.string.layout_stack_editorial
    BoardWidgetStyle.POSTER_COLLAGE -> R.string.layout_poster_collage
    BoardWidgetStyle.COVER -> R.string.layout_cover
    BoardWidgetStyle.LIST -> R.string.layout_list
    BoardWidgetStyle.LIST_COMPACT -> R.string.layout_list_compact
    BoardWidgetStyle.POSTER_WALL -> R.string.layout_poster_wall
    BoardWidgetStyle.BACKDROP_FEATURE -> R.string.layout_backdrop_feature
    BoardWidgetStyle.FULL_WIDTH_BACKDROP -> R.string.layout_full_width_backdrop
    BoardWidgetStyle.FULL_WIDTH_POSTER -> R.string.layout_full_width_poster
    BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS -> R.string.layout_full_width_watch_progress
    BoardWidgetStyle.PERSON_RAIL -> R.string.layout_person_rail
}

internal data class BoardGeometry(val cardDp: Float, val aspect: Float, val columns: Int = 1, val rows: Int = 1)

internal fun boardGeometry(style: BoardWidgetStyle, band: WindowBand, width: Float, variant: String?): BoardGeometry {
    val compact = band == WindowBand.COMPACT
    val index = band.ordinal
    fun sized(a: Int, b: Int, c: Int) = listOf(a, b, c)[index].toFloat()
    return when (style) {
        BoardWidgetStyle.BANNER -> BoardGeometry(width, listOf(16f / 9, 2.2f, 2.8f)[index])
        BoardWidgetStyle.STACK -> BoardGeometry(sized(208, 220, 240), 1.4f,
            when (variant) { "4x4" -> if (compact) 3 else 4; "3x2" -> 3; else -> 2 },
            when (variant) { "4x4" -> if (compact) 3 else 4; "2x1" -> 1; else -> 2 })
        BoardWidgetStyle.STACK_EDITORIAL -> BoardGeometry(if (compact) width * .88f else maxOf(360f, width * .48f), if (compact) 1.6f else 2f, 2, 2)
        BoardWidgetStyle.POSTER_COLLAGE -> BoardGeometry(width, 2f / 3, if (compact) 3 else 4, if (compact) 3 else if (variant == "4x2") 2 else 4)
        BoardWidgetStyle.COVER -> if (variant == "wide") BoardGeometry(if (compact) width * .76f else sized(0, 264, 280), 16f / 9)
            else BoardGeometry(sized(136, 156, 168), 2f / 3)
        BoardWidgetStyle.LIST -> BoardGeometry(if (compact) width * .84f else width / (index + 1) - 12,
            1f, index + 1, if (variant == "4x4" && !compact) 4 else 3)
        BoardWidgetStyle.LIST_COMPACT -> BoardGeometry(width, 1f, if (compact || variant != "2col") 1 else 2)
        BoardWidgetStyle.POSTER_WALL -> BoardGeometry(sized(116, 132, 142), 2f / 3, rows = 2)
        BoardWidgetStyle.BACKDROP_FEATURE -> BoardGeometry(minOf(width * listOf(.84f, .66f, .62f)[index], sized(360, 480, 560)), 16f / 9)
        BoardWidgetStyle.FULL_WIDTH_BACKDROP -> BoardGeometry(maxOf(width * listOf(.78f, .44f, .31f)[index], if (index == 2) 260f else 0f), 16f / 9)
        BoardWidgetStyle.FULL_WIDTH_POSTER -> BoardGeometry(if (variant == "large") sized(136, 156, 172) else sized(118, 136, 148), 2f / 3)
        BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS -> BoardGeometry(sized(220, 232, 240), 16f / 9)
        BoardWidgetStyle.PERSON_RAIL -> BoardGeometry(sized(84, 96, 104), 1f)
    }
}

@Composable
internal fun HomeScreen(environment: ViewingEnvironment?, catalogs: List<CatalogView>) {
    val workspace = LocalWorkspace.current
    val vm = workspace.board
    val state by vm.state.collectAsState()
    val feeds by vm.feeds.collectAsState()
    val settings by workspace.settings.state.collectAsState()
    val draft by vm.draft.collectAsState()
    val saving by vm.saving.collectAsState()
    val locale = LocalLocale.current
    val boards = state.data?.takeIf { it.environmentId == environment?.id }?.boards.orEmpty()
    val board = boards.firstOrNull { it.id == workspace.boardOverride }
        ?: boards.firstOrNull { it.id == environment?.activeBoardId } ?: boards.firstOrNull()
    val catalogPreference = settings.data?.settings?.firstOrNull { it.key == "library.defaultCatalogId" }?.value
    val boardCatalogs = catalogs.boardCatalogs((catalogPreference as? JsonPrimitive)?.contentOrNull)
    var menu by remember { mutableStateOf(false) }
    var create by remember { mutableStateOf(false) }
    var subscribe by remember { mutableStateOf(false) }
    var add by remember { mutableStateOf(false) }
    var discard by remember { mutableStateOf(false) }
    var styleOf by remember { mutableStateOf<String?>(null) }
    val import = ImportDocument(arrayOf("application/json", "text/plain"), 1_048_576) { _, text ->
        environment?.let { vm.import(it.id, text) }
    }
    val export = ExportDocument { board?.let { vm.export(it) } ?: error("Board missing") }

    LaunchedEffect(board?.id, board?.rev, catalogs, boardCatalogs, locale) {
        board?.let { vm.selectBoard(it, boardCatalogs, locale) }
    }
    BackHandler(draft != null) { if (draft?.changed == true) discard = true else vm.discard() }

    val spacing = LocalRexSpacing.current
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = spacing.pageHorizontal, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(spacing.sectionGap)) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val homeTitle = stringResource(R.string.home)
                    board?.name?.takeUnless { it.equals(homeTitle, ignoreCase = true) }?.let { ScreenTitle(it) }
                    Spacer(Modifier.weight(1f))
                    if (board != null && !board.locked && draft == null) TextButton(onClick = { vm.begin(board) }) {
                        Text(stringResource(R.string.home_editor))
                    }
                    if (environment != null && draft == null) Box {
                        GlyphButton("⋯", stringResource(R.string.more)) { menu = true }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            boards.forEach { candidate ->
                                DropdownMenuItem(text = { Text(candidate.name) }, onClick = {
                                    workspace.boardOverride = candidate.id
                                    workspace.session.activateBoard(environment, candidate.id)
                                    menu = false
                                })
                            }
                            HorizontalDivider()
                            DropdownMenuItem(text = { Text(stringResource(R.string.new_board)) }, onClick = { menu = false; create = true })
                            DropdownMenuItem(text = { Text(stringResource(R.string.import_file)) }, onClick = { menu = false; import() })
                            DropdownMenuItem(text = { Text(stringResource(R.string.subscribe_url)) }, onClick = { menu = false; subscribe = true })
                            if (board != null) {
                                val position = boards.indexOf(board)
                                DropdownMenuItem(text = { Text(stringResource(R.string.up)) }, enabled = position > 0,
                                    onClick = {
                                        val order = boards.map { it.id }.toMutableList()
                                        order.add(position - 1, order.removeAt(position))
                                        vm.reorder(environment.id, order)
                                        menu = false
                                    })
                                DropdownMenuItem(text = { Text(stringResource(R.string.down)) }, enabled = position < boards.lastIndex,
                                    onClick = {
                                        val order = boards.map { it.id }.toMutableList()
                                        order.add(position + 1, order.removeAt(position))
                                        vm.reorder(environment.id, order)
                                        menu = false
                                    })
                                DropdownMenuItem(text = { Text(stringResource(R.string.export_file)) },
                                    onClick = { menu = false; export("rex-board.json") })
                                DropdownMenuItem(text = { Text(stringResource(R.string.duplicate)) },
                                    onClick = { menu = false; vm.duplicate(board) })
                                if (board.sourceUrl != null) {
                                    DropdownMenuItem(text = { Text(stringResource(R.string.sync)) }, onClick = { menu = false; vm.sync(board) })
                                    DropdownMenuItem(text = { Text(stringResource(R.string.detach)) }, onClick = { menu = false; vm.detach(board) })
                                }
                            }
                        }
                    }
                }
                LoadFeedback(state) { environment?.let { vm.refresh(it.id) } }
                if (draft != null) HomeEditorBar(saving, { add = true }, { if (draft?.changed == true) discard = true else vm.discard() }, vm::commit)
                if (catalogs.isEmpty() && !state.loading) {
                    InlineNotice(stringResource(R.string.no_catalog), modifier = Modifier.clickable {
                        workspace.landing(Destination.LIBRARY)
                    })
                    Surface(
                        Modifier.fillMaxWidth(),
                        shape = LocalRexShapes.current.card,
                        color = LocalRexColors.current.surface,
                        border = BorderStroke(1.dp, LocalRexColors.current.line),
                    ) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(stringResource(SharedR.string.port_notice_title), style = LocalRexTypography.current.bodyStrong)
                            Secondary(stringResource(SharedR.string.port_notice_body))
                        }
                    }
                }
                board?.lastSyncError?.let { InlineNotice(it, { vm.sync(board) }) }
            }
        }
        val sections = draft?.sections ?: board?.sections.orEmpty().filter { it.visible }
        items(sections, key = { it.sectionId }) { section ->
            val feed = feeds[section.sectionId] ?: UiState(loading = draft == null)
            if (draft != null || section.style != BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS ||
                feed.data?.cards?.isEmpty() != true || feed.error != null) {
                Column(Modifier.fillMaxWidth().testTag(MobileTags.board(section.style, section.sectionId)),
                    verticalArrangement = Arrangement.spacedBy(spacing.sectionHeaderGap)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            SectionTitle(sectionDisplayTitle(section))
                            section.subtitle?.let { Secondary(it) }
                        }
                        val cards = feed.data?.cards.orEmpty()
                        if (cards.isNotEmpty() && draft == null) TextButton(onClick = {
                            workspace.navigate(MobileRoute.Section(section.title, cards))
                        }) { Text(stringResource(R.string.show_all)) }
                    }
                    if (draft != null) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        if (!saving) {
                            Box(Modifier.size(36.dp, 48.dp).pointerInput(section.sectionId) {
                                val step = 56.dp.toPx()
                                var offset = 0f
                                detectDragGesturesAfterLongPress(onDragStart = { offset = 0f }) { change, delta ->
                                    change.consume()
                                    offset += delta.y
                                    if (kotlin.math.abs(offset) >= step) {
                                        val direction = if (offset > 0f) 1 else -1
                                        vm.edit { it.move(section.sectionId, direction) }
                                        offset -= direction * step
                                    }
                                }
                            }, contentAlignment = Alignment.Center) { Secondary("⠿") }
                        }
                        GlyphButton("↑", stringResource(R.string.up), !saving) { vm.edit { it.move(section.sectionId, -1) } }
                        GlyphButton("↓", stringResource(R.string.down), !saving) { vm.edit { it.move(section.sectionId, 1) } }
                        GlyphButton(if (section.visible) "◉" else "○", stringResource(if (section.visible) R.string.hide else R.string.show), !saving) {
                            vm.edit { it.change(section.sectionId) { it.copy(visible = !it.visible) } }
                        }
                        GlyphButton("▦", stringResource(R.string.style), !saving) { styleOf = section.sectionId }
                        GlyphButton("⧉", stringResource(R.string.duplicate), !saving) { vm.edit { it.duplicate(section.sectionId) } }
                        GlyphButton("×", stringResource(R.string.remove), !saving) { vm.edit { it.remove(section.sectionId) } }
                    }
                    if (feed.error != null && board != null) InlineNotice(feed.error!!.message,
                        { vm.retry(section, board, boardCatalogs, locale) }, Modifier.heightIn(min = 112.dp))
                    if (feed.loading) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (feed.data?.fromCache == true) InlineNotice(stringResource(R.string.offline), {
                        if (board != null) vm.retry(section, board, boardCatalogs, locale)
                    })
                    val cards = feed.data?.cards.orEmpty()
                    if (cards.isNotEmpty()) BoardWidget(section, cards, workspace::open, {
                        workspace.navigate(MobileRoute.Section(section.title, cards))
                    }, onHideResume = { if (board != null) vm.retry(section, board, boardCatalogs, locale) })
                    else if (draft != null) BoardWidget(section, previewCards(), {}, {})
                    else if (!feed.loading && feed.error == null) Secondary(stringResource(R.string.section_empty))
                }
            }
        }
    }
    if (environment != null && create) DialogText(stringResource(R.string.new_board), stringResource(R.string.name),
        onDismiss = { create = false }) { vm.create(environment.id, it) }
    if (environment != null && subscribe) DialogText(stringResource(R.string.subscribe_url), stringResource(R.string.url),
        onDismiss = { subscribe = false }) { vm.subscribe(environment.id, it) }
    if (add) AddSectionDialog(catalogs, { add = false }) { section -> vm.edit { it.add(section) } }
    if (discard) AlertDialog(onDismissRequest = { discard = false }, text = { Text(stringResource(R.string.discard_question)) },
        confirmButton = { TextButton(onClick = { discard = false; vm.discard() }) { Text(stringResource(R.string.discard)) } },
        dismissButton = { TextButton(onClick = { discard = false }) { Text(stringResource(R.string.cancel)) } })
    val section = draft?.sections?.firstOrNull { it.sectionId == styleOf }
    if (section != null) StylePickerBottomSheet(section, feeds[section.sectionId]?.data?.cards.orEmpty(), { styleOf = null }) { style, variant ->
        vm.edit { it.change(section.sectionId) { it.copy(style = style, variant = variant) } }
    }
}

@Composable
private fun HomeEditorBar(saving: Boolean, add: () -> Unit, cancel: () -> Unit, save: () -> Unit) {
    Row(Modifier.fillMaxWidth().testTag(MobileTags.editor), horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        TextButton(onClick = add, enabled = !saving) { Text(stringResource(R.string.add_section)) }
        Spacer(Modifier.weight(1f))
        TextButton(onClick = cancel, enabled = !saving) { Text(stringResource(R.string.cancel)) }
        Button(onClick = save, enabled = !saving) { Text(stringResource(R.string.save)) }
    }
}

private enum class BoardPreset(val title: Int) {
    RESUME(R.string.resume), NEXT_UP(R.string.next_up), LATEST(R.string.latest), ITEMS(R.string.all_items),
    WATCHLIST(R.string.watchlist), FAVORITES(R.string.favorites)
}

@Composable
private fun AddSectionDialog(catalogs: List<CatalogView>, close: () -> Unit, add: (BoardSection) -> Unit) {
    var name by remember { mutableStateOf("") }
    var preset by remember { mutableStateOf(BoardPreset.LATEST) }
    var catalog by remember { mutableStateOf(catalogs.firstOrNull()?.id) }
    var layout by remember { mutableStateOf(BoardWidgetStyle.FULL_WIDTH_POSTER) }
    AlertDialog(onDismissRequest = close, title = { Text(stringResource(R.string.add_section)) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.name)) }, singleLine = true)
            ChoiceField(stringResource(R.string.source), catalogs.map { it.id to it.name }, catalog) { catalog = it }
            ChoiceField(stringResource(R.string.source), BoardPreset.entries.map { it to stringResource(it.title) }, preset) { preset = it }
            ChoiceField(stringResource(R.string.style), BoardWidgetStyle.entries.map { it to stringResource(it.label) }, layout) { layout = it }
        }
    }, confirmButton = {
        val title = stringResource(preset.title)
        TextButton(onClick = {
            val source = buildJsonObject {
                put("kind", "drivemby_" + preset.name.lowercase()); catalog?.let { put("catalogId", it) }
            }
            add(BoardSection(UUID.randomUUID().toString(), name.trim().ifBlank { title }, style = layout, source = source))
            close()
        }) { Text(stringResource(R.string.add)) }
    }, dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.cancel)) } })
}

@Composable
internal fun <T> ChoiceField(label: String, options: List<Pair<T, String>>, selected: T?, pick: (T) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { menu = true }, enabled = options.isNotEmpty()) {
            Text(options.firstOrNull { it.first == selected }?.second ?: label)
        }
        DropdownMenu(menu, { menu = false }) {
            options.forEach { (value, text) -> DropdownMenuItem(text = { Text(text) }, onClick = { pick(value); menu = false }) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun StylePickerBottomSheet(section: BoardSection, cards: List<FeedCard>, close: () -> Unit,
                                   update: (BoardWidgetStyle, String?) -> Unit) {
    var style by remember { mutableStateOf(section.style) }
    var variant by remember { mutableStateOf(section.variant) }
    ModalBottomSheet(onDismissRequest = close) {
        Column(Modifier.fillMaxWidth().heightIn(max = 640.dp).verticalScroll(rememberScrollState())
            .padding(16.dp).testTag(MobileTags.stylePicker), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            SectionTitle(stringResource(R.string.style))
            ChoiceField(stringResource(R.string.style), BoardWidgetStyle.entries.map { it to stringResource(it.label) }, style) {
                style = it
                variant = null
            }
            val variants = when (style) {
                BoardWidgetStyle.BANNER -> listOf("single", "carousel")
                BoardWidgetStyle.STACK -> listOf("2x1", "2x2", "3x2", "4x4")
                BoardWidgetStyle.POSTER_COLLAGE -> listOf("4x4", "4x2")
                BoardWidgetStyle.COVER -> listOf("portrait", "wide")
                BoardWidgetStyle.LIST_COMPACT -> listOf("1col", "2col")
                BoardWidgetStyle.FULL_WIDTH_POSTER -> listOf("standard", "large")
                else -> emptyList()
            }
            if (variants.isNotEmpty()) ChoiceField(stringResource(R.string.layout_variant), variants.map { it to it }, variant) { variant = it }
            BoardWidget(section.copy(style = style, variant = variant), cards.ifEmpty { previewCards() }, {}, {}, preview = true)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = close) { Text(stringResource(R.string.cancel)) }
                Button(onClick = { update(style, variant); close() }) { Text(stringResource(R.string.apply)) }
            }
        }
    }
}

@Composable
private fun sectionDisplayTitle(section: BoardSection): String = when (section.sectionId to section.title) {
    "sec-resume" to "继续观看" -> stringResource(R.string.resume)
    "sec-latest" to "最近添加" -> stringResource(R.string.latest)
    "sec-library" to "电影与剧集" -> stringResource(R.string.all_items)
    else -> section.title
}

@Composable
private fun previewCards(): List<FeedCard> {
    val title = stringResource(R.string.featured)
    return List(6) { FeedCard("$title ${it + 1}", subtitle = "2026") }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun BoardWidget(section: BoardSection, cards: List<FeedCard>, onCard: (FeedCard) -> Unit,
                         openCollection: () -> Unit, onHideResume: () -> Unit = {}, preview: Boolean = false) {
    if (cards.isEmpty()) return
    val band = LocalBand.current
    val gap = LocalRexSpacing.current.cardGap
    val style = section.style
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val spec = boardGeometry(style, band, maxWidth.value, section.variant)
        val width = spec.cardDp.dp
        when (style) {
            BoardWidgetStyle.BANNER -> BannerWidget(cards, section.variant != "single", spec.aspect, onCard, preview)
            BoardWidgetStyle.STACK -> {
                val groups = cards.chunked(spec.columns * spec.rows)
                LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                    items(groups) { group ->
                        Surface(Modifier.width(width).clickable(onClick = openCollection), shape = LocalRexShapes.current.card,
                            border = androidx.compose.foundation.BorderStroke(1.dp, LocalRexColors.current.line)) {
                            Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                group.chunked(spec.columns).forEach { row -> Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                    row.forEach { tile -> CoverImage(tile.poster, Modifier.weight(1f).aspectRatio(2f / 3)
                                        .clip(LocalRexShapes.current.control)) }
                                    repeat(spec.columns - row.size) { Spacer(Modifier.weight(1f)) }
                                } }
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(section.title, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Secondary(cards.size.toString())
                                }
                            }
                        }
                    }
                }
            }
            BoardWidgetStyle.STACK_EDITORIAL -> LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                items(cards.chunked(3)) { group ->
                    Row(Modifier.width(width).aspectRatio(spec.aspect).heightIn(min = if (band == WindowBand.COMPACT) 0.dp else 196.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PictureLabel(group.first(), Modifier.weight(if (band == WindowBand.COMPACT) 1.2f else 1.35f).fillMaxHeight(), onCard)
                        if (group.size > 1) Column(Modifier.weight(1f).fillMaxHeight(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            group.drop(1).forEach { PictureLabel(it, Modifier.weight(1f).fillMaxWidth(), onCard) }
                        }
                    }
                }
            }
            BoardWidgetStyle.POSTER_COLLAGE -> Column(verticalArrangement = Arrangement.spacedBy((8 + band.ordinal * 2).dp)) {
                cards.take(spec.columns * spec.rows).chunked(spec.columns).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy((8 + band.ordinal * 2).dp)) {
                        row.forEach { PictureLabel(it, Modifier.weight(1f).aspectRatio(2f / 3), onCard, poster = true) }
                        repeat(spec.columns - row.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
            BoardWidgetStyle.LIST -> LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                items(cards.withIndex().toList().chunked(spec.rows)) { group ->
                    Column(Modifier.width(width)) { group.forEach { RankRow(it.value, it.index, false, onCard) } }
                }
            }
            BoardWidgetStyle.LIST_COMPACT -> Surface(Modifier.fillMaxWidth(), color = LocalRexColors.current.surface,
                shape = LocalRexShapes.current.card) {
                Row(Modifier.padding(horizontal = 6.dp), horizontalArrangement = Arrangement.spacedBy(gap)) {
                    val columns = if (spec.columns == 2) cards.withIndex().toList().chunked((cards.size + 1) / 2)
                        else listOf(cards.withIndex().toList())
                    columns.forEach { column -> Column(Modifier.weight(1f)) {
                        column.forEachIndexed { index, item ->
                            RankRow(item.value, item.index, true, onCard)
                            if (index < column.lastIndex) HorizontalDivider(color = LocalRexColors.current.line)
                        }
                    } }
                }
            }
            BoardWidgetStyle.POSTER_WALL -> {
                val typography = LocalRexTypography.current
                val labels = with(LocalDensity.current) {
                    typography.bodyStrong.lineHeight.toDp() + typography.caption.lineHeight.toDp() + 12.dp
                }
                LazyHorizontalGrid(rows = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxWidth().height((width * 1.5f + labels) * 2 + gap),
                    verticalArrangement = Arrangement.spacedBy(gap), horizontalArrangement = Arrangement.spacedBy(gap)) {
                    items(cards) { PosterTile(it, Modifier.width(width)) { onCard(it) } }
                }
            }
            BoardWidgetStyle.PERSON_RAIL -> LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                items(cards) { PersonTile(it, width) { onCard(it) } }
            }
            BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS -> LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                items(cards) { ProgressTile(it, width, { onCard(it) }, onHideResume, preview) }
            }
            BoardWidgetStyle.FULL_WIDTH_POSTER -> LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                items(cards) { PosterTile(it, Modifier.width(width)) { onCard(it) } }
            }
            BoardWidgetStyle.COVER, BoardWidgetStyle.BACKDROP_FEATURE, BoardWidgetStyle.FULL_WIDTH_BACKDROP ->
                LazyRow(horizontalArrangement = Arrangement.spacedBy(gap)) {
                    items(cards) { card -> Column(Modifier.width(width).clip(LocalRexShapes.current.card).clickable { onCard(card) }) {
                        val portrait = spec.aspect < 1
                        CoverImage(if (portrait) card.poster else card.wideArtwork,
                            Modifier.fillMaxWidth().aspectRatio(spec.aspect).clip(LocalRexShapes.current.card))
                        Text(card.title, Modifier.padding(top = 8.dp), maxLines = 2, overflow = TextOverflow.Ellipsis,
                            style = LocalRexTypography.current.bodyStrong)
                        Secondary(card.meta(), maxLines = 1)
                        if (style == BoardWidgetStyle.BACKDROP_FEATURE) card.overview?.let {
                            Secondary(it, maxLines = if (band == WindowBand.COMPACT) 1 else 2)
                        }
                    } }
                }
        }
    }
}

@Composable
private fun BannerWidget(cards: List<FeedCard>, carousel: Boolean, aspect: Float, open: (FeedCard) -> Unit, preview: Boolean) {
    val band = LocalBand.current
    val pages = cards.take(if (carousel) 6 else 1)
    val pager = rememberPagerState { pages.size }
    val pressed by pager.interactionSource.collectIsPressedAsState()
    val reduced = LocalRexReducedMotion.current
    LaunchedEffect(pager, reduced, pressed, preview, pager.isScrollInProgress, pages.size) {
        if (reduced || pressed || pager.isScrollInProgress || preview || pages.size < 2) return@LaunchedEffect
        while (true) {
            delay(6500)
            pager.animateScrollToPage((pager.currentPage + 1) % pages.size)
        }
    }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val height = (maxWidth / aspect).coerceIn(when (band) {
            WindowBand.COMPACT -> 186.dp; WindowBand.MEDIUM -> 240.dp; WindowBand.EXPANDED -> 280.dp
        }, when (band) { WindowBand.COMPACT -> 240.dp; WindowBand.MEDIUM -> 300.dp; WindowBand.EXPANDED -> 380.dp })
        HorizontalPager(state = pager, modifier = Modifier.fillMaxWidth().height(height).clip(LocalRexShapes.current.card)) { page ->
            val card = pages[page]
            Box(Modifier.fillMaxSize()) {
                CoverImage(card.wideArtwork, Modifier.matchParentSize())
                Box(Modifier.matchParentSize().background(Brush.horizontalGradient(listOf(Color(0xF0101520), Color(0x64101520)))))
                Column(Modifier.align(Alignment.BottomStart).fillMaxWidth(if (band == WindowBand.COMPACT) 1f else .65f)
                    .padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(card.title, color = Color.White, style = LocalRexTypography.current.section, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(card.meta(), color = Color.White, style = LocalRexTypography.current.caption)
                    if (band != WindowBand.COMPACT) card.overview?.let {
                        Text(it, color = Color.White, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    Button(onClick = { open(card) }) { Text(stringResource(R.string.details)) }
                }
            }
        }
        if (pages.size > 1) Row(Modifier.align(Alignment.BottomEnd).padding(16.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            pages.indices.forEach { index ->
                Box(Modifier.size(6.dp).clip(CircleShape).background(Color.White.copy(alpha = if (index == pager.currentPage) 1f else .45f)))
            }
        }
    }
}

@Composable
private fun PictureLabel(card: FeedCard, modifier: Modifier, click: (FeedCard) -> Unit, poster: Boolean = false) {
    Box(modifier.clip(LocalRexShapes.current.card).clickable { click(card) }) {
        CoverImage(if (poster) card.poster else card.wideArtwork, Modifier.matchParentSize())
        Text(card.title, Modifier.align(Alignment.BottomStart).fillMaxWidth()
            .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xE8000000))))
            .padding(start = 8.dp, top = 18.dp, bottom = 8.dp, end = 8.dp),
            color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis, style = LocalRexTypography.current.bodyStrong)
    }
}

@Composable
private fun RankRow(card: FeedCard, index: Int, compact: Boolean, click: (FeedCard) -> Unit) {
    Row(Modifier.fillMaxWidth().height(if (compact) 56.dp else 72.dp).clickable { click(card) }.padding(horizontal = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text((index + 1).toString(), Modifier.width(26.dp), style = LocalRexTypography.current.caption.tabular(),
            color = if (index < 3) LocalRexColors.current.accent else LocalRexColors.current.textMuted)
        if (!compact) CoverImage(card.poster, Modifier.size(44.dp, 66.dp).clip(LocalRexShapes.current.control))
        Column(Modifier.weight(1f)) {
            Text(card.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = LocalRexTypography.current.bodyStrong)
            if (!compact) Secondary(card.meta(), maxLines = 1)
        }
        if (compact) {
            if (LocalBand.current != WindowBand.COMPACT) card.year?.let { Secondary(it) }
            card.rating?.takeIf { it > 0 }?.let { Secondary("★ $it") }
        }
    }
}

@Composable
internal fun PersonTile(card: FeedCard, width: Dp, onClick: () -> Unit) {
    val avatar = listOf(72.dp, 80.dp, 88.dp)[LocalBand.current.ordinal]
    Column(Modifier.width(width).clip(LocalRexShapes.current.card).clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (card.poster != null) CoverImage(card.poster, Modifier.size(avatar).clip(CircleShape))
        else Box(Modifier.size(avatar).clip(CircleShape).background(LocalRexColors.current.accentSoft), contentAlignment = Alignment.Center) {
            Text(card.title.firstOrNull()?.uppercase() ?: "?", style = LocalRexTypography.current.page,
                color = LocalRexColors.current.accent)
        }
        Text(card.title, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
        card.localizedSubtitle()?.takeIf { it.isNotBlank() }?.let { Secondary(it, maxLines = 1) }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ProgressTile(card: FeedCard, width: Dp, open: () -> Unit, refresh: () -> Unit, preview: Boolean) {
    val item = card.item
    val play = LocalPlay.current
    val core = LocalWorkspace.current.core
    val snackbar = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val hidden = stringResource(R.string.hidden_resume)
    val undo = stringResource(R.string.undo)
    val failed = stringResource(R.string.request_failed)
    var menu by remember { mutableStateOf(false) }
    val position = item?.userData?.playbackPositionTicks?.raw ?: 0L
    val duration = item?.runTimeTicks?.raw ?: 0L
    val fraction = if (duration > 0) (position.toDouble() / duration).toFloat().coerceIn(0f, 1f) else 0f
    val playNow = { if (!preview && item != null) play.catalog(item, null, false, emptyList()) else open() }
    Column(Modifier.width(width)) {
        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9).clip(LocalRexShapes.current.card)
            .combinedClickable(onClick = playNow, onLongClick = { if (!preview && item != null) menu = true })) {
            CoverImage(card.wideArtwork, Modifier.matchParentSize())
            Surface(Modifier.align(Alignment.Center).size(40.dp), shape = CircleShape, color = LocalRexColors.current.mediaScrim) {
                Box(contentAlignment = Alignment.Center) { Icon(RexIcons.Play, null, tint = Color.White) }
            }
            if (!preview && item != null) Box(Modifier.align(Alignment.TopEnd)) {
                GlyphButton("⋯", stringResource(R.string.more)) { menu = true }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.hide_resume)) }, onClick = {
                        menu = false
                        scope.launch {
                            try {
                                core.hideResume(item, true); refresh()
                                if (snackbar.showSnackbar(hidden, undo, duration = SnackbarDuration.Short) == SnackbarResult.ActionPerformed) {
                                    core.hideResume(item, false); refresh()
                                }
                            } catch (error: CancellationException) { throw error }
                            catch (_: Exception) { snackbar.showSnackbar(failed) }
                        }
                    })
                }
            }
            if (duration > position) Text(stringResource(R.string.remaining, formatPlaybackTime((duration - position) / 10_000)),
                Modifier.align(Alignment.BottomStart).padding(8.dp).background(LocalRexColors.current.mediaScrim).padding(4.dp),
                color = Color.White, style = LocalRexTypography.current.caption.tabular())
            LinearProgressIndicator(progress = { fraction }, modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(4.dp))
        }
        Text(card.title, Modifier.fillMaxWidth().clickable(onClick = open).padding(top = 6.dp), maxLines = 1,
            overflow = TextOverflow.Ellipsis, style = LocalRexTypography.current.bodyStrong)
        card.episodeCardSubtitle()?.let { Secondary(it, maxLines = 1) }
    }
}

@Composable
internal fun SectionScreen(title: String, cards: List<FeedCard>) {
    val workspace = LocalWorkspace.current
    val columns = listOf(2, 3, 4)[LocalBand.current.ordinal]
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { ScreenTitle(title) }
        items(cards.chunked(columns)) { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                row.forEach { card -> PosterTile(card, Modifier.weight(1f)) { workspace.open(card) } }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}
