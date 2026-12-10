package com.rex.android.feature.tv

import com.rex.android.core.model.normalizeExternalImageUri
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import coil3.BitmapImage
import coil3.imageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.feature.shared.*
import java.time.LocalDate
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject

@Composable
internal fun TvBackdrop(card: FeedCard) {
    val context = LocalContext.current
    val base = RexColors.Dark.page
    val palette by produceState<HeroPalette?>(null, card.poster) {
        value = null
        card.poster?.let { url ->
            val result = context.imageLoader.execute(
                ImageRequest.Builder(context).data(normalizeExternalImageUri(url) ?: return@produceState).size(48).allowHardware(false).build(),
            ) as? SuccessResult
            (result?.image as? BitmapImage)?.bitmap?.let { value = extractAmbientColor(url, it) }
        }
    }
    TvArtwork(card.wideArtwork, Modifier.fillMaxSize())
    Box(Modifier.fillMaxSize().testTag("rex_hero_ambient")
        .background((palette?.ambient ?: base).copy(alpha = .20f))
        .background(Brush.horizontalGradient(
            0f to base.copy(alpha = .96f),
            .65f to base.copy(alpha = maxOf(.72f, palette?.blackOverlayAlpha ?: 0f)),
            1f to base.copy(alpha = .20f),
        ))
        .background(Brush.verticalGradient(.40f to Color.Transparent, 1f to base)))
}

@Composable
internal fun TvDetail(card: FeedCard, targets: TvFocusTargets) {
    when {
        card.person != null || card.script?.type.equals("person", true) -> TvPerson(card)
        card.item != null -> TvCatalogDetail(card, targets)
        card.script != null -> TvScriptDetail(requireNotNull(card.script), targets)
        else -> TvCollection(card.title, emptyList())
    }
}

@Composable
internal fun TvSavedTitle(route: TvRoute.SavedTitle, targets: TvFocusTargets) {
    val workspace = LocalTvWorkspace.current
    var attempt by remember { mutableIntStateOf(0) }
    val result by produceState(UiState<MediaItem>(loading = true), route, attempt) {
        value = tvRequest { workspace.core.item(route.catalogId, route.itemId) }
    }
    val media = result.data
    if (media != null) TvDetail(media.toCard(), targets) else TvPage {
        item {
            TvTitle(route.card.title, page = true)
            TvNotice(result.error?.message ?: stringResource(R.string.tv_loading), stringResource(R.string.tv_retry),
                { attempt++ }, "detail-loading")
            TvButton(stringResource(R.string.tv_back), workspace::pop, Modifier.tvEdges(true), "saved-back")
        }
    }
}

