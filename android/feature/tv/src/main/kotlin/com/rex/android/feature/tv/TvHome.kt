@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.content.Intent
import android.view.KeyEvent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.feature.shared.*
import com.rex.android.feature.shared.R as SharedR
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

internal data class TvHomeFeedKey(val id: String, val revision: Long, val catalogs: BoardCatalogs, val locale: String)

@Composable
internal fun TvHome(environment: ViewingEnvironment?, catalogs: List<CatalogView>, sessionError: String?) {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.board
    val state by vm.state.collectAsState()
    val feeds by vm.feeds.collectAsState()
    val draft by vm.draft.collectAsState()
    val saving by vm.saving.collectAsState()
    val locale = LocalTvLocale.current
    val boards = state.data?.takeIf { it.environmentId == environment?.id }?.boards.orEmpty()
    val board = boards.firstOrNull { it.id == environment?.activeBoardId } ?: boards.firstOrNull()
    val preferences by workspace.settings.state.collectAsState()
    val preferred = preferences.data?.settings?.firstOrNull { it.key == "library.defaultCatalogId" }?.value
        ?.let { (it as? kotlinx.serialization.json.JsonPrimitive)?.content }
    val boardCatalogs = catalogs.boardCatalogs(preferred)
    var choosing by workspace::showBoardOptions
    var detaching by remember { mutableStateOf(false) }
    val documents = rememberTvBoardDocuments(environment?.id, board)
    val feedKey = board?.let { TvHomeFeedKey(it.id, it.rev, boardCatalogs, locale) }
    LaunchedEffect(feedKey) {
        if (board == null) return@LaunchedEffect
        if (workspace.homeFeedKey != feedKey) {
            workspace.homeFeedKey = feedKey
            vm.selectBoard(board, boardCatalogs, locale)
        } else {
            // Preserve the lazy viewport and its focused card on return from a film.
            board.sections.filter { it.visible && it.style.tvLayout == TvBoardLayout.PROGRESS }
                .forEach { vm.retry(it, board, boardCatalogs, locale) }
        }
    }
    val sections = board?.sections.orEmpty().filter { it.visible }
    val populated = sections.filter { !feeds[it.sectionId]?.data?.cards.isNullOrEmpty() }
    val waiting = state.loading || environment == null || state.data == null || sections.any {
        val feed = feeds[it.sectionId]
        feed == null || feed.loading && feed.data == null
    }
    val problem = sessionError ?: state.error?.message
    val first = populated.firstOrNull()
    key(board?.id) {
        TvPage {
            if (board != null) {
                items(populated, key = { it.sectionId }) { section ->
                    val feed = feeds.getValue(section.sectionId)
                    TvBoardSection(section, feed, { vm.retry(section, board, boardCatalogs, locale) },
                        spotlight = section == first && section.style.tvLayout !in setOf(
                            TvBoardLayout.BANNER, TvBoardLayout.EDITORIAL, TvBoardLayout.STACK, TvBoardLayout.WALL))
                }
            }
            if (first == null && problem == null) {
                item("home-start") {
                    if (waiting) TvCaption(stringResource(R.string.tv_loading), Modifier.padding(24.dp))
                    else Column(Modifier.fillMaxWidth().padding(vertical = 32.dp),
                        verticalArrangement = Arrangement.spacedBy(16.dp)) {
                        TvTitle(board?.name ?: stringResource(R.string.tv_home), page = true)
                        TvText(stringResource(if (catalogs.isEmpty()) R.string.tv_empty_libraries else R.string.tv_empty))
                        if (catalogs.isEmpty()) {
                            TvCaption(stringResource(SharedR.string.port_notice_body), lines = Int.MAX_VALUE)
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            TvButton(stringResource(R.string.tv_libraries), { workspace.landing(TvDestination.LIBRARY) },
                                Modifier.tvEdges(true), "home-library")
                            TvButton(stringResource(R.string.tv_discover), { workspace.landing(TvDestination.DISCOVER) },
                                Modifier.tvEdges(false, true), "home-discover")
                        }
                    }
                }
            }
            if (problem != null) item("home-retry") {
                TvNotice(problem, stringResource(R.string.tv_retry), {
                    workspace.session.refresh()
                    environment?.id?.let(vm::refresh)
                }, "home-retry")
            }
            if (board != null) {
                if (board.lastSyncError != null) item("board-sync") {
                    TvNotice(board.lastSyncError.orEmpty(), stringResource(R.string.tv_retry), { vm.sync(board) }, "board-sync")
                }
                items(sections.filter { feeds[it.sectionId]?.error != null && it !in populated },
                    key = { it.sectionId }) { section ->
                    TvBoardSection(section, feeds.getValue(section.sectionId), { vm.retry(section, board, boardCatalogs, locale) })
                }
            }
            if (!waiting || first != null || problem != null) item("home-options") {
                TvButton(stringResource(R.string.tv_home_options), { choosing = true },
                    Modifier.tvEdges(true, true), "home-boards")
            }
        }
    }
    if (choosing) TvDialog(stringResource(R.string.tv_home_options), { choosing = false }) {
        if (board?.locked == true) TvCaption(stringResource(R.string.tv_locked_board))
        if (board != null && !board.locked) TvButton(stringResource(R.string.tv_manage_board), {
            choosing = false
            if (board.sourceUrl != null) detaching = true else vm.begin(board)
        }, Modifier.fillMaxWidth(), "home-manage")
        TvTitle(stringResource(R.string.tv_pick_board))
        if (boards.isEmpty()) TvCaption(stringResource(if (state.loading) R.string.tv_loading else R.string.tv_empty))
        boards.forEach { choice ->
            TvButton(choice.name, {
                environment?.let { workspace.session.activateBoard(it, choice.id) }
                choosing = false
            }, Modifier.fillMaxWidth(), choice.id, selected = choice.id == board?.id)
        }
        TvButton(stringResource(R.string.tv_import_board), {
            choosing = false
            documents.import()
        }, Modifier.fillMaxWidth(), enabled = environment != null)
        TvButton(stringResource(R.string.tv_export_board), {
            choosing = false
            documents.export()
        }, Modifier.fillMaxWidth(), enabled = board != null)
    }
    if (detaching && board != null) TvDialog(stringResource(R.string.tv_detach), { detaching = false }) {
        TvText(stringResource(R.string.tv_detach_explanation))
        TvButton(stringResource(R.string.tv_detach), { vm.detach(board); detaching = false })
    }
    draft?.let { TvBoardEditor(it, saving) }
}

