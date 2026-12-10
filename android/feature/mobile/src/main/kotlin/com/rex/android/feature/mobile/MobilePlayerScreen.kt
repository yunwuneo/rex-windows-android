package com.rex.android.feature.mobile

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.media.AudioManager
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.player.*
import com.rex.android.feature.shared.*
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*

internal enum class PlayerPanel(val label: Int) {
    SOURCE(R.string.sources), EPISODES(R.string.episodes), AUDIO(R.string.audio_tracks), SUBTITLES(R.string.subtitles),
    DANMU(R.string.danmu), PICTURE(R.string.speed_picture), INFO(R.string.info_tuning), SEGMENTS(R.string.segments)
}

private class PlayerAdjustments {
    var primary by mutableStateOf<String?>(null)
    var secondary by mutableStateOf<String?>(null)
    var audio by mutableStateOf<String?>(null)
    var audioDelay by mutableDoubleStateOf(0.0)
    var subtitleDelay by mutableDoubleStateOf(0.0)
    var subtitleStyle by mutableStateOf(SubtitleStyle())
    var tuning by mutableStateOf(VideoTuning())
    var shader by mutableStateOf(ShaderPreset.OFF)
    var dirty by mutableStateOf(false)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MobilePlayerScreen(player: PlayerViewModel, mediaId: String, inPictureInPicture: Boolean, active: Boolean,
                       locale: String, canPip: Boolean, onPip: () -> Unit, manageSmb: () -> Unit, close: () -> Unit) {
    val state by player.snapshot.collectAsState()
    val tick by player.tick.collectAsState()
    val presentation by player.presentation.collectAsState()
    val settings by player.settings.collectAsState()
    val error by player.error.collectAsState()
    val comments by player.comments.collectAsState()
    val canMpv = mpvAvailable()
    val context = LocalContext.current
    val audio = remember(context) { context.getSystemService(AudioManager::class.java) }
    val window = remember(context) { context.activity()?.window }
    var systemBrightness by remember { mutableFloatStateOf(.5f) }
    var initialVertical by remember { mutableFloatStateOf(0f) }
    var shown by remember { mutableStateOf(true) }
    var interaction by remember { mutableIntStateOf(0) }
    var drawer by remember { mutableStateOf<PlayerPanel?>(null) }
    var toast by remember { mutableStateOf<String?>(null) }
    var toastId by remember { mutableIntStateOf(0) }
    var holdRate by remember { mutableStateOf<Pair<Long, Float>?>(null) }
    var previewMs by remember { mutableStateOf<Long?>(null) }
    var seekOrigin by remember { mutableLongStateOf(0) }
    var seekEpoch by remember { mutableLongStateOf(0) }
    var prompt by remember { mutableStateOf<SkipPrompt?>(null) }
    val skipMachine = remember { SkipOverlayStateMachine() }
    val itemKey = presentation.item?.id ?: presentation.request?.mediaId ?: mediaId
    val adjustments = remember(itemKey) { PlayerAdjustments() }
    val defaultDanmu = remember(settings) {
        DanmuSettings(enabled = settings.flag("danmu.enabled", true), opacity = settings.number("danmu.opacity", .85f),
            maxLines = settings.number("danmu.maxLines", 8f).toInt(),
            lineSpacing = settings.number("danmu.lineSpacing", 1.12f),
            allowTop = settings.flag("danmu.allowTop", true), allowBottom = settings.flag("danmu.allowBottom", true),
            allowScroll = settings.flag("danmu.allowScroll", true),
            keywordFilters = (settings["danmu.keywordFilters"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull })
    }
    var danmu by remember(itemKey, defaultDanmu) { mutableStateOf(defaultDanmu) }
    val snackbar = remember { SnackbarHostState() }
    val brightLabel = stringResource(R.string.brightness)
    val volumeLabel = stringResource(R.string.volume)
    val frameRate = settings.number("controls.longPressRate", 2f)
    val item = presentation.item
    val currentSource = state.mediaSourceId ?: presentation.sourceId
    val trick = if (settings.flag("player.timelinePreview", true)) item?.trickplay?.get(currentSource)?.values?.maxByOrNull { it.width }
        ?: item?.trickplay?.values?.firstOrNull()?.values?.maxByOrNull { it.width } else null
    val timeline = PlayerTimelineModel(tick.durationMs, tick.positionMs, tick.bufferedMs, item?.chapters.orEmpty(),
        state.skipSegments, trick, item?.catalogId, item?.id, currentSource)
    val panel = drawer
    val activePlayback = state.phase in setOf(PlaybackPhase.PLAYING, PlaybackPhase.PAUSED, PlaybackPhase.BUFFERING, PlaybackPhase.ENDED)
    val failure = error != null || state.phase == PlaybackPhase.FAILED

    DisposableEffect(window) {
        val previous = window?.attributes?.screenBrightness
        systemBrightness = if (previous != null && previous >= 0f) previous
        else (Settings.System.getInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS, 128) / 255f).coerceIn(.02f, 1f)
        onDispose {
            if (window != null && previous != null) window.attributes = window.attributes.apply { screenBrightness = previous }
        }
    }
    LaunchedEffect(itemKey, settings) {
        adjustments.subtitleStyle = subtitleDefaults(settings)
        adjustments.shader = ShaderPreset.entries.firstOrNull { it.name.equals(settings.text("video.enhancement"), true) }
            ?: ShaderPreset.OFF
    }
    LaunchedEffect(state.generation) {
        adjustments.primary = null
        adjustments.secondary = null
        adjustments.audio = null
        holdRate = null
    }
    LaunchedEffect(shown, interaction, state.paused, panel, inPictureInPicture, failure) {
        if (shown && !state.paused && panel == null && !inPictureInPicture && !failure) {
            delay(3500)
            shown = false
        }
    }
    LaunchedEffect(toastId) { if (toast != null) { delay(850); toast = null } }
    LaunchedEffect(inPictureInPicture) {
        if (inPictureInPicture) {
            drawer = null
            previewMs = null
        } else {
            shown = true
            interaction++
        }
    }
    fun seekTo(ms: Long) { seekEpoch++; player.seekTo(ms) }
    fun toast(message: String) { toast = message; toastId++ }
    fun showControls() { shown = true; interaction++ }
    fun skip(action: SkipAction, elapsed: Long = 0) {
        if (!state.firstFrameRendered || inPictureInPicture) { prompt = null; return }
        val notice = when (settings.text("player.skipAutoNotice")) {
            "after" -> SkipNotice.AFTER
            "none" -> SkipNotice.NONE
            else -> SkipNotice.BEFORE
        }
        skipMachine.advance(state.generation, itemKey, tick.positionMs, state.skipSegments, { kind ->
            val key = when (kind) {
                "intro" -> "player.skipIntroMode"
                "credits" -> "player.skipCreditsMode"
                else -> "player.skipClipsMode"
            }
            when (settings.text(key)) {
                "auto" -> SkipMode.AUTO
                "manual" -> SkipMode.MANUAL
                else -> SkipMode.OFF
            }
        }, notice, elapsed, state.paused, action = action)?.let(::seekTo)
        prompt = skipMachine.prompt
    }
    val skipTick by rememberUpdatedState<(Long) -> Unit>({ skip(SkipAction.TICK, it) })
    LaunchedEffect(state.generation, inPictureInPicture) {
        if (inPictureInPicture) return@LaunchedEffect
        var previous = android.os.SystemClock.elapsedRealtime()
        while (true) {
            delay(100)
            val now = android.os.SystemClock.elapsedRealtime()
            skipTick((now - previous).coerceIn(0, 250))
            previous = now
        }
    }

    BackHandler(!inPictureInPicture) {
        when {
            drawer != null -> { drawer = null; showControls() }
            prompt is SkipPrompt.Countdown -> skip(SkipAction.CANCEL)
            previewMs != null -> previewMs = null
            else -> close()
        }
    }
    val switch = {
        player.switchEngine(if (state.engineKind == PlayerEngineKind.MEDIA3) PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3)
        showControls()
        Unit
    }
    fun previewPosition(fraction: Float): Long {
        val windowMs = tick.durationMs.coerceIn(0, 300_000)
        return (seekOrigin + (fraction * windowMs).toLong()).coerceIn(0, tick.durationMs.coerceAtLeast(0))
    }

    val gestures = TouchCallbacks(
        tap = { shown = !shown; interaction++ },
        doubleTap = { action ->
            when (action) {
                DoubleTapAction.REWIND -> { seekTo(tick.positionMs - 10_000); toast("−10 s") }
                DoubleTapAction.FORWARD -> { seekTo(tick.positionMs + 10_000); toast("+10 s") }
                DoubleTapAction.TOGGLE -> { player.toggle(); showControls() }
            }
        },
        hold = { engaged ->
            if (engaged) {
                holdRate = state.generation to state.rate
                player.speed(frameRate)
                toast("${frameRate}×")
            } else {
                holdRate?.let { (version, rate) -> player.coordinator.setRate(rate, version) }
                holdRate = null
                toast = null
            }
        },
        seekPreview = { fraction ->
            if (fraction == null) previewMs = null
            else {
                if (previewMs == null) seekOrigin = tick.positionMs
                previewMs = previewPosition(fraction)
            }
        },
        seek = { seekTo(previewPosition(it)); showControls() },
        vertical = { action, fraction, first ->
            if (action == TouchAction.BRIGHTNESS) {
                if (first) initialVertical = systemBrightness
                val value = (initialVertical + fraction).coerceIn(.02f, 1f)
                systemBrightness = value
                window?.let { it.attributes = it.attributes.apply { screenBrightness = value } }
                toast("$brightLabel ${(value * 100).roundToInt()}%")
            } else {
                val max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                if (first) initialVertical = audio.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / max
                val value = (initialVertical + fraction).coerceIn(0f, 1f)
                runCatching { audio.setStreamVolume(AudioManager.STREAM_MUSIC, (value * max).roundToInt(), 0) }
                toast("$volumeLabel ${(value * 100).roundToInt()}%")
            }
        },
        pinch = { zoom -> player.fit(if (zoom) VideoFit.ZOOM else VideoFit.FIT) },
    )

    CompositionLocalProvider(LocalSnackbar provides snackbar, LocalLocale provides locale) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black)) {
            val drawerWide = maxWidth >= 600.dp && maxWidth > maxHeight
            val panelHeight = maxHeight * .58f
            val inset = if (drawerWide && panel != null) 340.dp else 0.dp
            if (active) RexPlayerSurfaceHost(player.coordinator, state, Modifier.fillMaxSize())
            if (!inPictureInPicture) {
                DanmuCanvas(comments, tick.positionMs, state.paused || state.phase == PlaybackPhase.BUFFERING, seekEpoch, danmu,
                    Modifier.fillMaxSize().padding(top = 14.dp, bottom = maxOf(maxHeight * .22f, 96.dp)))
                Box(Modifier.matchParentSize().playerTouch(activePlayback && panel == null && !failure, state.generation, gestures))
                PixelDinoLoader(state, settings.flag("player.startupLoadingAnimation", true), Modifier.align(Alignment.Center))
                if (state.phase == PlaybackPhase.IDLE && !failure) CircularProgressIndicator(Modifier.align(Alignment.Center))
                StartupSpecHud(state, Modifier.align(Alignment.TopStart).safeDrawingPadding().padding(start = 16.dp, top = if (shown) 54.dp else 12.dp),
                    enabled = settings.flag("player.showStartupSpecHud", true))
                if (state.phase == PlaybackPhase.BUFFERING && state.firstFrameRendered) Text(stringResource(R.string.buffering),
                    Modifier.align(Alignment.TopEnd).safeDrawingPadding().padding(end = inset + 12.dp, top = if (shown) 56.dp else 12.dp)
                        .rexOverlaySurface(1).padding(8.dp))
                if (previewMs != null) Box(Modifier.align(Alignment.Center).rexOverlaySurface().padding(8.dp)) {
                    Column(Modifier.width(160.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        timeline.trickplayAt(previewMs ?: 0)?.let { TrickplayPreview(it) }
                        Text(formatPlaybackTime(previewMs ?: 0), style = LocalRexTypography.current.caption.tabular())
                    }
                }
                toast?.let { Text(it, Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(top = if (shown) 62.dp else 14.dp)
                    .rexOverlaySurface(1).padding(horizontal = 14.dp, vertical = 8.dp)) }
                SkipOverlay(prompt, { skip(it) }, Modifier.align(Alignment.BottomEnd).safeDrawingPadding()
                    .padding(end = inset + 16.dp, bottom = if (shown) 112.dp else 24.dp))
                if (shown || failure) {
                    Row(Modifier.align(Alignment.TopCenter).fillMaxWidth().padding(end = inset)
                        .background(Brush.verticalGradient(listOf(Color(0xC5000000), Color.Transparent)))
                        .safeDrawingPadding().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        GlyphButton("‹", stringResource(R.string.back), onClick = close)
                        Text(presentation.title, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                            style = LocalRexTypography.current.emphasis)
                        TextButton(onClick = switch,
                            enabled = activePlayback && (state.engineKind == PlayerEngineKind.LIBMPV || canMpv),
                            modifier = Modifier.testTag(MobileTags.engineSwitch)) {
                            Text(state.engineLabel(), Modifier.testTag("player_engine_badge"))
                        }
                        if (canPip) GlyphButton("▣", stringResource(R.string.pip), onClick = onPip)
                        GlyphButton("⋯", stringResource(R.string.info_tuning)) { drawer = PlayerPanel.INFO }
                    }
                    Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(end = inset)
                        .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xE0000000))))
                        .safeDrawingPadding().padding(horizontal = 16.dp, vertical = 8.dp)) {
                        state.warning?.let { InlineNotice(it) }
                        PlayerTimeline(timeline, ::seekTo, preview = { TrickplayPreview(it) })
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            IconButton(onClick = { player.toggle(); showControls() }, enabled = activePlayback) {
                                Icon(if (state.paused) RexIcons.Play else RexIcons.Pause,
                                    stringResource(if (state.paused) R.string.play else R.string.pause))
                            }
                            Text(formatPlaybackTime(tick.positionMs) + " / " + formatPlaybackTime(tick.durationMs),
                                Modifier.weight(1f), style = LocalRexTypography.current.caption.tabular())
                            GlyphButton("−10", stringResource(R.string.rewind)) { seekTo(tick.positionMs - 10_000) }
                            GlyphButton("+15", stringResource(R.string.forward)) { seekTo(tick.positionMs + 15_000) }
                        }
                        PlayerPanelTabs(panel, presentation.episodes.isNotEmpty() || presentation.script?.episodes.orEmpty().isNotEmpty(),
                            { drawer = it; showControls() })
                    }
                }
                if (failure) Column(Modifier.align(Alignment.Center).widthIn(max = 410.dp).padding(16.dp)
                    .rexOverlaySurface(3).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    SectionTitle(stringResource(R.string.playback_failed))
                    Text(error?.message ?: state.localizedPlaybackError().orEmpty())
                    if (state.engineKind == PlayerEngineKind.MEDIA3 && canMpv && error == null) {
                        Button(onClick = switch) { Text(stringResource(R.string.use_mpv)) }
                    }
                    if ((error?.code ?: state.errorCode)?.contains("share", true) == true) {
                        Secondary(stringResource(R.string.source_smb))
                        TextButton(onClick = manageSmb) { Text(stringResource(R.string.bind_share)) }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        TextButton(onClick = player::retry) { Text(stringResource(R.string.retry)) }
                        if (item != null || presentation.script != null) TextButton(onClick = { drawer = PlayerPanel.SOURCE }) {
                            Text(stringResource(R.string.switch_source))
                        }
                        TextButton(onClick = close) { Text(stringResource(R.string.back)) }
                    }
                }
                if (panel != null) {
                    if (drawerWide) Surface(Modifier.align(Alignment.CenterEnd).fillMaxHeight().width(340.dp)
                        .testTag(MobileTags.drawer).safeDrawingPadding(), shape = LocalRexShapes.current.panel,
                        color = LocalRexColors.current.glassTier3) {
                        PlayerDrawer(player, state, presentation, settings, panel, adjustments, danmu, { danmu = it },
                            canMpv, switch, { drawer = it }, { drawer = null; showControls() })
                    }
                    else ModalBottomSheet(onDismissRequest = { drawer = null; showControls() },
                        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
                        containerColor = LocalRexColors.current.reducedTransparencySolid) {
                        Box(Modifier.fillMaxWidth().height(panelHeight).testTag(MobileTags.drawer)) {
                            PlayerDrawer(player, state, presentation, settings, panel, adjustments, danmu, { danmu = it },
                                canMpv, switch, { drawer = it }, { drawer = null; showControls() })
                        }
                    }
                }
                SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).padding(end = inset))
            }
        }
    }
}