@Composable
private fun TvCatalogDetail(card: FeedCard, targets: TvFocusTargets) {
    val seed = requireNotNull(card.item)
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(CatalogDetailViewModel::class.java) { CatalogDetailViewModel(workspace.core) } }
    val playback = LocalTvPlayback.current
    val state by vm.state.collectAsState()
    var season by rememberSaveable { mutableStateOf<String?>(null) }
    var selectedSource by rememberSaveable { mutableStateOf<String?>(null) }
    var chooseSource by remember { mutableStateOf(false) }
    var synopsis by remember { mutableStateOf(false) }
    var episodeOptions by remember { mutableStateOf<MediaItem?>(null) }
    var ticket by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    val reduced = LocalRexReducedMotion.current
    val entry = workspace.entry.token
    val loaded = state.data?.takeIf { it.item.id == seed.id && it.item.catalogId == seed.catalogId }
    val item = loaded?.item ?: seed
    val episodes = loaded?.episodes.orEmpty()
    val target = if (item.itemType.equals("Series", true)) episodes.firstOrNull {
        (it.userData?.playbackPositionTicks?.raw ?: 0L) > 0
    } ?: episodes.firstOrNull { it.userData?.played != true } ?: episodes.firstOrNull() else item
    val missing = (loaded?.sourceError?.error?.code ?: loaded?.sourceError?.data?.errorCode).orEmpty().isMissingShare()
    val sourceError = loaded?.sourceError?.error?.message
    val resume = (target?.userData?.playbackPositionTicks?.raw ?: 0L) > 0L
    val added = stringResource(R.string.tv_added_watchlist)
    val removed = stringResource(R.string.tv_watchlist_removed)
    var watchlisted by remember(item.id, item.userData?.isWatchlisted) { mutableStateOf(item.userData?.isWatchlisted == true) }
    var favorite by remember(item.id, item.userData?.isFavorite) { mutableStateOf(item.userData?.isFavorite == true) }
    var played by remember(item.id, item.userData?.played) { mutableStateOf(item.userData?.played == true) }
    var writing by remember { mutableStateOf(false) }
    fun load() = vm.detail(item.catalogId, item.id, season)
    fun play(target: MediaItem, restart: Boolean = false, source: String? = selectedSource) {
        if (target.isFolder || target.unaired) return
        playback.catalog(target, source.takeIf { target.id == item.id }, restart, episodes)
    }
    fun set(flag: UserMediaFlag, value: Boolean) {
        writing = true
        scope.launch {
            val result = tvRequest { vm.toggle(item, flag, value) }
            writing = false
            val error = result.error
            if (error != null) workspace.notice = TvNoticeMessage(error.message)
            else when (flag) {
                UserMediaFlag.WATCHLIST -> {
                    watchlisted = value
                    if (value && !reduced) ticket++
                    workspace.notice = TvNoticeMessage(if (value) added else removed, undo = {
                        vm.toggle(item, flag, !value)
                        watchlisted = !value
                    })
                }
                UserMediaFlag.FAVORITE -> favorite = value
                UserMediaFlag.PLAYED -> played = value
            }
        }
    }
    LaunchedEffect(seed.id, seed.catalogId, season) { load() }
    LaunchedEffect(target?.id, missing) {
        val previous = workspace.focus.target(entry)
        if (previous == null || previous == "detail-loading") {
            withFrameNanos { }
            if (target != null || missing) targets.request("detail-play")
        }
    }
    Box(Modifier.fillMaxSize()) {
        TvPage {
            item {
                Column(Modifier.heightIn(min = 330.dp), verticalArrangement = Arrangement.Bottom) {
                    DetailTitle(item.name, item.images.logoUrl, 400.dp, 92.dp) { TvHeroTitle(item.name) }
                    val meta = listOfNotNull(item.productionYear?.toString(), item.runTimeTicks?.raw?.div(600_000_000)?.let { "${it}m" },
                        item.communityRating?.takeIf { it > 0 }?.let { "★ %.1f".format(it) },
                        item.genres.takeIf { it.isNotEmpty() }?.joinToString(" / ")).joinToString(" · ")
                    TvCaption(meta, Modifier.padding(top = 6.dp))
                    item.overview?.let { overview ->
                        TvText(overview, Modifier.widthIn(max = 560.dp).padding(top = 10.dp), lines = 2)
                    }
                    val labels = listOf(
                        when {
                            missing -> R.string.tv_bind_smb
                            target == null -> R.string.tv_waiting
                            target.unaired -> R.string.tv_unaired
                            resume -> R.string.tv_resume
                            else -> R.string.tv_play
                        }, R.string.tv_sources, R.string.tv_watchlist, R.string.tv_favorites, R.string.tv_played,
                        R.string.tv_subscriptions, R.string.tv_details,
                    )
                    TvRail(labels.size) { index, edge ->
                        val label = stringResource(labels[index])
                        when (index) {
                            0 -> TvButton(label, {
                                if (missing) workspace.openLibraries()
                                else if (target != null) play(target) else load()
                            }, edge, id = "detail-play", enabled = missing || target == null || !target.unaired && !target.isFolder)
                            1 -> TvButton(label, { chooseSource = true }, edge, id = "detail-source", enabled = target != null)
                            2 -> TvButton(label, { set(UserMediaFlag.WATCHLIST, !watchlisted) }, edge,
                                id = "detail-watchlist", selected = watchlisted, enabled = !writing)
                            3 -> TvButton(label, { set(UserMediaFlag.FAVORITE, !favorite) }, edge,
                                id = "detail-favorite", selected = favorite, enabled = !writing)
                            4 -> TvButton(label, { set(UserMediaFlag.PLAYED, !played) }, edge,
                                id = "detail-played", selected = played, enabled = !writing)
                            5 -> TvButton(label, { workspace.environmentId?.let { vm.subscribe(it, card) } }, edge,
                                id = "detail-subscribe", enabled = item.itemType.equals("Series", true))
                            else -> TvButton(label, { synopsis = true }, edge, id = "detail-synopsis",
                                enabled = !item.overview.isNullOrBlank())
                        }
                    }
                    val mediaSource = loaded?.sources?.firstOrNull { it.id == selectedSource } ?: loaded?.sources?.firstOrNull()
                    if (mediaSource != null) TvCaption(mediaSource.tvLabel())
                    if (state.error != null || sourceError != null) TvNotice(state.error?.message ?: sourceError.orEmpty(),
                        stringResource(R.string.tv_retry), ::load, "detail-retry")
                }
            }
            if (loaded?.seasons?.isNotEmpty() == true) item {
                val seasons = loaded.seasons.sortedBy { if (it.indexNumber == 0) Int.MAX_VALUE else it.indexNumber ?: 1 }
                TvTitle(stringResource(R.string.tv_seasons))
                TvRail(seasons.size) { index, edge ->
                    val choice = seasons[index]
                    TvButton(if (choice.indexNumber == 0) stringResource(R.string.tv_specials) else choice.name,
                        { season = choice.id }, edge, "season:${choice.id}", selected = choice.id == (season ?: loaded.season))
                }
            }
            if (episodes.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_episodes))
                val seasonNumber = loaded?.seasons?.firstOrNull { it.id == loaded.season }?.indexNumber
                TvRail(episodes.size) { index, edge ->
                    val episode = episodes[index]
                    val episodeCard = episode.toCard()
                    val subtitle = listOfNotNull(episodeCard.seasonEpisodeSubtitle(seasonNumber),
                        if (episode.unaired) stringResource(R.string.tv_unaired) else null).joinToString(" · ")
                    TvMediaCard(episodeCard, "episode:${episode.id}", edge, 272.dp, 153.dp, wide = true, progress = true,
                        subtitle = subtitle, onLongClick = { episodeOptions = episode }) {
                        if (episode.unaired) episodeOptions = episode else play(episode)
                    }
                }
            }
            if (item.people.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_cast))
                TvCardRail(item.people.map { it.toCard(item.catalogId) }, "cast", person = true, choose = workspace::open)
            }
            if (!loaded?.related.isNullOrEmpty()) item {
                TvTitle(stringResource(R.string.tv_similar))
                TvCardRail(loaded.related.map { it.toCard() }, "similar", choose = workspace::open)
            }
        }
        if (ticket > 0) key(ticket) {
            TvTicket(card, Modifier.align(Alignment.BottomEnd).padding(16.dp))
        }
    }
    if (synopsis) TvDialog(item.name, { synopsis = false }) { TvText(item.overview.orEmpty()) }
    episodeOptions?.let { episode ->
        TvDialog(episode.name, { episodeOptions = null }) {
            TvButton(stringResource(if (episode.unaired) R.string.tv_unaired else R.string.tv_restart),
                { episodeOptions = null; play(episode, true) }, enabled = !episode.unaired)
            TvButton(stringResource(R.string.tv_played), {
                episodeOptions = null
                scope.launch { tvRequest { vm.toggle(episode, UserMediaFlag.PLAYED, true) }; load() }
            }, enabled = !episode.unaired)
        }
    }
    if (chooseSource && target != null) {
        val sourceState by produceState(UiState(loaded?.sources.orEmpty(), loading = true), target.id, loaded?.sources) {
            value = if (target.id == item.id && !loaded?.sources.isNullOrEmpty()) UiState(loaded.sources)
                else tvRequest { workspace.core.playbackInfo(target.catalogId, target.id).mediaSources }
        }
        TvDialog(stringResource(R.string.tv_sources), { chooseSource = false }) {
            if (missing || sourceState.error?.code.orEmpty().isMissingShare()) {
                TvButton(stringResource(R.string.tv_bind_smb), { chooseSource = false; workspace.openLibraries() })
            }
            TvButton(stringResource(R.string.tv_restart), { chooseSource = false; play(target, true) },
                enabled = !target.unaired)
            if (sourceState.data.isNullOrEmpty()) TvCaption(sourceState.error?.message
                ?: stringResource(if (sourceState.loading) R.string.tv_loading else R.string.tv_no_sources))
            sourceState.data.orEmpty().groupBy { it.originDrive ?: it.protocol }.forEach { (provider, sources) ->
                if (!provider.isNullOrBlank()) TvTitle(provider)
                sources.forEach { choice ->
                    TvButton(choice.tvLabel(), {
                        selectedSource = choice.id
                        chooseSource = false
                        playback.catalog(target, choice.id, false, episodes)
                    }, Modifier.fillMaxWidth(), choice.id, selected = selectedSource == choice.id, enabled = !target.unaired)
                }
            }
        }
    }
}