private data class TvBoardDocuments(val import: () -> Unit, val export: () -> Unit)

@Composable
private fun rememberTvBoardDocuments(environmentId: String?, board: HomeBoard?): TvBoardDocuments {
    val context = LocalContext.current
    val resolver = context.contentResolver
    val workspace = LocalTvWorkspace.current
    val scope = rememberCoroutineScope()
    val unavailable = stringResource(R.string.tv_board_picker_missing)
    val tooLarge = stringResource(R.string.tv_board_too_large)
    val saved = stringResource(R.string.tv_board_exported)
    var importTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var exportTarget by remember { mutableStateOf<HomeBoard?>(null) }
    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val target = importTarget
        importTarget = null
        if (uri == null || target == null) return@rememberLauncherForActivityResult
        scope.launch {
            val result = tvRequest {
                withContext(Dispatchers.IO) {
                    requireNotNull(resolver.openInputStream(uri)).use { input ->
                        val buffer = ByteArray(8192)
                        val output = ByteArrayOutputStream()
                        while (true) {
                            val count = input.read(buffer)
                            if (count == -1) break
                            check(output.size() + count <= 1_048_576) { tooLarge }
                            output.write(buffer, 0, count)
                        }
                        output.toString(Charsets.UTF_8.name())
                    }
                }
            }
            result.error?.let { workspace.notice = TvNoticeMessage(it.message) }
            result.data?.let { workspace.board.import(target, it) }
        }
    }
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        val target = exportTarget
        exportTarget = null
        if (uri == null || target == null) return@rememberLauncherForActivityResult
        scope.launch {
            val result = tvRequest {
                val text = workspace.board.export(target)
                withContext(Dispatchers.IO) {
                    requireNotNull(resolver.openOutputStream(uri, "wt")).bufferedWriter(Charsets.UTF_8).use { it.write(text) }
                }
            }
            workspace.notice = TvNoticeMessage(result.error?.message ?: saved)
        }
    }
    fun launch(action: String, start: () -> Unit): Boolean {
        val intent = Intent(action).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json")
        val launched = launchTvOptionalActivity(intent.resolveActivity(context.packageManager) != null, start)
        if (!launched) workspace.notice = TvNoticeMessage(unavailable)
        return launched
    }
    return TvBoardDocuments(import = {
        importTarget = environmentId
        if (environmentId != null && !launch(Intent.ACTION_OPEN_DOCUMENT) { importer.launch(arrayOf("application/json")) }) {
            importTarget = null
        }
    }, export = {
        exportTarget = board
        if (board != null && !launch(Intent.ACTION_CREATE_DOCUMENT) { exporter.launch("rex-home.json") }) exportTarget = null
    })
}