private tailrec fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}

private fun PlayerSnapshot.engineLabel() = if (engineKind == PlayerEngineKind.LIBMPV) "libmpv" else "Media3"

private fun subtitleDefaults(settings: Map<String, JsonElement>) = SubtitleStyle(
    size = settings.number("subtitle.fontSize", 42f).toInt(),
    color = settings.text("subtitle.color") ?: "#FFFFFF",
    outline = settings.number("subtitle.strokeWidth", 2f).toInt(),
    position = settings.number("subtitle.positionY", 90f).toInt(),
    overrideAss = !settings.flag("subtitle.useEmbeddedStyle", true),
    backgroundOpacity = settings.number("subtitle.bgOpacity", 0f),
    bitmapScale = settings.number("subtitle.imageScale", 1f),
)

@Composable
private fun PlayerPanelTabs(selected: PlayerPanel?, episodic: Boolean, select: (PlayerPanel) -> Unit) {
    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(PlayerPanel.entries.filter { episodic || it != PlayerPanel.EPISODES }) { panel ->
            FilterChip(selected == panel, onClick = { select(panel) }, label = { Text(stringResource(panel.label)) })
        }
    }
}

@Composable
private fun PlayerDrawer(player: PlayerViewModel, snapshot: PlayerSnapshot, media: PlaybackPresentation,
                         settings: Map<String, JsonElement>, panel: PlayerPanel, changes: PlayerAdjustments,
                         danmu: DanmuSettings, updateDanmu: (DanmuSettings) -> Unit, canMpv: Boolean,
                         switch: () -> Unit, select: (PlayerPanel) -> Unit, close: () -> Unit) {
    val item = media.item
    val audio = snapshot.tracks.filter { it.kind == "audio" }
    val subtitles = snapshot.tracks.filter { it.kind == "subtitle" }
    val actual = subtitles.filter { it.selected }
    val currentAudio = changes.audio ?: audio.firstOrNull { it.selected }?.id
    val primary = changes.primary?.takeIf { it.isNotEmpty() } ?: actual.firstOrNull()?.id?.takeIf { changes.primary == null }
    val secondary = changes.secondary?.takeIf { it.isNotEmpty() } ?: actual.getOrNull(1)?.id?.takeIf { changes.secondary == null }
    val mpv = snapshot.engineKind == PlayerEngineKind.LIBMPV
    val snackbar = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize().padding(horizontal = 14.dp, vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            SectionTitle(stringResource(panel.label), Modifier.weight(1f))
            GlyphButton("×", stringResource(R.string.close), onClick = close)
        }
        Secondary(stringResource(R.string.session_only))
        PlayerPanelTabs(panel, media.episodes.isNotEmpty() || media.script?.episodes.orEmpty().isNotEmpty(), select)
        key(panel) { Column(Modifier.weight(1f).verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(6.dp)) {
            when (panel) {
                PlayerPanel.SOURCE -> {
                    val loaded by produceState(UiState<List<MediaSource>>(), item?.id) {
                        if (item != null) value = viewRequest { player.sources(item) }
                    }
                    LoadFeedback(loaded)
                    val sources = loaded.data.orEmpty().ifEmpty { item?.mediaSources.orEmpty() }
                    val script = media.script
                    if (sources.isEmpty() && script?.options.isNullOrEmpty()) Secondary(stringResource(R.string.no_results))
                    script?.options.orEmpty().forEach { source ->
                        val id = source.string("candidateId") ?: return@forEach
                        ListItem(headlineContent = { Text(source.string("name") ?: id) },
                            supportingContent = { source.string("description")?.let { Secondary(it) } },
                            trailingContent = { if (script?.candidate == id) Secondary("✓") },
                            modifier = Modifier.clickable {
                                script?.let { player.openScript(it.copy(candidate = id), replaceSource = true) }
                            })
                    }
                    sources.forEach { source ->
                        ListItem(headlineContent = { Text(source.name ?: source.originFileName ?: source.id) },
                            supportingContent = { Secondary(listOfNotNull(source.container, source.protocol, source.originDrive).joinToString(" · ")) },
                            trailingContent = { if (source.id == snapshot.mediaSourceId) Secondary("✓") },
                            modifier = Modifier.clickable {
                                if (item != null) player.openCatalog(item, source.id,
                                    replaceSource = media.request != null && snapshot.phase != PlaybackPhase.IDLE, episodes = media.episodes)
                            })
                    }
                }
                PlayerPanel.EPISODES -> {
                    media.episodes.forEach { episode ->
                        EpisodeRow(episode.toCard()) { player.openCatalog(episode, episodes = media.episodes); close() }
                    }
                    media.script?.episodes.orEmpty().forEach { episode ->
                        EpisodeRow(episode.toCard()) { player.openScriptEpisode(episode); close() }
                    }
                }
                PlayerPanel.AUDIO -> {
                    TrackChoices(audio, currentAudio, false) { id -> changes.audio = id; player.selectTracks(id, primary, secondary) }
                    if (mpv) DelayControl(R.string.audio_delay, changes.audioDelay, -5.0..5.0) {
                        changes.audioDelay = it; player.delays(it, changes.subtitleDelay)
                    }
                }
                PlayerPanel.SUBTITLES -> {
                    SectionTitle(stringResource(R.string.main_subtitle))
                    TrackChoices(subtitles, primary, true) { id ->
                        changes.primary = id.orEmpty()
                        player.selectTracks(currentAudio, id, secondary?.takeIf { it != id })
                    }
                    SectionTitle(stringResource(R.string.secondary_subtitle))
                    if (snapshot.capabilities.supportsDualSubtitles) {
                        TrackChoices(subtitles.filterNot { it.id == primary }, secondary, true) { id ->
                            changes.secondary = id.orEmpty(); player.selectTracks(currentAudio, primary, id)
                        }
                        if (subtitles.find { it.id == primary }?.bitmap == true && subtitles.find { it.id == secondary }?.bitmap == true) {
                            Column(Modifier.testTag(MobileTags.dualBitmap)) {
                                InlineNotice(stringResource(R.string.bitmap_conflict))
                                TextButton(onClick = {
                                    changes.secondary = ""; player.selectTracks(currentAudio, primary, null)
                                }) { Text(stringResource(R.string.disable_secondary)) }
                            }
                        }
                    } else if (canMpv) EngineSwitchCard(snapshot, canMpv, switch)
                    if (mpv) DelayControl(R.string.subtitle_delay, changes.subtitleDelay, -10.0..10.0) {
                        changes.subtitleDelay = it; player.delays(changes.audioDelay, it)
                    }
                    SubtitleImport(player)
                    ProviderPicker(player, media.title, subtitles = true)
                    val style = changes.subtitleStyle
                    fun apply(value: SubtitleStyle) { changes.subtitleStyle = value; changes.dirty = true; player.subtitleStyle(value) }
                    TuningSlider(R.string.subtitle_size, style.size, 12..72) { apply(style.copy(size = it)) }
                    TuningSlider(R.string.subtitle_outline, style.outline, 0..6) { apply(style.copy(outline = it)) }
                    TuningSlider(R.string.subtitle_position, style.position, 0..100) { apply(style.copy(position = it)) }
                    TuningSlider(R.string.subtitle_background, (style.backgroundOpacity * 100).roundToInt(), 0..100) {
                        apply(style.copy(backgroundOpacity = it / 100f))
                    }
                    if (mpv) {
                        SettingSwitch(stringResource(R.string.override_ass), style.overrideAss) { apply(style.copy(overrideAss = it)) }
                        TuningSlider(R.string.subtitle_scale, (style.bitmapScale * 100).roundToInt(), 50..200) {
                            apply(style.copy(bitmapScale = it / 100f))
                        }
                    }
                    val colors = listOf("#FFFFFF", "#FFD166", "#9AB5FF")
                    ChoiceField(stringResource(R.string.subtitle_color), colors.map { it to it }, style.color) { apply(style.copy(color = it)) }
                }
                PlayerPanel.DANMU -> {
                    SettingSwitch(stringResource(R.string.danmu), danmu.enabled) { updateDanmu(danmu.copy(enabled = it)); changes.dirty = true }
                    Text(stringResource(R.string.danmu_opacity) + " · " + (danmu.opacity * 100).roundToInt() + "%")
                    Slider(danmu.opacity.coerceIn(.1f, 1f), { updateDanmu(danmu.copy(opacity = it)); changes.dirty = true }, valueRange = .1f..1f)
                    TuningSlider(R.string.line_count, danmu.maxLines, 1..16) { updateDanmu(danmu.copy(maxLines = it)); changes.dirty = true }
                    var filters by remember { mutableStateOf(danmu.keywordFilters.joinToString(", ")) }
                    OutlinedTextField(filters, { value ->
                        filters = value; changes.dirty = true
                        updateDanmu(danmu.copy(keywordFilters = value.split(',').map { it.trim() }.filter { it.isNotEmpty() }))
                    }, label = { Text(stringResource(R.string.danmu_keywords)) }, singleLine = true)
                    val import = ImportDocument(arrayOf("application/json", "text/xml", "application/xml", "text/plain"), 8_388_608) { _, text ->
                        scope.launch { player.setComments(withContext(Dispatchers.Default) { parseDanmu(text) }) }
                    }
                    OutlinedButton(onClick = import) { Text(stringResource(R.string.danmu_import)) }
                    ProviderPicker(player, media.title, subtitles = false)
                }
                PlayerPanel.PICTURE -> {
                    val rates = listOf(.5f, .75f, 1f, 1.25f, 1.5f, 1.75f, 2f)
                    ChoiceField(stringResource(R.string.speed), rates.map { it to "${it}×" }, snapshot.rate) {
                        changes.dirty = true; player.speed(it)
                    }
                    val fits = listOf(VideoFit.FIT to R.string.fit, VideoFit.ZOOM to R.string.fill,
                        VideoFit.STRETCH to R.string.stretch, VideoFit.ORIGINAL to R.string.original)
                    ChoiceField(stringResource(R.string.video_fit), fits.map { it.first to stringResource(it.second) }, snapshot.videoFit) {
                        changes.dirty = true; player.fit(it)
                    }
                    EngineSwitchCard(snapshot, canMpv, switch)
                }
                PlayerPanel.INFO -> {
                    EngineSwitchCard(snapshot, canMpv, switch)
                    DeviceBadges(snapshot.capabilities)
                    val specs = snapshot.specs
                    listOf(R.string.resolution to "${specs.width} × ${specs.height}",
                        R.string.frame_rate to "${specs.fps} fps", R.string.video_codec to specs.codec,
                        R.string.dynamic_range to specs.dynamicRange, R.string.audio_codec to specs.audio).forEach { (label, value) ->
                        if (!value.isNullOrBlank()) ListItem(headlineContent = { Text(stringResource(label)) }, trailingContent = { Secondary(value) })
                    }
                    if (mpv) {
                        fun apply(tuning: VideoTuning) { changes.tuning = tuning; player.tuning(tuning) }
                        TuningSlider(R.string.brightness, changes.tuning.brightness, -100..100) { apply(changes.tuning.copy(brightness = it)) }
                        TuningSlider(R.string.contrast, changes.tuning.contrast, -100..100) { apply(changes.tuning.copy(contrast = it)) }
                        TuningSlider(R.string.saturation, changes.tuning.saturation, -100..100) { apply(changes.tuning.copy(saturation = it)) }
                        TuningSlider(R.string.gamma, changes.tuning.gamma, -100..100) { apply(changes.tuning.copy(gamma = it)) }
                    }
                    if (snapshot.capabilities.supportsShaders) ChoiceField(stringResource(R.string.shader),
                        ShaderPreset.entries.map { it to it.name }, changes.shader) {
                        changes.shader = it; changes.dirty = true; player.shader(it)
                    }
                }
                PlayerPanel.SEGMENTS -> SegmentEditor(player, snapshot.skipSegments, media.request?.skipQuery != null)
            }
        } }
        if (changes.dirty && panel in setOf(PlayerPanel.PICTURE, PlayerPanel.SUBTITLES, PlayerPanel.DANMU, PlayerPanel.INFO)) {
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = {
                    changes.subtitleStyle = subtitleDefaults(settings); player.subtitleStyle(changes.subtitleStyle)
                    player.speed(settings.number("controls.defaultRate", 1f))
                    player.fit(when (settings.text("video.aspectMode")) {
                        "fill" -> VideoFit.ZOOM
                        "stretch" -> VideoFit.STRETCH
                        "original" -> VideoFit.ORIGINAL
                        else -> VideoFit.FIT
                    })
                    updateDanmu(danmu.copy(enabled = settings.flag("danmu.enabled", true), opacity = settings.number("danmu.opacity", .85f),
                        maxLines = settings.number("danmu.maxLines", 8f).toInt(),
                        keywordFilters = (settings["danmu.keywordFilters"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull }))
                    changes.dirty = false
                }) { Text(stringResource(R.string.restore_default)) }
                TextButton(onClick = { scope.launch {
                    val result = viewRequest {
                        val defaults = when (panel) {
                            PlayerPanel.PICTURE -> mapOf(
                                "controls.defaultRate" to JsonPrimitive(snapshot.rate),
                                "video.aspectMode" to JsonPrimitive(when (snapshot.videoFit) {
                                    VideoFit.ZOOM -> "fill"
                                    VideoFit.STRETCH -> "stretch"
                                    VideoFit.ORIGINAL -> "original"
                                    VideoFit.FIT -> "fit"
                                }),
                            )
                            PlayerPanel.SUBTITLES -> {
                                val style = changes.subtitleStyle
                                mapOf(
                                    "subtitle.fontSize" to JsonPrimitive(style.size),
                                    "subtitle.color" to JsonPrimitive(style.color),
                                    "subtitle.strokeWidth" to JsonPrimitive(style.outline),
                                    "subtitle.positionY" to JsonPrimitive(style.position),
                                    "subtitle.useEmbeddedStyle" to JsonPrimitive(!style.overrideAss),
                                    "subtitle.bgOpacity" to JsonPrimitive(style.backgroundOpacity),
                                    "subtitle.imageScale" to JsonPrimitive(style.bitmapScale),
                                )
                            }
                            PlayerPanel.DANMU -> mapOf(
                                "danmu.enabled" to JsonPrimitive(danmu.enabled),
                                "danmu.opacity" to JsonPrimitive(danmu.opacity),
                                "danmu.maxLines" to JsonPrimitive(danmu.maxLines),
                                "danmu.keywordFilters" to JsonArray(danmu.keywordFilters.map(::JsonPrimitive)),
                            )
                            PlayerPanel.INFO -> mapOf("video.enhancement" to JsonPrimitive(changes.shader.name.lowercase()))
                            else -> emptyMap()
                        }
                        player.setDefaults(defaults)
                    }
                    val error = result.error
                    if (error != null) snackbar.showSnackbar(error.message) else changes.dirty = false
                } }) { Text(stringResource(R.string.save_default)) }
            }
        }
    }
}

