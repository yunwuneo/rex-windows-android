package com.rex.android.feature.mobile

import com.rex.android.core.model.normalizeExternalImageUri
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import coil3.BitmapImage
import coil3.imageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexAppError
import com.rex.android.feature.shared.*
import java.time.LocalDate
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun MediaDetailScreen(card: FeedCard, environment: ViewingEnvironment?) {
    val workspace = LocalWorkspace.current
    val detail by workspace.detail.state.collectAsState()
    val script by workspace.scriptDetail.state.collectAsState()
    val locale = LocalLocale.current
    val item = card.item
    val scriptItem = card.script
    val loaded = item?.let { target -> detail.data?.takeIf { it.item.id == target.id && it.item.catalogId == target.catalogId } }
    val media = loaded?.item ?: item
    val loadedScript = scriptItem?.let { target ->
        script.data?.takeIf { it.id == target.id && it.installId == target.installId } ?: target
    }
    val shown = media?.toCard() ?: loadedScript?.toCard() ?: card
    val play = LocalPlay.current
    val context = LocalContext.current
    val snackbar = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val colors = LocalRexColors.current
    val motionReduced = LocalRexReducedMotion.current
    val list = rememberLazyListState()
    val collapsed by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 170 } }
    val band = LocalBand.current
    val spacing = LocalRexSpacing.current
    val watchAdded = stringResource(R.string.watchlist_added)
    val watchRemoved = stringResource(R.string.watchlist_removed)
    val undo = stringResource(R.string.undo)
    var overview by remember { mutableStateOf(false) }
    var overflows by remember { mutableStateOf(false) }
    var sourcePicker by remember { mutableStateOf(false) }
    var selectedSource by remember { mutableStateOf<String?>(null) }
    var confirmWatched by remember { mutableStateOf(false) }
    var reminders by remember { mutableStateOf(false) }
    var scriptSources by remember { mutableStateOf<UiState<List<JsonObject>>?>(null) }
    var streamItem by remember { mutableStateOf<ScriptMedia?>(null) }
    var resolving by remember { mutableStateOf<Job?>(null) }
    var watchOverride by remember(media?.id) { mutableStateOf<Boolean?>(null) }
    var ticket by remember { mutableIntStateOf(0) }
    var watchVersion by remember { mutableIntStateOf(0) }
    var writingWatch by remember { mutableStateOf(false) }
    val scriptRecords by workspace.scriptWatch.records.collectAsState()
    val scriptFlags = scriptItem?.let { targetScript ->
        scriptRecords[environment?.id].orEmpty().firstOrNull {
            it.id == targetScript.id && it.installId == targetScript.installId
        }?.flags
    }.orEmpty()
    val watchlisted = watchOverride ?: (media?.userData?.isWatchlisted == true || UserMediaFlag.WATCHLIST in scriptFlags)
    val favorited = media?.userData?.isFavorite == true || UserMediaFlag.FAVORITE in scriptFlags
    val watched = media?.userData?.played == true || UserMediaFlag.PLAYED in scriptFlags
    val seasons = loaded?.seasons.orEmpty()
    val episodes = loaded?.episodes.orEmpty()
    val sourceEntries = loaded?.sources ?: media?.mediaSources.orEmpty()
    val selected = sourceEntries.firstOrNull { it.id == selectedSource } ?: sourceEntries.firstOrNull()
    val sourceCheck by produceState(UiState<Unit>(), media?.id, selected?.id) {
        value = UiState()
        if (media != null && selected?.isSmb == true) {
            value = viewRequest { workspace.core.preflightSmbSource(media.catalogId, media.id, selected.id) }
        }
    }
    val bindRequired = sourceCheck.error?.code?.contains("share", true) == true
    val series = media?.itemType.equals("Series", true)
    val canSubscribe = series || (loadedScript ?: scriptItem)?.type.equals("tv", true)
    var subscriptionRevision by remember(shown.id, environment?.id) { mutableIntStateOf(0) }
    var reminderRevision by remember(media?.id, media?.catalogId) { mutableIntStateOf(0) }
    val subscriptionId by key(environment?.id, shown.item?.catalogId, shown.script?.installId, shown.id) {
        produceState<String?>(null, canSubscribe, subscriptionRevision) {
            value = if (environment != null && canSubscribe) {
                try {
                    workspace.core.subscriptions(environment.id).firstOrNull {
                        it.externalId == shown.id && it.catalogId == shown.item?.catalogId && it.installId == shown.script?.installId
                    }?.id
                } catch (_: RexAppError) {
                    null
                }
            } else null
        }
    }
    val reminderIds by key(media?.catalogId, media?.id) {
        produceState(emptyList<String>(), series, reminderRevision) {
            value = if (media != null && series) {
                try {
                    workspace.core.reminders().filter {
                        it.catalogId == media.catalogId && it.itemId == media.id && it.status == "pending"
                    }.map { it.id }
                } catch (_: RexAppError) {
                    emptyList()
                }
            } else emptyList()
        }
    }
    val target = if (series) episodes.firstOrNull { (it.userData?.playbackPositionTicks?.raw ?: 0L) > 0 }
        ?: episodes.firstOrNull { it.userData?.played != true } ?: episodes.firstOrNull() else media
    val upcoming = media?.premiereDate?.take(10)?.let { runCatching { LocalDate.parse(it).isAfter(LocalDate.now()) }.getOrDefault(false) } == true
    val related = loaded?.related.orEmpty().map { it.toCard() } + loadedScript?.children("relatedItems").orEmpty().map { it.toCard() }
    val scriptEpisodes = loadedScript?.children("episodeItems").orEmpty()
        .ifEmpty { loadedScript?.children("childItems").orEmpty().flatMap { child -> child.children("episodeItems").ifEmpty { listOf(child) } } }

    LaunchedEffect(media?.id, scriptItem?.id, locale) {
        if (media != null) workspace.detail.detail(media.catalogId, media.id)
        if (scriptItem != null) workspace.scriptDetail.detail(scriptItem, locale)
    }

    fun toggleWatch(next: Boolean, animate: Boolean) {
        if (media == null && (scriptItem == null || environment == null)) return
        if (writingWatch) return
        writingWatch = true
        ticket = 0
        watchOverride = next
        val revision = ++watchVersion
        suspend fun persist(value: Boolean) {
            if (media != null) {
                workspace.detail.toggle(media, UserMediaFlag.WATCHLIST, value)
                workspace.detail.detail(media.catalogId, media.id, loaded?.season)
            } else if (scriptItem != null && environment != null) {
                workspace.scriptWatch.toggle(environment.id, scriptItem, UserMediaFlag.WATCHLIST, value)
            }
        }
        scope.launch {
            try {
                persist(next)
                if (revision == watchVersion && next && animate && !motionReduced) ticket = revision
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                if (revision == watchVersion) watchOverride = !next
                snackbar.showSnackbar(e.asRexError().message)
                return@launch
            } finally {
                writingWatch = false
            }
            scope.launch {
                if (snackbar.showSnackbar(if (next) watchAdded else watchRemoved, undo,
                        duration = SnackbarDuration.Short) == SnackbarResult.ActionPerformed && revision == watchVersion) {
                    ticket = 0
                    watchOverride = !next
                    try {
                        persist(!next)
                    } catch (e: CancellationException) { throw e }
                    catch (e: Exception) { watchOverride = next; snackbar.showSnackbar(e.asRexError().message) }
                }
            }
        }
    }
    fun mark(flag: UserMediaFlag, value: Boolean) {
        scope.launch {
            val result = viewRequest {
                if (media != null) workspace.detail.toggle(media, flag, value)
                else if (environment != null && scriptItem != null) workspace.scriptWatch.toggle(environment.id, scriptItem, flag, value)
            }
            val error = result.error
            if (error != null) snackbar.showSnackbar(error.message)
            else if (media != null) workspace.detail.detail(media.catalogId, media.id, loaded?.season)
        }
    }
    fun scriptPlay(item: ScriptMedia) {
        resolving?.cancel()
        streamItem = item
        resolving = scope.launch {
            scriptSources = UiState(loading = true)
            val result = viewRequest { workspace.scriptDetail.streams(item, locale) }
            scriptSources = result
        }
    }
    fun playCurrent(start: Boolean = false) {
        if (target != null) play.catalog(target, selectedSource.takeIf { target.id == media?.id }, start, episodes)
        else if (loadedScript != null) scriptPlay(loadedScript)
    }

    val ambient by heroPalette(shown.poster ?: shown.backdrop)
    Box(Modifier.fillMaxSize()) {
        LazyColumn(state = list, modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(spacing.sectionGap),
            contentPadding = PaddingValues(bottom = 24.dp)) {
            item {
                BoxWithConstraints(Modifier.fillMaxWidth().testTag("rex_hero_ambient")) {
                    val heroHeight = if (band == WindowBand.COMPACT) (maxWidth * .64f).coerceIn(240.dp, 280.dp)
                    else (maxWidth * .43f).coerceIn(300.dp, 480.dp)
                    Box(Modifier.fillMaxWidth().height(heroHeight).background(ambient.ambient)) {
                        CoverImage(shown.wideArtwork, Modifier.matchParentSize())
                        Box(Modifier.matchParentSize().background(Brush.verticalGradient(
                            listOf(Color.Black.copy(alpha = .12f), ambient.ambient.copy(alpha = .32f),
                                Color.Black.copy(alpha = ambient.blackOverlayAlpha.coerceAtLeast(.62f)), colors.page))))
                    }
                    Column(Modifier.fillMaxWidth().padding(top = heroHeight * .68f)
                        .padding(horizontal = spacing.pageHorizontal), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        DetailTitle(shown.title, media?.images?.logoUrl, 300.dp,
                            if (band == WindowBand.COMPACT) 64.dp else 112.dp) {
                            Text(shown.title, style = LocalRexTypography.current.hero, color = Color.White, maxLines = 3,
                                overflow = TextOverflow.Ellipsis, modifier = Modifier.background(Color.Black.copy(alpha = .76f),
                                    LocalRexShapes.current.control).padding(horizontal = 8.dp, vertical = 4.dp))
                        }
                        val meta = listOfNotNull(shown.year, media?.genres?.take(3)?.joinToString(" / "),
                            shown.episodeCardSubtitle() ?: shown.localizedSubtitle())
                            .filter { it.isNotBlank() }.joinToString(" · ")
                        if (meta.isNotBlank()) Secondary(meta)
                        shown.rating?.takeIf { it > 0 }?.let {
                            Surface(shape = LocalRexShapes.current.control, color = colors.accentSoft) {
                                Text("★ $it", Modifier.padding(horizontal = 10.dp, vertical = 4.dp), style = LocalRexTypography.current.caption.tabular())
                            }
                        }
                        shown.overview?.takeIf { it.isNotBlank() }?.let { description ->
                            Text(description, style = LocalRexTypography.current.body, maxLines = if (overview) Int.MAX_VALUE else 2,
                                overflow = TextOverflow.Ellipsis, onTextLayout = { if (!overview) overflows = it.hasVisualOverflow })
                            if (overflows || overview) TextButton(onClick = { overview = !overview }) {
                                Text(stringResource(if (overview) R.string.read_less else R.string.read_more))
                            }
                        }
                        val resumed = (target?.userData?.playbackPositionTicks?.raw ?: 0) > 0
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            Button(onClick = {
                                if (bindRequired) workspace.landing(Destination.LIBRARY) else playCurrent()
                            }, enabled = !upcoming && (target != null || loadedScript != null),
                                modifier = if (band == WindowBand.COMPACT) Modifier.weight(1f).height(48.dp) else Modifier.widthIn(min = 168.dp)) {
                                Icon(RexIcons.Play, null)
                                Spacer(Modifier.width(6.dp))
                                Text(stringResource(when {
                                    upcoming -> R.string.unaired
                                    bindRequired -> R.string.bind_share
                                    resumed -> R.string.continue_playing
                                    series -> R.string.play_episode
                                    else -> R.string.play
                                }))
                            }
                            if (sourceEntries.size > 1 || resumed) Box {
                                GlyphButton("⌄", stringResource(R.string.sources)) { sourcePicker = true }
                                DropdownMenu(sourcePicker, { sourcePicker = false }) {
                                    DropdownMenuItem(text = { Text(stringResource(R.string.play_from_start)) }, onClick = {
                                        sourcePicker = false; playCurrent(true)
                                    })
                                    sourceEntries.forEach { source ->
                                        DropdownMenuItem(text = { Text(source.displayName()) }, onClick = {
                                            sourcePicker = false; selectedSource = source.id
                                            if (media != null && !series) play.catalog(media, source.id, false, episodes)
                                        })
                                    }
                                }
                            }
                        }
                        if (media != null || scriptItem != null && environment != null) {
                            FlowRow(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                DetailActionChip(R.string.watchlist, watchlisted, enabled = !writingWatch) {
                                    toggleWatch(!watchlisted, true)
                                }
                                DetailActionChip(R.string.favorite, favorited) { mark(UserMediaFlag.FAVORITE, !favorited) }
                                DetailActionChip(R.string.detail_watched, watched) {
                                    if (series && !watched) confirmWatched = true else mark(UserMediaFlag.PLAYED, !watched)
                                }
                                if (canSubscribe && environment != null) {
                                    val activeSubscription = subscriptionId
                                    DetailActionChip(R.string.detail_subscribe, activeSubscription != null) {
                                        if (activeSubscription == null) {
                                            workspace.detail.subscribe(environment.id, shown) { subscriptionRevision++ }
                                        } else {
                                            workspace.detail.unsubscribe(activeSubscription) { subscriptionRevision++ }
                                        }
                                    }
                                    if (media != null) {
                                        DetailActionChip(R.string.detail_reminder, reminderIds.isNotEmpty()) {
                                            if (reminderIds.isEmpty()) reminders = true
                                            else workspace.detail.dismissReminders(reminderIds) { reminderRevision++ }
                                        }
                                    }
                                }
                            }
                        }
                        if (media != null) LoadFeedback(detail) { workspace.detail.detail(media.catalogId, media.id, loaded?.season) }
                    }
                }
            }
            if (selected != null || loaded?.sourceError?.error != null) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    SectionTitle(stringResource(R.string.sources))
                    selected?.let { source ->
                        Card(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(source.displayName(), style = LocalRexTypography.current.bodyStrong)
                                Secondary(listOfNotNull(source.originDrive, source.container, source.protocol,
                                    source.mediaStreams.firstOrNull { it.kind.equals("Video", true) }?.codec).joinToString(" · "))
                                if (bindRequired) InlineNotice(stringResource(R.string.source_smb))
                                else sourceCheck.error?.let { InlineNotice(it.message) }
                                if (source.isSmb) Row {
                                    TextButton(onClick = { workspace.landing(Destination.LIBRARY) }) { Text(stringResource(R.string.bind_share)) }
                                    source.originFileName?.let { name ->
                                        TextButton(onClick = {
                                            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Rex", name))
                                        }) { Text(stringResource(R.string.copy_name)) }
                                    }
                                }
                            }
                        }
                    }
                    loaded?.sourceError?.error?.let { InlineNotice(it.message) }
                }
            }
            if (seasons.isNotEmpty() || episodes.isNotEmpty()) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    SectionTitle(stringResource(R.string.episodes))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(seasons) { season ->
                            FilterChip(loaded?.season == season.id, { media?.let { workspace.detail.detail(it.catalogId, it.id, season.id) } },
                                label = { Text(season.name) })
                        }
                    }
                    val seasonNumber = seasons.firstOrNull { it.id == loaded?.season }?.indexNumber
                    episodes.forEach { episode ->
                        val episodeCard = episode.toCard()
                        EpisodeRow(episodeCard, episodeCard.seasonEpisodeSubtitle(seasonNumber)) {
                            play.catalog(episode, null, false, episodes)
                        }
                    }
                }
            }
            if (scriptEpisodes.isNotEmpty()) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal)) {
                    SectionTitle(stringResource(R.string.episodes))
                    scriptEpisodes.groupBy { it.value.string("season") }.forEach { (season, items) ->
                        if (season != null) Secondary(stringResource(R.string.season) + " " + season, Modifier.padding(vertical = 4.dp))
                        items.forEach { episode ->
                            val episodeCard = episode.toCard()
                            EpisodeRow(episodeCard, episodeCard.seasonEpisodeSubtitle(season?.toIntOrNull())) {
                                if (episode.children("episodeItems").isNotEmpty() || episode.type == "season") workspace.open(episodeCard)
                                else scriptPlay(episode)
                            }
                        }
                    }
                }
            }
            val people = media?.people.orEmpty().map { it.toCard(media?.catalogId) } +
                loadedScript?.children("peoples").orEmpty().map {
                    val avatar = normalizeExternalImageUri(it.value.string("avatar")) ?: it.poster
                    it.toCard().copy(poster = avatar, subtitle = it.value.string("role"),
                        person = MediaPerson(it.id, it.title, it.value.string("role"), primaryUrl = avatar))
                }
            if (people.isNotEmpty()) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal)) {
                    SectionTitle(stringResource(R.string.cast))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(people) { PersonTile(it, 90.dp) { workspace.open(it) } }
                    }
                }
            }
            if (related.isNotEmpty()) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal)) {
                    SectionTitle(stringResource(R.string.similar))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(related) { PosterTile(it, Modifier.width(118.dp)) { workspace.open(it) } }
                    }
                }
            }
            val urls = (loadedScript?.value?.get("trailers").objects().mapNotNull { it.string("videoUrl") } +
                (loadedScript?.value?.get("trailerUrls") as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull }).distinct()
            if (urls.isNotEmpty()) item {
                Column(Modifier.padding(horizontal = spacing.pageHorizontal)) {
                    SectionTitle(stringResource(R.string.trailers))
                    urls.filter { uri ->
                        val parsed = Uri.parse(uri)
                        parsed.scheme == "https" && parsed.userInfo == null && !parsed.host.isNullOrBlank()
                    }.forEachIndexed { index, uri ->
                        TextButton(onClick = {
                            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(uri))) }
                        }) {
                            Text(stringResource(R.string.trailers) + " ${index + 1}")
                        }
                    }
                }
            }
        }
        Surface(color = if (collapsed) colors.surface else Color.Transparent) {
            Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Surface(shape = androidx.compose.foundation.shape.CircleShape, color = if (collapsed) colors.group else Color(0xAD121723)) {
                    IconButton(onClick = workspace::back) { Text("‹", color = if (collapsed) colors.text else Color.White) }
                }
                if (collapsed) Text(shown.title, Modifier.padding(start = 8.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (ticket != 0) key(ticket) { WatchlistTicket(shown, ambient.ambient) { ticket = 0 } }
    }
    if (confirmWatched) AlertDialog(onDismissRequest = { confirmWatched = false },
        text = { Text(stringResource(R.string.confirm_played)) }, confirmButton = {
            TextButton(onClick = { confirmWatched = false; mark(UserMediaFlag.PLAYED, true) }) { Text(stringResource(R.string.mark_played)) }
        }, dismissButton = { TextButton(onClick = { confirmWatched = false }) { Text(stringResource(R.string.cancel)) } })
    if (reminders && media != null) AlertDialog(onDismissRequest = { reminders = false },
        title = { Text(stringResource(R.string.add_reminder)) },
        text = { Column {
            TextButton(onClick = {
                workspace.detail.remind(media, "air_date") { reminderRevision++ }
                reminders = false
            }) { Text(stringResource(R.string.airing)) }
            TextButton(onClick = {
                workspace.detail.remind(media, "library_arrival") { reminderRevision++ }
                reminders = false
            }) { Text(stringResource(R.string.on_delivery)) }
        } }, confirmButton = { TextButton(onClick = { reminders = false }) { Text(stringResource(R.string.cancel)) } })
    val choices = scriptSources
    if (choices != null) AlertDialog(onDismissRequest = { resolving?.cancel(); scriptSources = null },
        title = { Text(stringResource(if (choices.loading) R.string.preparing else R.string.sources)) },
        text = { Column {
            LoadFeedback(choices)
            if (!choices.loading && choices.data.isNullOrEmpty() && choices.error == null) Secondary(stringResource(R.string.no_results))
            choices.data.orEmpty().forEach { source ->
                val candidate = source.string("candidateId") ?: return@forEach
                TextButton(onClick = {
                    scriptSources = null
                    streamItem?.let {
                        play.script(ScriptPlaybackSelection(it, choices.data.orEmpty(), candidate, scriptEpisodes, locale))
                    }
                }) { Text(source.string("name") ?: stringResource(R.string.play)) }
            }
        } }, confirmButton = { TextButton(onClick = { resolving?.cancel(); scriptSources = null }) { Text(stringResource(R.string.cancel)) } })
}

@Composable
private fun DetailActionChip(label: Int, selected: Boolean, enabled: Boolean = true, onClick: () -> Unit) {
    val colors = LocalRexColors.current
    FilterChip(
        selected = selected,
        onClick = onClick,
        label = { Text(stringResource(label)) },
        modifier = Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp),
        enabled = enabled,
        colors = FilterChipDefaults.filterChipColors(
            selectedContainerColor = colors.accentSoft,
            selectedLabelColor = colors.accent,
        ),
    )
}

