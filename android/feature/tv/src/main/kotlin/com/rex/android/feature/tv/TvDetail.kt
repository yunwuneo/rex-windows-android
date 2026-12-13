@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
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
import com.rex.android.core.player.formatPlaybackTime
import com.rex.android.feature.shared.*
import java.time.LocalDate
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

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
        card.person != null || card.script?.type.equals("person", true) || card.item?.itemType.equals("Person", true) ->
            TvPerson(card)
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
        value = UiState(loading = true)
        value = tvRequest { workspace.core.item(route.catalogId, route.itemId) }
    }
    val media = result.data
    if (media != null) {
        TvDetail(media.toCard(), targets)
    } else {
        TvPage {
            item {
                TvTitle(route.card.title, page = true)
                TvCaption(result.error?.message ?: stringResource(R.string.tv_loading), Modifier.padding(vertical = 12.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (result.error != null) {
                        TvButton(stringResource(R.string.tv_retry), { attempt++ }, id = "detail-loading")
                    }
                    TvButton(stringResource(R.string.tv_back), workspace::pop, id = "saved-back")
                }
            }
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
    val loaded = state.data?.takeIf { it.item.id == seed.id && it.item.catalogId == seed.catalogId }
    val item = loaded?.item ?: seed
    val series = item.itemType.equals("Series", true)
    val seasons = remember(loaded?.seasons) {
        loaded?.seasons.orEmpty().sortedBy { if (it.indexNumber == 0) Int.MAX_VALUE else it.indexNumber ?: 1 }
    }
    var requestedSeason by rememberSaveable { mutableStateOf<String?>(null) }
    val season = requestedSeason ?: loaded?.season
    val waitingForSeason = requestedSeason != null && requestedSeason != loaded?.season
    val episodes = remember(loaded?.episodes) { loaded?.episodes.orEmpty().distinctBy { it.id } }
    val target = if (series) episodes.playbackEpisode() else item.takeUnless { it.isFolder }
    val supportsPlayback = series || target != null
    val resume = target?.isInProgress == true
    val remaining = target?.let {
        (it.runTimeTicks?.raw ?: 0L) - (it.userData?.playbackPositionTicks?.raw ?: 0L)
    }?.takeIf { resume && it > 0L }
    val initialSources = loaded?.sources.orEmpty().ifEmpty { item.mediaSources }
    val sourceCode = loaded?.sourceError?.error?.code ?: loaded?.sourceError?.data?.errorCode
    val missing = target?.id == item.id && sourceCode.orEmpty().isMissingShare()
    val sourceError = loaded?.sourceError?.error?.message
    var sourceTarget by remember { mutableStateOf<MediaItem?>(null) }
    var sourceOwner by rememberSaveable { mutableStateOf<String?>(null) }
    var selectedSource by rememberSaveable { mutableStateOf<String?>(null) }
    var showMore by remember { mutableStateOf(false) }
    var showSynopsis by remember { mutableStateOf(false) }
    var episodeOptions by remember { mutableStateOf<MediaItem?>(null) }
    var restore by remember { mutableStateOf<String?>(null) }
    val episodeJump = remember { FocusRequester() }
    var ticket by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    val reduced = LocalRexReducedMotion.current
    val added = stringResource(R.string.tv_added_watchlist)
    val removed = stringResource(R.string.tv_watchlist_removed)
    val subscribed = stringResource(R.string.tv_browse_subscribed)
    var watchlisted by remember(item.id, item.userData?.isWatchlisted) { mutableStateOf(item.userData?.isWatchlisted == true) }
    var favorite by remember(item.id, item.userData?.isFavorite) { mutableStateOf(item.userData?.isFavorite == true) }
    var played by remember(item.id, item.userData?.played) { mutableStateOf(item.userData?.played == true) }
    var writing by remember { mutableStateOf(false) }
    fun load() = vm.detail(seed.catalogId, seed.id, requestedSeason)
    fun play(choice: MediaItem, restart: Boolean = false, source: String? = selectedSource.takeIf { sourceOwner == choice.id }) {
        if (choice.isFolder || choice.unaired) return
        playback.catalog(choice, source, restart, episodes)
    }
    fun set(flag: UserMediaFlag, value: Boolean) {
        if (writing) return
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
                    showMore = false
                    restore = "detail-more"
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
    LaunchedEffect(seed.id, seed.catalogId, requestedSeason) { load() }
    DetailInitialFocus(targets, "detail-play")
    LaunchedEffect(restore) {
        restore?.let {
            withFrameNanos { }
            targets.request(it)
            restore = null
        }
    }
    Box(Modifier.fillMaxSize()) {
        TvPage {
            item("hero") {
                val minutes = item.runTimeTicks?.raw?.takeIf { it > 0L }?.div(600_000_000)?.coerceAtLeast(1)
                val metadata = listOfNotNull(item.productionYear?.toString(),
                    minutes?.let { stringResource(R.string.tv_browse_runtime, it) },
                    item.communityRating?.takeIf { it > 0 }?.let { "★ %.1f".format(it) },
                    item.genres.takeIf { it.isNotEmpty() }?.joinToString(" / "))
                DetailHero(item.name, item.images.logoUrl, metadata, item.overview) {
                    val primary = when {
                        missing -> R.string.tv_bind_smb
                        !supportsPlayback -> R.string.tv_back
                        series && state.error != null && target == null -> R.string.tv_retry
                        series && target == null && (state.loading || loaded == null) -> R.string.tv_loading
                        target?.unaired == true || target == null && episodes.isNotEmpty() && episodes.all { it.unaired } ->
                            R.string.tv_unaired
                        target == null -> R.string.tv_browse_no_episodes
                        resume -> R.string.tv_resume
                        else -> R.string.tv_play
                    }
                    TvButton(stringResource(primary), {
                        when {
                            missing -> workspace.openLibraries()
                            !supportsPlayback -> workspace.pop()
                            target != null -> play(target)
                            state.error != null -> load()
                        }
                    }, Modifier.widthIn(min = 144.dp), "detail-play", selected = true)
                    if (series && (seasons.isNotEmpty() || episodes.isNotEmpty())) {
                        TvButton(stringResource(R.string.tv_browse_choose_episode), { episodeJump.tryFocus() }, id = "detail-episodes")
                    } else if (target != null && !target.unaired) {
                        TvButton(stringResource(R.string.tv_sources), { sourceTarget = target }, id = "detail-source")
                    }
                    TvButton(stringResource(R.string.tv_browse_more), { showMore = true }, id = "detail-more")
                }
                val secondary = when {
                    series && target != null -> listOfNotNull(target.toCard().episodeCardSubtitle(), target.name,
                        remaining?.let { stringResource(R.string.tv_remaining, formatPlaybackTime(it / 10_000)) }).joinToString(" · ")
                    remaining != null -> stringResource(R.string.tv_remaining, formatPlaybackTime(remaining / 10_000))
                    else -> (initialSources.firstOrNull { sourceOwner == item.id && it.id == selectedSource }
                        ?: initialSources.firstOrNull())?.tvLabel()
                }
                secondary?.let { TvCaption(it, Modifier.padding(top = 8.dp), lines = 1) }
                val error = state.error?.message ?: sourceError
                if (error != null && !missing) {
                    TvNotice(error, stringResource(R.string.tv_retry), ::load, "detail-retry")
                }
            }
            if (series) item("episode-browser") {
                val seasonChoices = seasons.map {
                    DetailSeason(it.id, if (it.indexNumber == 0) stringResource(R.string.tv_specials) else it.name)
                }
                val shownEpisodes = if (waitingForSeason) emptyList() else episodes
                val seasonNumber = seasons.firstOrNull { it.id == season }?.indexNumber
                val chosenSeason = seasonChoices.firstOrNull { it.id == season }
                DetailEpisodes(
                    episodeJump, "detail", seasonChoices, chosenSeason, shownEpisodes.map { it.toCard() }, seasonNumber,
                    loading = (waitingForSeason || loaded == null) && state.error == null,
                    error = state.error?.message.takeIf { waitingForSeason || loaded == null },
                    retry = ::load,
                    changeSeason = { requestedSeason = it },
                    play = { episode ->
                        val choice = requireNotNull(episode.item)
                        if (choice.unaired) episodeOptions = choice else play(choice)
                    },
                    options = { episodeOptions = requireNotNull(it.item) },
                )
            }
            if (item.people.isNotEmpty()) item("cast") {
                TvTitle(stringResource(R.string.tv_cast))
                TvCardRail(item.people.map { it.toCard(item.catalogId) }, "cast", person = true, choose = workspace::open)
            }
            if (!loaded?.related.isNullOrEmpty()) item("similar") {
                TvTitle(stringResource(R.string.tv_similar))
                TvCardRail(loaded.related.map { it.toCard() }, "similar", choose = workspace::open)
            }
        }
        if (ticket > 0) key(ticket) { TvTicket(card, Modifier.align(Alignment.BottomEnd).padding(16.dp)) }
    }
    if (showMore && sourceTarget == null && !showSynopsis) {
        TvDialog(stringResource(R.string.tv_more), { showMore = false; restore = "detail-more" }) {
            DetailFlags("detail", watchlisted, favorite, played, ::set)
            if (series && workspace.environmentId != null) {
                TvButton(stringResource(R.string.tv_browse_subscribe), {
                    workspace.environmentId?.let {
                        vm.subscribe(it, card) {
                            showMore = false
                            restore = "detail-more"
                            workspace.notice = TvNoticeMessage(subscribed)
                        }
                    }
                }, Modifier.fillMaxWidth(), "detail-subscribe")
            }
            if (!item.overview.isNullOrBlank()) {
                TvButton(stringResource(R.string.tv_browse_synopsis), { showSynopsis = true },
                    Modifier.fillMaxWidth(), "detail-synopsis")
            }
            if (series && target != null && !target.unaired) {
                TvButton(stringResource(R.string.tv_sources), { sourceTarget = target },
                    Modifier.fillMaxWidth(), "detail-series-source")
            }
        }
    }
    if (showSynopsis) TvDialog(item.name, { showSynopsis = false }) { TvText(item.overview.orEmpty()) }
    episodeOptions?.takeIf { sourceTarget == null }?.let { episode ->
        val close = { episodeOptions = null }
        TvDialog(episode.name, close) {
            if (episode.unaired) {
                TvCaption(stringResource(R.string.tv_unaired))
            } else {
                TvButton(stringResource(if (episode.isInProgress) R.string.tv_resume else R.string.tv_play),
                    { close(); play(episode) }, Modifier.fillMaxWidth(), "episode-play")
                TvButton(stringResource(R.string.tv_restart), { close(); play(episode, true) },
                    Modifier.fillMaxWidth(), "episode-restart")
                TvButton(stringResource(R.string.tv_sources), { sourceTarget = episode },
                    Modifier.fillMaxWidth(), "episode-source")
                val seen = episode.userData?.played == true
                TvButton(stringResource(flagLabel(UserMediaFlag.PLAYED, seen)), {
                    close()
                    scope.launch {
                        val error = tvRequest { vm.toggle(episode, UserMediaFlag.PLAYED, !seen) }.error
                        if (error != null) workspace.notice = TvNoticeMessage(error.message) else load()
                    }
                }, Modifier.fillMaxWidth(), "episode-watched")
            }
            episode.overview?.takeIf { it.isNotBlank() }?.let { TvText(it) }
        }
    }
    sourceTarget?.let { choice ->
        val choices = if (choice.id == item.id) initialSources else emptyList()
        val close = {
            sourceTarget = null
            if (!showMore && episodeOptions == null) restore = "detail-source"
        }
        TvCatalogSources(choice, choices, missing && choice.id == item.id,
            selectedSource.takeIf { sourceOwner == choice.id }, close, workspace::openLibraries,
            restart = { sourceTarget = null; episodeOptions = null; showMore = false; play(choice, true) },
            play = {
                sourceOwner = choice.id
                selectedSource = it
                sourceTarget = null
                episodeOptions = null
                showMore = false
                play(choice, source = it)
            })
    }
}

@Composable
private fun TvCatalogSources(
    target: MediaItem,
    initial: List<MediaSource>,
    missing: Boolean,
    selected: String?,
    close: () -> Unit,
    bindShare: () -> Unit,
    restart: () -> Unit,
    play: (String) -> Unit,
) {
    val workspace = LocalTvWorkspace.current
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    val sources by produceState(UiState<PlaybackInfo>(loading = initial.isEmpty()), target.id, initial, attempt) {
        value = if (initial.isNotEmpty()) UiState(PlaybackInfo(initial))
        else {
            value = UiState(loading = true)
            tvRequest { workspace.core.playbackInfo(target.catalogId, target.id) }
        }
    }
    val shareMissing = missing || (sources.error?.code ?: sources.data?.errorCode).orEmpty().isMissingShare()
    val available = sources.data?.mediaSources.orEmpty()
    val firstSource = remember { FocusRequester() }
    TvDialog(stringResource(R.string.tv_sources), close) {
        if (shareMissing) {
            TvButton(stringResource(R.string.tv_bind_smb), { close(); bindShare() },
                Modifier.fillMaxWidth().focusRequester(firstSource))
        }
        if (sources.loading) TvCaption(stringResource(R.string.tv_loading))
        if (!sources.loading && available.isEmpty() && !shareMissing) {
            TvCaption(sources.error?.message?.takeIf { it.isNotBlank() } ?: stringResource(R.string.tv_no_sources))
            TvButton(stringResource(R.string.tv_retry), { attempt++ }, Modifier.fillMaxWidth().focusRequester(firstSource),
                "detail-source-retry")
        }
        available.groupBy { it.originDrive ?: it.protocol }.forEach { (provider, options) ->
            if (!provider.isNullOrBlank()) TvTitle(provider)
            options.forEach { option ->
                val modifier = Modifier.fillMaxWidth().then(
                    if (!shareMissing && option === available.firstOrNull()) Modifier.focusRequester(firstSource) else Modifier,
                )
                TvButton(option.tvLabel(), { play(option.id) }, modifier, "source:${option.id}",
                    selected = selected == option.id)
            }
        }
        if (!shareMissing && !sources.loading) {
            TvButton(stringResource(R.string.tv_restart), restart, Modifier.fillMaxWidth(), "detail-restart")
        }
        LaunchedEffect(sources.loading) {
            if (!sources.loading) {
                withFrameNanos { }
                firstSource.tryFocus()
            }
        }
    }
}

private val MediaItem.unaired get() = itemType.equals("Episode", true) &&
    premiereDate?.take(10)?.let { runCatching { LocalDate.parse(it).isAfter(LocalDate.now()) }.getOrDefault(false) } == true

private val MediaItem.isInProgress get() = userData?.played != true && (userData?.playbackPositionTicks?.raw ?: 0L) > 0L

private fun List<MediaItem>.playbackEpisode(): MediaItem? {
    val playable = filter { !it.unaired && !it.isFolder }
    return playable.firstOrNull { it.isInProgress }
        ?: playable.firstOrNull { it.userData?.played != true }
        ?: playable.firstOrNull()
}

internal fun String.isMissingShare() = contains("share_missing", true) || contains("shareMissing", true)

internal fun MediaSource.tvLabel(): String = listOfNotNull(name ?: originFileName ?: id,
    mediaStreams.firstOrNull { it.kind.equals("video", true) }?.let { stream ->
        listOfNotNull(stream.height?.let { "${it}p" }, stream.videoRangeType, stream.codec?.uppercase()).joinToString(" · ")
    }?.takeIf { it.isNotBlank() }, container?.uppercase()).joinToString(" · ")

@Composable
private fun DetailHero(
    title: String,
    logo: String?,
    metadata: List<String>,
    overview: String?,
    actions: @Composable RowScope.() -> Unit,
) {
    Column(Modifier.heightIn(min = 310.dp).padding(horizontal = 8.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.Bottom) {
        Box(Modifier.widthIn(max = 560.dp)) {
            DetailTitle(title, logo, 360.dp, 78.dp) {
                TvText(title, style = LocalRexTypography.current.hero, lines = 2)
            }
        }
        if (metadata.isNotEmpty()) {
            TvCaption(metadata.joinToString(" · "), Modifier.widthIn(max = 560.dp).padding(top = 8.dp), lines = 2)
        }
        overview?.takeIf { it.isNotBlank() }?.let {
            TvText(it, Modifier.widthIn(max = 560.dp).padding(top = 10.dp), lines = 2)
        }
        Row(Modifier.fillMaxWidth().padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically, content = actions)
    }
}

@Composable
private fun DetailInitialFocus(targets: TvFocusTargets, id: String) {
    val workspace = LocalTvWorkspace.current
    val entry = workspace.entry.token
    val needsFocus = remember(entry) {
        workspace.focus.target(entry) in listOf(null, "detail-loading", "saved-back")
    }
    LaunchedEffect(entry, id) {
        if (needsFocus) {
            withFrameNanos { }
            val current = workspace.focus.target(entry)
            if (current in listOf(null, "detail-loading", "saved-back", id)) targets.request(id)
        }
    }
}

private fun flagLabel(flag: UserMediaFlag, selected: Boolean): Int = when (flag) {
    UserMediaFlag.WATCHLIST -> if (selected) R.string.tv_browse_toggle_watchlist_remove else R.string.tv_browse_toggle_watchlist_add
    UserMediaFlag.FAVORITE -> if (selected) R.string.tv_browse_toggle_favorite_remove else R.string.tv_browse_toggle_favorite_add
    UserMediaFlag.PLAYED -> if (selected) R.string.tv_browse_toggle_watched_remove else R.string.tv_browse_toggle_watched_add
}

@Composable
private fun DetailFlags(
    prefix: String,
    watchlisted: Boolean,
    favorite: Boolean,
    played: Boolean,
    set: (UserMediaFlag, Boolean) -> Unit,
) {
    listOf(UserMediaFlag.WATCHLIST to watchlisted, UserMediaFlag.FAVORITE to favorite, UserMediaFlag.PLAYED to played)
        .forEach { (flag, enabled) ->
            TvButton(stringResource(flagLabel(flag, enabled)), { set(flag, !enabled) }, Modifier.fillMaxWidth(),
                "$prefix:$flag", selected = enabled)
        }
}

private data class DetailSeason(val id: String, val title: String)

@Composable
private fun DetailEpisodes(
    areaFocus: FocusRequester,
    prefix: String,
    seasons: List<DetailSeason>,
    selectedSeason: DetailSeason?,
    episodes: List<FeedCard>,
    seasonNumber: Int?,
    loading: Boolean,
    error: String?,
    retry: () -> Unit,
    changeSeason: (String) -> Unit,
    play: (FeedCard) -> Unit,
    options: (FeedCard) -> Unit,
) {
    val workspace = LocalTvWorkspace.current
    val targets = LocalTvFocus.current
    val seasonFocus = remember { FocusRequester() }
    val episodeFocus = remember { FocusRequester() }
    val entry = workspace.entry.token
    var pendingSeason by remember { mutableStateOf<String?>(null) }
    var episodesFocused by remember { mutableStateOf(false) }
    var activeEpisode by rememberSaveable { mutableStateOf<String?>(null) }
    val episode = episodes.firstOrNull { it.focusId == activeEpisode } ?: episodes.firstOrNull()

    fun returnToSeason() {
        pendingSeason = null
        if (selectedSeason != null) {
            if (targets?.request("$prefix-season:${selectedSeason.id}") != true) seasonFocus.tryFocus()
        } else {
            targets?.request("$prefix-episodes")
        }
    }
    BackHandler(enabled = episodesFocused) { returnToSeason() }
    LaunchedEffect(pendingSeason, selectedSeason?.id, loading, error, episodes.isNotEmpty()) {
        val pending = pendingSeason ?: return@LaunchedEffect
        if (pending != selectedSeason?.id || loading) return@LaunchedEffect
        if (error == null && episodes.isNotEmpty() && workspace.focus.target(entry) == "$prefix-season:$pending") {
            withFrameNanos { }
            episodeFocus.tryFocus()
        }
        pendingSeason = null
    }
    Column(Modifier.fillMaxWidth().focusRequester(areaFocus).focusGroup()) {
        if (seasons.isNotEmpty()) {
            TvTitle(stringResource(R.string.tv_seasons))
            TvRail(seasons.size, Modifier.focusRequester(seasonFocus), key = { seasons[it].id }) { index, edge ->
                val season = seasons[index]
                TvButton(season.title, {
                    if (selectedSeason?.id == season.id && error != null) retry()
                    else if (selectedSeason?.id != season.id) changeSeason(season.id)
                    pendingSeason = season.id
                }, edge, "$prefix-season:${season.id}", selected = selectedSeason?.id == season.id)
            }
        }
        Column(Modifier.fillMaxWidth().focusRequester(episodeFocus).onFocusChanged { episodesFocused = it.hasFocus }
            .focusGroup()) {
            TvTitle(selectedSeason?.let { "${it.title} · ${stringResource(R.string.tv_episodes)}" }
                ?: stringResource(R.string.tv_episodes))
            when {
                loading -> TvCaption(stringResource(R.string.tv_loading), Modifier.padding(vertical = 12.dp))
                error != null -> TvNotice(error, stringResource(R.string.tv_retry), retry, "$prefix-episode-retry")
                episodes.isEmpty() -> TvCaption(stringResource(R.string.tv_browse_no_episodes), Modifier.padding(vertical = 12.dp))
                else -> {
                    TvRail(episodes.size, key = { episodes[it].focusId }) { index, edge ->
                        val card = episodes[index]
                        val subtitle = listOfNotNull(card.seasonEpisodeSubtitle(seasonNumber),
                            stringResource(R.string.tv_unaired).takeIf { card.item?.unaired == true }).joinToString(" · ")
                        TvMediaCard(card, "$prefix-episode:${card.focusId}", edge.onFocusChanged {
                            if (it.isFocused) activeEpisode = card.focusId
                        }, width = 236.dp, height = 133.dp, wide = true, progress = true,
                            subtitle = subtitle, onLongClick = { options(card) }) { play(card) }
                    }
                    if (episode != null) {
                        Row(Modifier.padding(start = 10.dp, bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalAlignment = Alignment.CenterVertically) {
                            TvButton(stringResource(R.string.tv_browse_episode_options), { options(episode) },
                                id = "$prefix-episode-options")
                            TvCaption(episode.title, Modifier.widthIn(max = 440.dp), lines = 1)
                        }
                    }
                }
            }
        }
    }
}

private data class ScriptSources(val media: ScriptMedia, val picker: Boolean, val attempt: Int = 0)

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
    val units = remember(item) { item.children("episodeItems") + item.children("episodes") + item.children("seasons") }
    val seasons = remember(units) {
        units.filter { it.type.equals("season", true) || it.children("episodeItems").isNotEmpty() ||
            it.children("episodes").isNotEmpty() }.distinctBy { it.id }
    }
    var selectedSeason by rememberSaveable { mutableStateOf<String?>(null) }
    val season = seasons.firstOrNull { it.id == selectedSeason } ?: seasons.firstOrNull()
    val episodes = remember(units, season) {
        (if (season == null) units else season.children("episodeItems") + season.children("episodes")).distinctBy { it.id }
    }
    val target = episodes.firstOrNull() ?: item
    val hasEpisodes = units.isNotEmpty() || item.type.equals("tv", true) || item.type.equals("series", true)
    var showMore by remember { mutableStateOf(false) }
    var showSynopsis by remember { mutableStateOf(false) }
    var episodeOptions by remember { mutableStateOf<ScriptMedia?>(null) }
    var sources by remember { mutableStateOf<ScriptSources?>(null) }
    var sourceList by remember { mutableStateOf(UiState<List<JsonObject>>()) }
    var restore by remember { mutableStateOf<String?>(null) }
    val episodeJump = remember { FocusRequester() }
    val scope = rememberCoroutineScope()
    var ticket by remember { mutableIntStateOf(0) }
    var writing by remember { mutableStateOf(false) }
    val reduced = LocalRexReducedMotion.current
    val added = stringResource(R.string.tv_added_watchlist)
    val removed = stringResource(R.string.tv_watchlist_removed)
    val unavailableTrailer = stringResource(R.string.tv_trailer_unavailable)
    val recorded = flags[workspace.environmentId].orEmpty().firstOrNull { it.installId == item.installId && it.id == item.id }
    fun prepare(choice: ScriptMedia, picker: Boolean) {
        sourceList = UiState(loading = true)
        sources = ScriptSources(choice, picker)
    }
    fun set(flag: UserMediaFlag, selected: Boolean) {
        val id = workspace.environmentId ?: return
        if (writing) return
        writing = true
        scope.launch {
            val error = tvRequest { workspace.scriptWatch.toggle(id, item, flag, selected) }.error
            writing = false
            if (error != null) workspace.notice = TvNoticeMessage(error.message)
            else if (flag == UserMediaFlag.WATCHLIST) {
                if (selected && !reduced) ticket++
                showMore = false
                restore = "script-more"
                workspace.notice = TvNoticeMessage(if (selected) added else removed,
                    undo = { workspace.scriptWatch.toggle(id, item, flag, !selected) })
            }
        }
    }
    LaunchedEffect(seed, locale) { vm.detail(seed, locale) }
    DetailInitialFocus(targets, "script-play")
    LaunchedEffect(restore) {
        restore?.let {
            withFrameNanos { }
            targets.request(it)
            restore = null
        }
    }
    LaunchedEffect(sources, locale) {
        val request = sources ?: return@LaunchedEffect
        val result = tvRequest { vm.streams(request.media, locale).filter { it.string("candidateId") != null } }
        if (sources != request) return@LaunchedEffect
        val candidates = result.data.orEmpty()
        if (!request.picker && candidates.isNotEmpty()) {
            sources = null
            playback.script(ScriptPlaybackSelection(
                request.media, candidates, candidates.first().string("candidateId").orEmpty(), episodes, locale,
            ))
        } else sourceList = result
    }
    Box(Modifier.fillMaxSize()) {
        TvPage {
            item("hero") {
                val metadata = listOfNotNull(item.year, item.rating?.takeIf { it > 0 }?.let { "★ %.1f".format(it) })
                DetailHero(item.title, null, metadata, item.overview) {
                    TvButton(stringResource(R.string.tv_play), { prepare(target, false) }, Modifier.widthIn(min = 144.dp),
                        "script-play", selected = true)
                    if (seasons.isNotEmpty() || episodes.isNotEmpty()) {
                        TvButton(stringResource(R.string.tv_browse_choose_episode), { episodeJump.tryFocus() }, id = "script-episodes")
                    } else {
                        TvButton(stringResource(R.string.tv_sources), { prepare(target, true) }, id = "script-source")
                    }
                    TvButton(stringResource(R.string.tv_browse_more), { showMore = true }, id = "script-more")
                }
                state.error?.let {
                    TvNotice(it.message, stringResource(R.string.tv_retry), { vm.detail(seed, locale) }, "script-retry")
                }
            }
            if (hasEpisodes) item("episode-browser") {
                val seasonChoices = seasons.map { DetailSeason(it.id, it.title) }
                DetailEpisodes(
                    episodeJump, "script", seasonChoices, seasonChoices.firstOrNull { it.id == season?.id },
                    episodes.map { it.toCard() }, season?.value?.string("season")?.toIntOrNull(),
                    loading = episodes.isEmpty() && state.loading, error = state.error?.message.takeIf { episodes.isEmpty() },
                    retry = { vm.detail(seed, locale) }, changeSeason = { selectedSeason = it },
                    play = { prepare(requireNotNull(it.script), false) },
                    options = { episodeOptions = requireNotNull(it.script) },
                )
            }
            val cast = (item.children("peoples") + item.children("cast")).map { person ->
                val card = person.toCard()
                card.copy(
                    poster = normalizeExternalImageUri(person.value.string("avatar")) ?: card.poster,
                    subtitle = person.value.string("role"),
                    script = person.copy(value = JsonObject(person.value + ("mediaType" to JsonPrimitive("person")))),
                )
            }.distinctBy { it.focusId }
            val related = (item.children("relatedItems") + item.children("similar")).map { it.toCard() }.distinctBy { it.focusId }
            if (cast.isNotEmpty()) item("cast") {
                TvTitle(stringResource(R.string.tv_cast))
                TvCardRail(cast, "script-cast", person = true, choose = workspace::open)
            }
            val trailers = (item.children("trailers").mapNotNull { it.value.string("videoUrl") } +
                (item.value["trailerUrls"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.content })
                .distinct().map(Uri::parse).filter { it.scheme == "https" && it.userInfo == null && !it.host.isNullOrBlank() }
            if (trailers.isNotEmpty()) item("trailers") {
                val title = stringResource(R.string.tv_trailers)
                TvTitle(title)
                TvRail(trailers.size, key = { trailers[it].toString() }) { index, edge ->
                    TvButton("$title ${index + 1}", {
                        val intent = Intent(Intent.ACTION_VIEW, trailers[index])
                        if (!launchTvOptionalActivity(true) { context.startActivity(intent) }) {
                            workspace.notice = TvNoticeMessage(unavailableTrailer)
                        }
                    }, edge, "script-trailer:$index")
                }
            }
            if (related.isNotEmpty()) item("similar") {
                TvTitle(stringResource(R.string.tv_similar))
                TvCardRail(related, "script-similar", choose = workspace::open)
            }
        }
        if (ticket > 0) key(ticket) { TvTicket(item.toCard(), Modifier.align(Alignment.BottomEnd).padding(16.dp)) }
    }
    if (showMore && sources == null && !showSynopsis) {
        val selected = recorded?.flags.orEmpty()
        TvDialog(stringResource(R.string.tv_more), { showMore = false; restore = "script-more" }) {
            if (workspace.environmentId != null) {
                DetailFlags("script", UserMediaFlag.WATCHLIST in selected, UserMediaFlag.FAVORITE in selected,
                    UserMediaFlag.PLAYED in selected, ::set)
            }
            item.overview?.takeIf { it.isNotBlank() }?.let {
                TvButton(stringResource(R.string.tv_browse_synopsis), { showSynopsis = true },
                    Modifier.fillMaxWidth(), "script-synopsis")
            }
            if (hasEpisodes) {
                TvButton(stringResource(R.string.tv_sources), { prepare(target, true) },
                    Modifier.fillMaxWidth(), "script-series-source")
            }
        }
    }
    if (showSynopsis) TvDialog(item.title, { showSynopsis = false }) { TvText(item.overview.orEmpty()) }
    episodeOptions?.takeIf { sources == null }?.let { episode ->
        TvDialog(episode.title, { episodeOptions = null }) {
            TvButton(stringResource(R.string.tv_play), { prepare(episode, false) }, Modifier.fillMaxWidth(), "script-episode-play")
            TvButton(stringResource(R.string.tv_sources), { prepare(episode, true) }, Modifier.fillMaxWidth(), "script-episode-source")
            episode.overview?.takeIf { it.isNotBlank() }?.let { TvText(it) }
        }
    }
    sources?.let { request ->
        val firstSource = remember { FocusRequester() }
        TvDialog(stringResource(R.string.tv_sources), { sources = null }) {
            val options = sourceList.data.orEmpty()
            if (sourceList.loading) TvCaption(stringResource(R.string.tv_loading))
            else if (options.isEmpty()) {
                TvCaption(sourceList.error?.message ?: stringResource(R.string.tv_no_sources))
                TvButton(stringResource(R.string.tv_retry), {
                    sourceList = UiState(loading = true)
                    sources = request.copy(attempt = request.attempt + 1)
                }, Modifier.fillMaxWidth().focusRequester(firstSource), "script-source-retry")
            }
            options.forEachIndexed { index, option ->
                val candidate = option.string("candidateId") ?: return@forEachIndexed
                val modifier = Modifier.fillMaxWidth().then(if (index == 0) Modifier.focusRequester(firstSource) else Modifier)
                TvButton(option.string("title") ?: option.string("name") ?: candidate, {
                    sources = null
                    episodeOptions = null
                    showMore = false
                    playback.script(ScriptPlaybackSelection(request.media, options, candidate, episodes, locale))
                }, modifier, candidate)
            }
            LaunchedEffect(sourceList.loading) {
                if (!sourceList.loading) {
                    withFrameNanos { }
                    firstSource.tryFocus()
                }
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
    val scriptState by scriptVm.state.collectAsState()
    val id = card.person?.id ?: card.item?.id
    val catalog = card.personCatalog ?: card.item?.catalogId
    val locale = LocalTvLocale.current
    val script = scriptState.data?.takeIf { it.id == card.script?.id && it.installId == card.script?.installId } ?: card.script
    val biography = script?.overview ?: state.data?.person?.string("overview") ?: card.overview
    var showBiography by remember { mutableStateOf(false) }
    fun load() {
        if (id != null && catalog != null) vm.detail(catalog, id)
        card.script?.let { scriptVm.detail(it, locale) }
    }
    LaunchedEffect(id, catalog, card.script, locale) { load() }
    TvPage {
        item("person") {
            Row(Modifier.padding(8.dp), horizontalArrangement = Arrangement.spacedBy(22.dp), verticalAlignment = Alignment.CenterVertically) {
                TvArtwork(card.poster, Modifier.size(112.dp).clip(CircleShape))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    TvText(card.title, style = LocalRexTypography.current.hero, lines = 2)
                    card.localizedSubtitle()?.let { TvCaption(it) }
                    biography?.let { TvText(it, lines = 3) }
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        TvButton(stringResource(R.string.tv_back), workspace::pop, id = "person-back")
                        if (!biography.isNullOrBlank()) {
                            TvButton(stringResource(R.string.tv_browse_synopsis), { showBiography = true }, id = "person-biography")
                        }
                    }
                }
            }
        }
        val error = state.error ?: scriptState.error
        if (error != null) item("person-error") {
            TvNotice(error.message, stringResource(R.string.tv_retry), ::load, "person-retry")
        }
        val credits = (state.data?.credits.orEmpty().map { it.toCard() } +
            (script?.children("credits").orEmpty() + script?.children("relatedItems").orEmpty()).map { it.toCard() })
            .distinctBy { it.focusId }
        item("person-credits") {
            TvTitle(stringResource(R.string.tv_credits))
            when {
                credits.isNotEmpty() -> TvCardRail(credits, "credits", choose = workspace::open)
                state.loading || scriptState.loading -> TvCaption(stringResource(R.string.tv_loading))
                error == null -> TvCaption(stringResource(R.string.tv_browse_no_credits))
            }
        }
    }
    if (showBiography) TvDialog(card.title, { showBiography = false }) { TvText(biography.orEmpty()) }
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