@Composable
private fun TrackChoices(tracks: List<PlayerTrack>, selected: String?, off: Boolean, select: (String?) -> Unit) {
    if (off) TrackChoice(null, stringResource(R.string.off), selected, select)
    tracks.forEach { track ->
        TrackChoice(track.id, listOfNotNull(track.title, track.language, track.codec).distinct().joinToString(" · ").ifBlank { track.id },
            selected, select)
    }
    if (tracks.isEmpty() && !off) Secondary(stringResource(R.string.no_results))
}

@Composable
private fun TrackChoice(id: String?, label: String, selected: String?, select: (String?) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable { select(id) }, verticalAlignment = Alignment.CenterVertically) {
        RadioButton(id == selected, onClick = null, modifier = Modifier.padding(horizontal = 12.dp, vertical = 14.dp))
        Text(label, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun DelayControl(label: Int, delay: Double, range: ClosedFloatingPointRange<Double>, change: (Double) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(label), Modifier.weight(1f))
        GlyphButton("−", stringResource(R.string.rewind)) { change((((delay - .05) * 20).roundToInt() / 20.0).coerceIn(range)) }
        Secondary("%+.2f s".format(delay))
        GlyphButton("+", stringResource(R.string.forward)) { change((((delay + .05) * 20).roundToInt() / 20.0).coerceIn(range)) }
    }
}