private val MediaItem.unaired get() = itemType.equals("Episode", true) &&
    premiereDate?.take(10)?.let { runCatching { LocalDate.parse(it).isAfter(LocalDate.now()) }.getOrDefault(false) } == true

internal fun String.isMissingShare() = contains("share_missing", true) || contains("shareMissing", true)

internal fun MediaSource.tvLabel(): String = listOfNotNull(name ?: originFileName ?: id,
    mediaStreams.firstOrNull { it.kind.equals("video", true) }?.let { stream ->
        listOfNotNull(stream.height?.let { "${it}p" }, stream.videoRangeType, stream.codec?.uppercase()).joinToString(" · ")
    }?.takeIf { it.isNotBlank() }, container?.uppercase()).joinToString(" · ")

@Composable
private fun TvHeroTitle(text: String) = TvText(text, style = LocalRexTypography.current.hero, lines = 2)

@Composable
private fun TvScriptDetail(seed: ScriptMedia, targets: TvFocusTargets) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(ScriptDetailViewModel::class.java) { ScriptDetailViewModel(workspace.core) } }
    val playback = LocalTvPlayback.current
    val locale = LocalTvLocale.current
    val context = LocalContext.current
    val state by vm.state.collectAsState()
    val flags by workspace.scriptWatch.records.collectAsState()
    val item = state.data?.takeIf { it.id == seed.id && it.installId == seed.installId } ?: seed
    val units = item.children("episodeItems") + item.children("episodes") + item.children("seasons")
    val seasons = units.filter { it.type == "season" || it.children("episodeItems").isNotEmpty() || it.children("episodes").isNotEmpty() }
    var selectedSeason by rememberSaveable { mutableStateOf<String?>(null) }
    val season = seasons.firstOrNull { it.id == selectedSeason } ?: seasons.firstOrNull()
    val episodes = (if (season == null) units else season.children("episodeItems") + season.children("episodes"))
        .distinctBy { it.id }
    val scope = rememberCoroutineScope()
    var sourceFor by remember { mutableStateOf<ScriptMedia?>(null) }
    var sourceList by remember { mutableStateOf(UiState<List<JsonObject>>()) }
    var ticket by remember { mutableIntStateOf(0) }
    val reduced = LocalRexReducedMotion.current
    val added = stringResource(R.string.tv_added_watchlist)
    val removed = stringResource(R.string.tv_watchlist_removed)
    val empty = stringResource(R.string.tv_no_sources)
    val unavailableTrailer = stringResource(R.string.tv_trailer_unavailable)
    val recorded = flags[workspace.environmentId].orEmpty().firstOrNull { it.installId == item.installId && it.id == item.id }
    fun prepare(choice: ScriptMedia, picker: Boolean) {
        sourceList = UiState(loading = true)
        sourceFor = choice
        scope.launch {
            val loaded = tvRequest { vm.streams(choice, locale).filter { it.string("candidateId") != null } }
            if (sourceFor != choice) return@launch
            val options = loaded.data.orEmpty()
            if (!picker && options.isNotEmpty()) {
                sourceFor = null
                playback.script(ScriptPlaybackSelection(choice, options, options.first().string("candidateId").orEmpty(), episodes, locale))
            } else sourceList = loaded
        }
    }
    LaunchedEffect(seed, locale) { vm.detail(seed, locale) }
    LaunchedEffect(Unit) {
        if (workspace.focus.target(workspace.entry.token) == null) {
            withFrameNanos { }
            targets.request("script-play")
        }
    }
    Box(Modifier.fillMaxSize()) {
        TvPage {
            item {
                Column(Modifier.heightIn(min = 330.dp), verticalArrangement = Arrangement.Bottom) {
                    TvHeroTitle(item.title)
                    TvCaption(listOfNotNull(item.year, item.rating?.let { "★ %.1f".format(it) }).joinToString(" · "))
                    item.overview?.let { TvText(it, Modifier.widthIn(max = 560.dp).padding(top = 10.dp), lines = 3) }
                    TvRail(5) { index, edge ->
                        val target = episodes.firstOrNull() ?: item
                        when (index) {
                            0 -> TvButton(stringResource(R.string.tv_play), { prepare(target, false) }, edge, "script-play")
                            1 -> TvButton(stringResource(R.string.tv_sources), { prepare(target, true) }, edge, "script-source")
                            else -> {
                                val flag = UserMediaFlag.entries[index - 2]
                                val selected = flag in recorded?.flags.orEmpty()
                                val label = stringResource(listOf(R.string.tv_watchlist, R.string.tv_favorites, R.string.tv_played)[index - 2])
                                TvButton(label, { workspace.environmentId?.let { id -> scope.launch {
                                    val result = tvRequest { workspace.scriptWatch.toggle(id, item, flag, !selected) }
                                    val error = result.error
                                    if (error != null) workspace.notice = TvNoticeMessage(error.message)
                                    else if (flag == UserMediaFlag.WATCHLIST) {
                                        if (!selected && !reduced) ticket++
                                        workspace.notice = TvNoticeMessage(if (selected) removed else added,
                                            undo = { workspace.scriptWatch.toggle(id, item, flag, selected) })
                                    }
                                } } }, edge, "script:$flag", selected = selected)
                            }
                        }
                    }
                }
            }
            if (seasons.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_seasons))
                TvRail(seasons.size) { index, edge ->
                    val choice = seasons[index]
                    TvButton(choice.title, { selectedSeason = choice.id }, edge, "script-season:${choice.id}",
                        selected = choice.id == season?.id)
                }
            }
            if (episodes.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_episodes))
                val seasonNumber = season?.value?.string("season")?.toIntOrNull()
                TvCardRail(episodes.map { it.toCard() }, "script-episode", wide = true,
                    subtitle = { it.seasonEpisodeSubtitle(seasonNumber) }) { card -> card.script?.let { prepare(it, false) } }
            }
            listOf(R.string.tv_cast to (item.children("peoples") + item.children("cast")).map {
                it.toCard().copy(poster = normalizeExternalImageUri(it.value.string("avatar")) ?: it.poster, subtitle = it.value.string("role"),
                    script = it.copy(value = kotlinx.serialization.json.JsonObject(it.value + ("mediaType" to kotlinx.serialization.json.JsonPrimitive("person")))))
            }, R.string.tv_similar to (item.children("relatedItems") + item.children("similar")).map { it.toCard() }).forEach { (label, cards) ->
                if (cards.isNotEmpty()) item {
                    TvTitle(stringResource(label))
                    TvCardRail(cards.distinctBy { it.focusId }, "script-detail:$label", person = label == R.string.tv_cast,
                        choose = workspace::open)
                }
            }
            val trailers = (item.children("trailers").mapNotNull { it.value.string("videoUrl") } +
                (item.value["trailerUrls"] as? kotlinx.serialization.json.JsonArray).orEmpty()
                    .mapNotNull { (it as? kotlinx.serialization.json.JsonPrimitive)?.content })
                .distinct().map(Uri::parse).filter { it.scheme == "https" && it.userInfo == null && !it.host.isNullOrBlank() }
            if (trailers.isNotEmpty()) item {
                val title = stringResource(R.string.tv_trailers)
                TvTitle(title)
                TvRail(trailers.size) { index, edge ->
                    TvButton("$title ${index + 1}", {
                        val intent = Intent(Intent.ACTION_VIEW, trailers[index])
                        if (!launchTvOptionalActivity(true) { context.startActivity(intent) })
                            workspace.notice = TvNoticeMessage(unavailableTrailer)
                    }, edge, "script-trailer:$index")
                }
            }
        }
        if (ticket > 0) key(ticket) { TvTicket(item.toCard(), Modifier.align(Alignment.BottomEnd).padding(16.dp)) }
    }
    sourceFor?.let { choice ->
        TvDialog(stringResource(R.string.tv_sources), { sourceFor = null }) {
            val options = sourceList.data.orEmpty()
            if (options.isEmpty()) TvNotice(sourceList.error?.message ?: if (sourceList.loading) stringResource(R.string.tv_loading)
                else empty, if (sourceList.loading) null else stringResource(R.string.tv_retry), { prepare(choice, true) })
            options.forEach { option ->
                val candidate = option.string("candidateId") ?: return@forEach
                TvButton(option.string("title") ?: option.string("name") ?: candidate, {
                    sourceFor = null
                    playback.script(ScriptPlaybackSelection(choice, options, candidate, episodes, locale))
                }, Modifier.fillMaxWidth(), candidate)
            }
        }
    }
}