@Composable
private fun TvBoardEditor(draft: BoardDraft, saving: Boolean) {
    val vm = LocalTvWorkspace.current.board
    val state by vm.state.collectAsState()
    var moving by remember { mutableStateOf<String?>(null) }
    val close = { if (!saving) { if (moving != null) moving = null else vm.discard() } }
    TvDialog(stringResource(R.string.tv_edit_board), close, closeEnabled = !saving, footer = {
        TvButton(stringResource(R.string.tv_save), vm::commit, enabled = draft.changed && !saving && moving == null)
    }) {
        state.error?.let { TvCaption(it.message) }
        TvCaption(stringResource(if (moving == null) R.string.tv_board_move_hint else R.string.tv_board_drop_hint))
        draft.sections.forEach { section ->
            key(section.sectionId) {
                val id = section.sectionId
                val active = moving == id
                val toggle = { vm.edit { it.change(id) { old -> old.copy(visible = !old.visible) } } }
                val label = stringResource(if (section.visible) R.string.tv_section_visible else R.string.tv_section_hidden)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    TvButton(if (active) "↕  ${section.title}" else "${section.title} · $label",
                        { moving = if (active) null else id },
                        Modifier.weight(1f).focusProperties { if (active) right = FocusRequester.Cancel }
                            .onPreviewKeyEvent {
                                val event = it.nativeKeyEvent
                                val offset = when (event.keyCode) {
                                    KeyEvent.KEYCODE_DPAD_UP -> -1
                                    KeyEvent.KEYCODE_DPAD_DOWN -> 1
                                    else -> return@onPreviewKeyEvent false
                                }
                                if (!active) return@onPreviewKeyEvent false
                                if (event.action == KeyEvent.ACTION_DOWN) vm.edit { it.move(id, offset) }
                                true
                            }, "edit:$id", selected = active, enabled = !saving, longClick = toggle)
                    TvButton(stringResource(if (section.visible) R.string.tv_hide else R.string.tv_show), toggle,
                        Modifier.width(108.dp), id = "visibility:$id", enabled = !saving && moving == null)
                }
            }
        }
    }
}