@Composable
private fun TuningSlider(label: Int, value: Int, range: IntRange, change: (Int) -> Unit) {
    Text(stringResource(label) + " · " + value)
    Slider(value.toFloat().coerceIn(range.first.toFloat(), range.last.toFloat()), { change(it.roundToInt()) },
        valueRange = range.first.toFloat()..range.last.toFloat())
}

@Composable
private fun EngineSwitchCard(snapshot: PlayerSnapshot, canMpv: Boolean, switch: () -> Unit) {
    val current = snapshot.engineLabel()
    val target = if (snapshot.engineKind == PlayerEngineKind.LIBMPV) "Media3" else "libmpv"
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp)) {
            Secondary(stringResource(R.string.current_engine) + " · " + current)
            TextButton(onClick = switch, enabled = canMpv || target == "Media3", modifier = Modifier.testTag(MobileTags.engineSwitch)) {
                Text(stringResource(R.string.engine_switch) + " · " + target)
            }
            if (!canMpv && target == "libmpv") Secondary(stringResource(R.string.unavailable))
        }
    }
}

@Composable
private fun SubtitleImport(player: PlayerViewModel) {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching { context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            player.addSubtitle(uri.toString(), runCatching { context.documentName(uri) }.getOrNull())
        }
    }
    OutlinedButton(onClick = { launcher.launch(arrayOf("application/x-subrip", "text/*", "application/octet-stream")) }) {
        Text(stringResource(R.string.external_subtitle))
    }
}