@Composable
private fun TvPerson(card: FeedCard) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(PersonViewModel::class.java) { PersonViewModel(workspace.core) } }
    val scriptVm = remember { workspace.routeModel(ScriptDetailViewModel::class.java) { ScriptDetailViewModel(workspace.core) } }
    val state by vm.state.collectAsState()
    val id = card.person?.id
    val catalog = card.personCatalog
    val locale = LocalTvLocale.current
    val script by produceState<ScriptMedia?>(null, card.script, locale) {
        val person = card.script ?: return@produceState
        scriptVm.detail(person, locale)
        scriptVm.state.collect { result ->
            result.data?.takeIf { it.id == person.id && it.installId == person.installId }?.let { value = it }
        }
    }
    fun load() { if (id != null && catalog != null) vm.detail(catalog, id) }
    LaunchedEffect(id, catalog) { load() }
    TvPage {
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp), verticalAlignment = Alignment.CenterVertically) {
                TvArtwork(card.poster, Modifier.size(112.dp).clip(androidx.compose.foundation.shape.CircleShape))
                Column {
                    TvHeroTitle(card.title)
                    card.localizedSubtitle()?.let { TvCaption(it) }
                    (script?.overview ?: state.data?.person?.string("overview"))?.let { TvText(it, lines = 5) }
                    TvButton(stringResource(R.string.tv_back), workspace::pop, Modifier.tvEdges(true), id = "person-back")
                }
            }
        }
        state.error?.let { item { TvNotice(it.message, stringResource(R.string.tv_retry), ::load) } }
        val credits = state.data?.credits.orEmpty().map { it.toCard() } +
            (script?.children("credits").orEmpty() + script?.children("relatedItems").orEmpty()).map { it.toCard() }
        if (credits.isNotEmpty()) item {
            TvTitle(stringResource(R.string.tv_credits))
            TvCardRail(credits, "credits", choose = workspace::open)
        }
    }
}