private fun MediaSource.displayName() = name ?: originFileName ?: id

@Composable
internal fun EpisodeRow(card: FeedCard, subtitle: String = card.meta(), play: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(LocalRexShapes.current.card).clickable(onClick = play).padding(vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        CoverImage(card.wideArtwork, Modifier.size(128.dp, 72.dp).clip(LocalRexShapes.current.control))
        Column(Modifier.weight(1f)) {
            Text(card.title, style = LocalRexTypography.current.bodyStrong, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (subtitle.isNotBlank()) Secondary(subtitle, maxLines = 1)
        }
        Icon(RexIcons.Play, null)
    }
}

@Composable
private fun heroPalette(url: String?): State<HeroPalette> {
    val context = LocalContext.current
    return produceState(HeroPalette(RexColors.Dark.page, .62f), url) {
        value = HeroPalette(RexColors.Dark.page, .62f)
        val image = normalizeExternalImageUri(url) ?: return@produceState
        val result = context.imageLoader.execute(
            ImageRequest.Builder(context).data(image).size(48, 48).allowHardware(false).build(),
        )
        val bitmap = ((result as? SuccessResult)?.image as? BitmapImage)?.bitmap ?: return@produceState
        value = extractAmbientColor(image, bitmap)
    }
}

@Composable
private fun WatchlistTicket(card: FeedCard, ambient: Color, close: () -> Unit) {
    val reduced = LocalRexReducedMotion.current
    val progress = remember { Animatable(if (reduced) 1f else 0f) }
    val floating = remember { Animatable(0f) }
    val density = LocalDensity.current
    val page = LocalRexColors.current.page
    val ink = LocalRexColors.current.text
    var exiting by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!reduced) progress.animateTo(1f, tween(180, easing = CubicBezierEasing(.2f, .8f, .2f, 1.15f)))
        if (reduced) delay(1400)
        else {
            floating.animateTo(-2f, tween(700))
            floating.animateTo(0f, tween(700))
        }
        exiting = true
        if (!reduced) progress.animateTo(0f, tween(160, easing = CubicBezierEasing(.2f, 0f, 0f, 1f)))
        close()
    }
    Popup(alignment = Alignment.Center, offset = IntOffset(0, with(density) { (-72).dp.roundToPx() })) {
        Surface(Modifier.size(148.dp, 220.dp).testTag("rex_watchlist_ticket").graphicsLayer {
            val p = progress.value
            transformOrigin = TransformOrigin(.5f, 1f)
            alpha = p
            scaleX = if (exiting) .94f + p * .06f else .6f + p * .4f
            scaleY = scaleX
            translationY = with(density) { ((if (exiting) -16f else 24f) * (1f - p) + floating.value).dp.toPx() }
            rotationZ = if (reduced) 0f else -6f + 4f * p
        }, color = LocalRexColors.current.surface, shape = LocalRexShapes.current.card, shadowElevation = 8.dp) {
            Column(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(ambient.copy(alpha = .18f), Color.Transparent),
                endY = with(density) { 44.dp.toPx() })).padding(horizontal = 12.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.SpaceBetween) {
                Secondary(stringResource(R.string.ticket))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    CoverImage(card.poster, Modifier.size(44.dp, 66.dp).clip(LocalRexShapes.current.control))
                    Text(card.title, maxLines = 3, overflow = TextOverflow.Ellipsis, style = LocalRexTypography.current.bodyStrong)
                }
                Canvas(Modifier.fillMaxWidth().height(12.dp)) {
                    drawLine(ink.copy(alpha = .35f), Offset(0f, center.y), Offset(size.width, center.y),
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 3.dp.toPx())))
                    drawCircle(page, 5.dp.toPx(), Offset(-12.dp.toPx(), center.y))
                    drawCircle(page, 5.dp.toPx(), Offset(size.width + 12.dp.toPx(), center.y))
                }
                Canvas(Modifier.align(Alignment.CenterHorizontally).size(96.dp, 28.dp)) {
                    val hash = card.id.hashCode()
                    for (index in 0 until 36) {
                        val x = index * size.width / 36
                        val width = if ((hash ushr (index % 32)) and 1 == 0) 1.dp else 2.dp
                        drawLine(ink, Offset(x, 0f), Offset(x, size.height), width.toPx())
                    }
                }
                Text("No. " + card.id.hashCode().toUInt().toString(16).takeLast(6).uppercase(),
                    style = LocalRexTypography.current.caption.tabular().copy(fontFamily = FontFamily.Monospace))
            }
        }
    }
}