@Composable
private fun ProviderPicker(player: PlayerViewModel, title: String, subtitles: Boolean) {
    val locale = LocalLocale.current
    val loaded by produceState(emptyList<RexModule>()) {
        value = viewRequest { player.modules() }.data.orEmpty().filter { module ->
            module.capabilities.any { it.contains(if (subtitles) "subtitle" else "danmu", true) }
        }
    }
    var provider by remember { mutableStateOf<String?>(null) }
    var keyword by remember(title) { mutableStateOf(title) }
    var result by remember { mutableStateOf(UiState<List<JsonObject>>()) }
    var episodes by remember { mutableStateOf<List<JsonObject>>(emptyList()) }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val id = provider ?: loaded.firstOrNull()?.installId
    if (loaded.isNotEmpty()) {
        val label = stringResource(if (subtitles) R.string.online_subtitle else R.string.danmu_search)
        SectionTitle(label)
        ChoiceField(stringResource(R.string.modules), loaded.map { it.installId to it.title }, id) { provider = it }
        OutlinedTextField(keyword, { keyword = it }, label = { Text(stringResource(R.string.search)) }, singleLine = true)
        Button(enabled = id != null && !result.loading, onClick = {
            val source = id ?: return@Button
            result = UiState(loading = true)
            episodes = emptyList()
            scope.launch {
                result = viewRequest {
                    if (subtitles) player.searchSubtitles(source, keyword, locale) else player.searchDanmu(source, keyword, locale)
                }
            }
        }) { Text(stringResource(R.string.search)) }
        LoadFeedback(result)
        result.data.orEmpty().forEach { row ->
            TextButton(onClick = {
                val source = id ?: return@TextButton
                scope.launch {
                    val loadedResult = viewRequest {
                        if (subtitles) row.string("candidateId")?.let { player.useSubtitle(it) }
                        else {
                            episodes = row["episodes"].objects()
                            if (episodes.isEmpty()) row.string("animeRef")?.let { episodes = player.danmuEpisodes(source, it, locale) }
                        }
                    }
                    loadedResult.error?.let { snackbar.showSnackbar(it.message) }
                }
            }) { Text(row.string(if (subtitles) "title" else "animeTitle") ?: "RexScript") }
        }
        if (!subtitles) episodes.forEach { row ->
            TextButton(onClick = {
                val source = id ?: return@TextButton
                scope.launch {
                    val result = viewRequest { player.loadDanmu(source, row.string("episodeRef"), locale) }
                    result.error?.let { snackbar.showSnackbar(it.message) }
                }
            }) { Text(row.string("episodeTitle").orEmpty()) }
        }
    }
}