@Composable
private fun TvTicket(card: FeedCard, modifier: Modifier) {
    val transition = remember { Animatable(0f) }
    val colors = LocalRexColors.current
    LaunchedEffect(Unit) {
        transition.animateTo(1f, tween(180))
        delay(1400)
        transition.animateTo(0f, tween(160))
    }
    if (transition.value > 0f) {
        Column(modifier.size(168.dp, 248.dp).testTag("rex_watchlist_ticket")
            .graphicsLayer {
                alpha = transition.value
                scaleX = .6f + .4f * transition.value
                scaleY = scaleX
                translationY = 24.dp.toPx() * (1f - transition.value)
                rotationZ = -6f + 4f * transition.value
            }.clip(LocalRexShapes.current.card).background(colors.surface).padding(12.dp),
            verticalArrangement = Arrangement.SpaceBetween) {
            TvCaption(stringResource(R.string.tv_ticket), color = colors.accent)
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                TvArtwork(card.poster, Modifier.size(44.dp, 66.dp))
                TvText(card.title, lines = 3)
            }
            Canvas(Modifier.fillMaxWidth().height(8.dp)) {
                drawCircle(colors.page, 7.dp.toPx(), Offset(0f, center.y))
                drawCircle(colors.page, 7.dp.toPx(), Offset(size.width, center.y))
                drawLine(colors.accent, Offset(7.dp.toPx(), center.y), Offset(size.width - 7.dp.toPx(), center.y),
                    strokeWidth = 1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 5f)))
            }
            Canvas(Modifier.fillMaxWidth().height(28.dp)) {
                val seed = card.id.hashCode()
                repeat(27) { index ->
                    val x = index * size.width / 27
                    drawLine(colors.text, Offset(x, 0f), Offset(x, size.height),
                        strokeWidth = if ((seed ushr index) and 1 == 1) 2.dp.toPx() else 1.dp.toPx())
                }
            }
            TvCaption("#${card.id.hashCode().toUInt().toString(16).uppercase()}")
        }
    }
}