@Composable
internal fun PersonDetailScreen(card: FeedCard) {
    val workspace = LocalWorkspace.current
    val vm = workspace.people
    val state by vm.state.collectAsState()
    val script by workspace.scriptDetail.state.collectAsState()
    val locale = LocalLocale.current
    val catalog = card.personCatalog
    val id = card.person?.id
    val person = state.data?.person?.takeIf { it.string("id") == id }
    val scriptPerson = script.data?.takeIf { it.id == card.script?.id }
    LaunchedEffect(catalog, id, card.script, locale) {
        if (catalog != null && id != null) vm.detail(catalog, id)
        else card.script?.let { workspace.scriptDetail.detail(it, locale) }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(16.dp)) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                PersonTile(card.copy(poster = person?.string("primaryUrl") ?: card.poster), 104.dp) {}
                Column {
                    ScreenTitle(person?.string("name") ?: card.title)
                    listOfNotNull(person?.string("birthDate"), person?.string("birthPlace"), card.subtitle).forEach { Secondary(it) }
                }
            }
            (person?.string("overview") ?: scriptPerson?.overview)?.let { Text(it, style = LocalRexTypography.current.body) }
            if (catalog != null && id != null) LoadFeedback(state) { vm.detail(catalog, id) }
        }
        val credits = if (person != null) state.data?.credits.orEmpty().map { it.toCard() }
        else scriptPerson?.children("relatedItems").orEmpty().map { it.toCard() }
        if (credits.isNotEmpty()) item {
            SectionTitle(stringResource(R.string.credits))
            LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(credits) { PosterTile(it, Modifier.width(118.dp)) { workspace.open(it) } }
            }
        }
    }
}