internal fun parseDanmu(text: String): List<DanmuComment> {
    val json = runCatching { rexUiJson.parseToJsonElement(text) }.getOrNull()
    if (json != null) {
        val nodes = if (json is JsonArray) json else json.asObject()["comments"]
        return nodes.objects().mapNotNull { item ->
            DanmuComment(item.string("p") ?: return@mapNotNull null, item.string("m") ?: return@mapNotNull null)
        }
    }
    return Regex("""<d\s+p="([^"]{1,256})"[^>]*>([^<]{1,1000})</d>""").findAll(text).take(50_000).map {
        val values = it.groupValues[1].split(',')
        val color = values.getOrNull(3)?.toIntOrNull() ?: 0xFFFFFF
        val mode = values.getOrNull(1) ?: "1"
        DanmuComment("${values.firstOrNull() ?: "0"},$mode,$color",
            it.groupValues[2].replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
    }.toList()
}

@Composable
private fun SegmentEditor(player: PlayerViewModel, segments: List<SkipSegment>, enabled: Boolean) {
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    var start by remember { mutableStateOf<Long?>(null) }
    var end by remember { mutableStateOf<Long?>(null) }
    var edit by remember { mutableStateOf<String?>(null) }
    var kind by remember { mutableStateOf("intro") }
    val choices = listOf("intro" to R.string.intro, "credits" to R.string.outro, "recap" to R.string.recap,
        "preview" to R.string.segment_preview, "clips" to R.string.clips)
    if (enabled) {
        Secondary(stringResource(R.string.segment_ready))
        Row {
            TextButton(onClick = { start = player.tick.value.positionMs }) { Text(stringResource(R.string.start_mark)) }
            TextButton(onClick = { end = player.tick.value.positionMs }) { Text(stringResource(R.string.end_mark)) }
        }
        Secondary((start?.let(::formatPlaybackTime) ?: "—") + " / " + (end?.let(::formatPlaybackTime) ?: "—"))
        ChoiceField(stringResource(R.string.segments), choices.map { it.first to stringResource(it.second) }, kind) { kind = it }
        TextButton(enabled = start != null && end != null && (end ?: 0) - (start ?: 0) >= 2_000, onClick = {
            val first = start ?: return@TextButton
            val last = end ?: return@TextButton
            scope.launch {
                val result = viewRequest { player.saveSegment(kind, first, last, edit) }
                result.error?.let { snackbar.showSnackbar(it.message) } ?: run { start = null; end = null; edit = null }
            }
        }) { Text(stringResource(R.string.save)) }
    }
    segments.forEach { segment ->
        ListItem(headlineContent = { Text(segment.kind + " · " + segment.source) },
            supportingContent = { Secondary(formatPlaybackTime((segment.start * 1000).toLong()) + " – " + formatPlaybackTime((segment.end * 1000).toLong())) },
            trailingContent = { if (enabled && segment.source == "manual") Row {
                GlyphButton("✎", stringResource(R.string.edit)) {
                    start = (segment.start * 1000).toLong(); end = (segment.end * 1000).toLong(); kind = segment.kind; edit = segment.id
                }
                GlyphButton("×", stringResource(R.string.remove)) { scope.launch {
                    val result = viewRequest { player.removeSegment(segment.id) }
                    result.error?.let { snackbar.showSnackbar(it.message) }
                } }
            } })
    }
}