@Composable
private fun TvBoardSection(section: BoardSection, feed: UiState<BoardFeed>, retry: () -> Unit, spotlight: Boolean = false) {
    val workspace = LocalTvWorkspace.current
    val style = section.style.tvLayout
    val cards = feed.data?.cards.orEmpty()
    var featuredId by rememberSaveable(section.sectionId) { mutableStateOf<String?>(null) }
    val id = section.sectionId
    fun openAll() = workspace.push(TvRoute.Collection(section.title, cards))
    Column(Modifier.fillMaxWidth().testTag(TvTags.section(section.style, id))) {
        if (spotlight && cards.isNotEmpty()) {
            TvSpotlight(cards.firstOrNull { it.focusId == featuredId } ?: cards.first(), style == TvBoardLayout.PROGRESS)
        }
        Row(Modifier.padding(start = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            TvTitle(section.title)
            if (feed.data?.fromCache == true) TvCaption(stringResource(R.string.tv_cached), color = LocalRexColors.current.warning)
        }
        section.subtitle?.let { TvCaption(it) }
        when {
            feed.error != null -> {
                val error = requireNotNull(feed.error)
                val missing = error.code.contains("module", true) &&
                    listOf("missing", "disabled", "notfound", "not_found").any { error.code.contains(it, true) }
                TvNotice(if (missing) stringResource(R.string.tv_module_disabled) else error.message,
                    stringResource(if (missing) R.string.tv_modules else R.string.tv_retry),
                    if (missing) ({ workspace.landing(TvDestination.DISCOVER) }) else retry, "$id:retry")
            }
            style == TvBoardLayout.BANNER -> TvBanner(section, cards, workspace::open)
            style == TvBoardLayout.EDITORIAL -> TvEditorial(section, cards, workspace::open, ::openAll)
            style == TvBoardLayout.STACK -> TvStack(section, cards)
            else -> {
                val list = if (style == TvBoardLayout.COLLAGE) cards.take(8) else cards
                val viewAll = style in setOf(TvBoardLayout.COLLAGE, TvBoardLayout.COMPACT)
                val height = when (style) {
                    TvBoardLayout.LIST -> 248.dp
                    TvBoardLayout.WALL -> 420.dp
                    else -> 0.dp
                }
                TvRail(list.size + if (viewAll) 1 else 0, rows = style.focusRows, height = height,
                    key = { index -> list.getOrNull(index)?.let { "${it.focusId}:$index" } ?: "all" }) { index, boundary ->
                    val edge = if (!spotlight) boundary else boundary.onFocusChanged {
                        if (it.isFocused) featuredId = list.getOrNull(index)?.focusId
                    }
                    if (index == list.size) {
                        TvButton(stringResource(R.string.tv_view_all), ::openAll, edge.width(180.dp), id = "$id:all")
                    } else {
                        val card = list[index]
                        val cardId = "$id:${card.focusId}:$index"
                        when (style) {
                            TvBoardLayout.LIST, TvBoardLayout.COMPACT ->
                                TvRankCard(card, cardId, index + 1, style == TvBoardLayout.COMPACT, edge) { workspace.open(card) }
                            TvBoardLayout.PROGRESS -> TvResumeCard(card, cardId, edge, retry)
                            else -> {
                                val wide = style in setOf(TvBoardLayout.FEATURE, TvBoardLayout.BACKDROP) ||
                                    style == TvBoardLayout.COVER && section.variant == "wide"
                                val (width, artHeight) = when (style) {
                                    TvBoardLayout.COLLAGE -> 140.dp to 210.dp
                                    TvBoardLayout.COVER -> if (wide) 248.dp to 140.dp else 140.dp to 210.dp
                                    TvBoardLayout.WALL -> 108.dp to 140.dp
                                    TvBoardLayout.FEATURE -> 344.dp to 194.dp
                                    TvBoardLayout.BACKDROP -> 248.dp to 140.dp
                                    TvBoardLayout.PERSON -> 136.dp to 112.dp
                                    else -> if (section.variant == "large") 156.dp to 234.dp else 132.dp to 198.dp
                                }
                                TvMediaCard(card, cardId, edge, width, artHeight, wide,
                                    person = style == TvBoardLayout.PERSON, feature = style == TvBoardLayout.FEATURE) { workspace.open(card) }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TvSpotlight(card: FeedCard, resume: Boolean) {
    val colors = LocalRexColors.current
    val typography = LocalRexTypography.current
    var backdrop by remember { mutableStateOf(card.wideArtwork) }
    LaunchedEffect(card.wideArtwork) {
        delay(140)
        backdrop = card.wideArtwork
    }
    Box(Modifier.fillMaxWidth().height(174.dp).padding(bottom = 12.dp).clip(LocalRexShapes.current.panel)) {
        TvArtwork(backdrop, Modifier.align(Alignment.CenterEnd).fillMaxHeight().fillMaxWidth(.60f))
        Box(Modifier.matchParentSize().background(Brush.horizontalGradient(
            0f to colors.page, .4f to colors.page, .68f to colors.page.copy(alpha = .72f), 1f to Color.Transparent,
        )).background(Brush.verticalGradient(.55f to Color.Transparent, 1f to colors.page)))
        Column(Modifier.align(Alignment.CenterStart).fillMaxWidth(.64f).padding(start = 8.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp)) {
            TvText(card.title, style = typography.page, lines = 2)
            val info = listOfNotNull(card.episodeCardSubtitle() ?: card.localizedSubtitle(), card.year,
                card.rating?.takeIf { it > 0 }?.let { "★ %.1f".format(it) })
            if (info.isNotEmpty()) TvCaption(info.joinToString("  ·  "), lines = 1, color = colors.accent)
            card.overview?.takeIf { it.isNotBlank() }?.let { TvText(it, lines = 2) }
            if (resume) TvCaption(stringResource(R.string.tv_resume_hint), lines = 1)
        }
    }
}

@Composable
private fun TvBanner(section: BoardSection, cards: List<FeedCard>, open: (FeedCard) -> Unit) {
    val slides = cards.take(if (section.variant == "carousel") 6 else 1)
    var index by rememberSaveable(section.sectionId) { mutableIntStateOf(0) }
    val slide = slides[index.coerceIn(slides.indices)]
    var focused by remember { mutableStateOf(false) }
    val reduced = LocalRexReducedMotion.current
    fun step(delta: Int) { index = Math.floorMod(index + delta, slides.size) }
    LaunchedEffect(slides.size, focused, reduced) {
        if (slides.size > 1 && !reduced && !focused) while (true) { delay(6500); step(1) }
    }
    val page = LocalRexColors.current.page
    Box(Modifier.fillMaxWidth().height(234.dp).clip(LocalRexShapes.current.panel)
        .onFocusChanged { focused = it.hasFocus }.focusGroup()) {
        TvArtwork(slide.wideArtwork, Modifier.matchParentSize())
        Box(Modifier.matchParentSize().background(Brush.horizontalGradient(listOf(page, page.copy(alpha = .88f), Color.Transparent))))
        Column(Modifier.align(Alignment.BottomStart).padding(16.dp).widthIn(max = 480.dp),
            verticalArrangement = Arrangement.spacedBy(7.dp)) {
            TvText(slide.title, style = LocalRexTypography.current.page, lines = 2)
            TvCaption(listOfNotNull(slide.year, slide.rating?.let { "★ %.1f".format(it) }).joinToString(" · "))
            slide.overview?.let { TvText(it, lines = 2) }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                TvButton(stringResource(R.string.tv_details), { open(slide) }, Modifier.tvEdges(true, slides.size == 1),
                    id = "${section.sectionId}:banner")
                if (slides.size > 1) {
                    TvButton("‹", { step(-1) }, id = "${section.sectionId}:prev")
                    TvButton(stringResource(R.string.tv_next_feature), { step(1) }, Modifier.tvEdges(false, true),
                        id = "${section.sectionId}:next")
                    TvCaption(stringResource(R.string.tv_feature_index, index.coerceIn(slides.indices) + 1, slides.size))
                }
            }
        }
    }
}

@Composable
private fun TvStack(section: BoardSection, cards: List<FeedCard>) {
    val workspace = LocalTvWorkspace.current
    val count = when (section.variant) { "2x1", "2×1" -> 2; "2x2", "2×2" -> 4; else -> 6 }
    val groups = cards.chunked(count)
    TvRail(groups.size) { index, edge ->
        val group = groups[index]
        TvTile("${section.sectionId}:group:$index", edge.size(224.dp, 176.dp),
            onClick = { workspace.push(TvRoute.Collection(section.title, group)) }) {
            Column(Modifier.fillMaxSize().padding(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                group.chunked(if (count == 6) 3 else 2).forEach { strip ->
                    Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        strip.forEach { TvArtwork(it.poster, Modifier.weight(1f).fillMaxHeight().clip(LocalRexShapes.current.control)) }
                    }
                }
                TvText(stringResource(R.string.tv_name_count, section.title, group.size), lines = 1)
            }
        }
    }
}

@Composable
private fun TvEditorial(section: BoardSection, cards: List<FeedCard>, open: (FeedCard) -> Unit, all: () -> Unit) {
    val groups = cards.chunked(3)
    TvRail(groups.size + 1) { index, edge ->
        if (index == groups.size) {
            TvButton(stringResource(R.string.tv_view_all), all, edge, id = "${section.sectionId}:all")
        } else {
            val group = groups[index]
            Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                TvEditorialArt(group[0], "${section.sectionId}:$index:0", edge.size(268.dp, 240.dp), open)
                Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    group.drop(1).forEachIndexed { sub, card ->
                        TvEditorialArt(card, "${section.sectionId}:$index:${sub + 1}", Modifier.size(196.dp, 112.dp), open)
                    }
                }
            }
        }
    }
}

@Composable
private fun TvEditorialArt(card: FeedCard, id: String, modifier: Modifier, open: (FeedCard) -> Unit) {
    TvTile(id, modifier, onClick = { open(card) }) {
        TvArtwork(card.wideArtwork, Modifier.matchParentSize())
        TvText(card.title, Modifier.align(Alignment.BottomStart).fillMaxWidth()
            .background(Color.Black.copy(alpha = .74f)).padding(8.dp), color = Color.White, lines = 1)
    }
}

@Composable
private fun TvRankCard(card: FeedCard, id: String, rank: Int, compact: Boolean, edge: Modifier, open: () -> Unit) {
    TvTile(id, edge.size(if (compact) 248.dp else 288.dp, if (compact) 84.dp else 104.dp), onClick = open) {
        Row(Modifier.fillMaxSize().padding(7.dp), horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically) {
            TvText(rank.toString(), style = LocalRexTypography.current.section,
                color = if (rank <= 3) TvFocusBlue else LocalRexColors.current.textMuted)
            if (!compact) TvArtwork(card.poster, Modifier.size(60.dp, 90.dp).clip(LocalRexShapes.current.control))
            Column(Modifier.weight(1f)) {
                TvText(card.title, lines = 2)
                TvCaption(listOfNotNull(card.rating?.let { "★ %.1f".format(it) }, card.year).joinToString(" · "), lines = 1)
            }
        }
    }
}

@Composable
internal fun TvResumeCard(card: FeedCard, id: String, edge: Modifier, refresh: () -> Unit) {
    val workspace = LocalTvWorkspace.current
    val play = LocalTvPlayback.current
    val scope = rememberCoroutineScope()
    val item = card.item
    var menu by remember { mutableStateOf(false) }
    var preparing by remember { mutableStateOf(false) }
    val hidden = stringResource(R.string.tv_removed_resume)
    fun resume(restart: Boolean) {
        if (item == null || item.isFolder) {
            workspace.open(card)
            return
        }
        val series = item.seriesId
        if (series == null || !item.itemType.equals("episode", true)) {
            play.catalog(item, null, restart, emptyList())
        } else if (!preparing) {
            preparing = true
            scope.launch {
                val episodes = tvRequest {
                    workspace.core.episodes(item.catalogId, series, buildJsonObject {
                        item.seasonId?.let { put("seasonId", it) }
                    }).items
                }.data.orEmpty()
                preparing = false
                play.catalog(item, null, restart, episodes)
            }
        }
    }
    TvMediaCard(card, id, edge, 232.dp, 131.dp, wide = true, progress = true,
        subtitle = card.episodeCardSubtitle(), onLongClick = { menu = true }) { resume(false) }
    if (menu) TvDialog(card.title, { menu = false }) {
        TvButton(stringResource(R.string.tv_resume), { menu = false; resume(false) }, Modifier.fillMaxWidth())
        TvButton(stringResource(R.string.tv_restart), { menu = false; resume(true) }, Modifier.fillMaxWidth())
        TvButton(stringResource(R.string.tv_details), { menu = false; workspace.open(card) }, Modifier.fillMaxWidth())
        if (item != null) TvButton(stringResource(R.string.tv_remove_resume), {
            menu = false
            scope.launch {
                val result = tvRequest { workspace.core.hideResume(item, true) }
                workspace.notice = result.error?.let { TvNoticeMessage(it.message) } ?: TvNoticeMessage(hidden, undo = {
                    workspace.core.hideResume(item, false)
                    refresh()
                })
                if (result.error == null) refresh()
            }
        }, Modifier.fillMaxWidth())
    }
}

@Composable
internal fun TvCollection(title: String, cards: List<FeedCard>) {
    val workspace = LocalTvWorkspace.current
    TvPage {
        item { TvTitle(title, page = true) }
        if (cards.isEmpty()) item { TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_back), workspace::pop) }
        items(cards.chunked(4)) { row -> TvCardRail(row, "collection:${row.first().focusId}", choose = workspace::open) }
    }
}
