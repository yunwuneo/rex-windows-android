@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.player.*
import com.rex.android.feature.shared.*
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*
import kotlin.math.roundToInt

internal val TvPanel.shortLabel get() = when (this) {
    TvPanel.SOURCE -> R.string.tv_source_tab
    TvPanel.EPISODES -> R.string.tv_episodes_tab
    TvPanel.AUDIO -> R.string.tv_audio
    TvPanel.SUBTITLES -> R.string.tv_subtitles
    TvPanel.DANMU -> R.string.tv_danmu
    TvPanel.VIDEO -> R.string.tv_video_tab
    TvPanel.INFO -> R.string.tv_info_tab
    TvPanel.SEGMENTS -> R.string.tv_segments
}
private val TvPanel.title get() = when (this) {
    TvPanel.SOURCE -> R.string.tv_sources
    TvPanel.EPISODES -> R.string.tv_episodes
    TvPanel.VIDEO -> R.string.tv_video
    TvPanel.INFO -> R.string.tv_info
    else -> shortLabel
}

private val drawerSections = listOf(
    TvPanel.EPISODES, TvPanel.SOURCE, TvPanel.SUBTITLES, TvPanel.AUDIO,
    TvPanel.VIDEO, TvPanel.DANMU, TvPanel.SEGMENTS, TvPanel.INFO,
)

private const val DrawerClose = "player-close-drawer"
private const val DrawerSave = "player-save"
private const val DrawerSectionPrefix = "player-panel:"
private val TvPanel.focusId get() = "$DrawerSectionPrefix$name"

private class DrawerOptions {
    val positions = mutableStateMapOf<String, Float>()
    val selected = mutableStateMapOf<String, Boolean>()
    var onFocus: (String) -> Unit = {}
    fun inDisplayOrder() = positions.entries.sortedBy { it.value }.map { it.key }
}

private val LocalDrawerOptions = compositionLocalOf<DrawerOptions?> { null }

@Composable
private fun DrawerOptionsContent(options: DrawerOptions, onFocus: (String) -> Unit, content: @Composable () -> Unit) {
    SideEffect { options.onFocus = onFocus }
    CompositionLocalProvider(LocalDrawerOptions provides options) {
        content()
    }
}

@Composable
private fun Modifier.drawerOption(id: String, selected: Boolean, enabled: Boolean): Modifier {
    val options = LocalDrawerOptions.current ?: return this
    if (!enabled) return this
    DisposableEffect(options, id) {
        onDispose {
            options.positions.remove(id)
            options.selected.remove(id)
        }
    }
    SideEffect { options.selected[id] = selected }
    return onGloballyPositioned { options.positions[id] = it.positionInParent().y }
        .onFocusChanged { if (it.isFocused) options.onFocus(id) }
}

internal class TvAdjustments {
    var audio by mutableStateOf<String?>(null)
    var primary by mutableStateOf<String?>(null)
    var secondary by mutableStateOf<String?>(null)
    var subtitleChosen by mutableStateOf(false)
    var audioDelay by mutableDoubleStateOf(0.0)
    var subtitleDelay by mutableDoubleStateOf(0.0)
    var tuning by mutableStateOf(VideoTuning())
    var style by mutableStateOf<SubtitleStyle?>(null)
    var shader by mutableStateOf<ShaderPreset?>(null)
    fun resetTracks() { audio = null; primary = null; secondary = null; subtitleChosen = false }
}

internal fun tvDanmuDefaults(settings: Map<String, JsonElement>) = DanmuSettings(
    enabled = settings.tvBool("danmu.enabled", true),
    opacity = settings.tvNumber("danmu.opacity", .85f).coerceIn(.1f, 1f),
    maxLines = settings.tvNumber("danmu.maxLines", 8f).toInt().coerceIn(1, 20),
    lineSpacing = settings.tvNumber("danmu.lineSpacing", 1.12f),
    allowTop = settings.tvBool("danmu.allowTop", true),
    allowBottom = settings.tvBool("danmu.allowBottom", true),
    allowScroll = settings.tvBool("danmu.allowScroll", true),
    keywordFilters = (settings["danmu.keywordFilters"] as? JsonArray).orEmpty()
        .mapNotNull { (it as? JsonPrimitive)?.contentOrNull },
)

@Composable
internal fun TvPlayerDrawer(modifier: Modifier, panel: TvPanel, open: (TvPanel, Boolean) -> Unit, close: () -> Unit,
                            player: PlayerViewModel, snapshot: PlayerSnapshot, media: PlaybackPresentation,
                            changes: TvAdjustments, danmu: DanmuSettings, setDanmu: (DanmuSettings) -> Unit,
                            settings: Map<String, JsonElement>, locale: String, mpv: Boolean, browse: Boolean, entry: Int,
                            memory: TvFocusStack<TvPanel>, seek: (Long) -> Unit, announce: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val saved = stringResource(R.string.tv_saved_default)
    val tracks = snapshot.tracks
    val audio = changes.audio ?: tracks.firstOrNull { it.kind == "audio" && it.selected }?.id
    val selectedSubtitles = tracks.filter { it.kind == "subtitle" && it.selected }
    val primary = if (changes.subtitleChosen) changes.primary else selectedSubtitles.firstOrNull()?.id
    val secondary = if (changes.subtitleChosen) changes.secondary else selectedSubtitles.getOrNull(1)?.id
    fun selectSubtitles(main: String?, auxiliary: String?) {
        changes.primary = main
        changes.secondary = auxiliary
        changes.subtitleChosen = true
        player.selectTracks(audio, main, auxiliary)
    }
    val colors = LocalRexColors.current
    val available = snapshot.phase in setOf(PlaybackPhase.PLAYING, PlaybackPhase.PAUSED, PlaybackPhase.BUFFERING,
        PlaybackPhase.FAILED, PlaybackPhase.ENDED)
    val subtitleStyle = changes.style ?: SubtitleStyle(
        size = settings.tvNumber("subtitle.fontSize", 42f).toInt(),
        color = settings.tvString("subtitle.color") ?: "#FFFFFF",
        outline = settings.tvNumber("subtitle.strokeWidth", 2f).toInt(),
        position = settings.tvNumber("subtitle.positionY", 90f).toInt(),
        overrideAss = !settings.tvBool("subtitle.useEmbeddedStyle", true),
        backgroundOpacity = settings.tvNumber("subtitle.bgOpacity", 0f),
        bitmapScale = settings.tvNumber("subtitle.imageScale", 1f),
    )
    val shader = changes.shader ?: ShaderPreset.entries.firstOrNull {
        it.name.equals(settings.tvString("video.enhancement"), true)
    } ?: ShaderPreset.OFF
    val defaults = when (panel) {
        TvPanel.VIDEO -> mapOf("controls.defaultRate" to JsonPrimitive(snapshot.rate), "video.aspectMode" to
            JsonPrimitive(if (snapshot.videoFit == VideoFit.ZOOM) "fill" else snapshot.videoFit.name.lowercase()))
        TvPanel.SUBTITLES -> mapOf("subtitle.fontSize" to JsonPrimitive(subtitleStyle.size))
        TvPanel.DANMU -> mapOf("danmu.enabled" to JsonPrimitive(danmu.enabled),
            "danmu.opacity" to JsonPrimitive(danmu.opacity), "danmu.maxLines" to JsonPrimitive(danmu.maxLines),
            "danmu.allowScroll" to JsonPrimitive(danmu.allowScroll), "danmu.allowTop" to JsonPrimitive(danmu.allowTop),
            "danmu.allowBottom" to JsonPrimitive(danmu.allowBottom))
        TvPanel.INFO -> mapOf("video.enhancement" to JsonPrimitive(shader.name.lowercase()))
        else -> emptyMap()
    }
    val targets = LocalTvFocus.current
    val options = remember(panel) { DrawerOptions() }
    val sectionIds = drawerSections.map { it.focusId }
    var focused by remember { mutableStateOf<String?>(null) }
    var lastSection by remember(panel) { mutableStateOf(panel.focusId) }
    fun contentTarget(): String {
        val order = options.inDisplayOrder()
        return memory.target(panel)?.takeIf { it in order }
            ?: order.firstOrNull { options.selected[it] == true }
            ?: order.firstOrNull()
            ?: if (defaults.isEmpty()) DrawerClose else DrawerSave
    }
    fun navigate(key: TvRemote): String? {
        val body = options.inDisplayOrder()
        val footer = listOfNotNull(DrawerSave.takeIf { defaults.isNotEmpty() }, DrawerClose)
        val order = body + footer.first()
        val section = sectionIds.indexOf(focused)
        val option = order.indexOf(focused)
        return if (focused in footer) {
            when (key) {
                TvRemote.UP -> body.lastOrNull()
                TvRemote.LEFT -> if (focused == DrawerClose && defaults.isNotEmpty()) DrawerSave else lastSection
                TvRemote.RIGHT -> if (focused == DrawerSave) DrawerClose else null
                else -> null
            }
        } else if (section >= 0) {
            when (key) {
                TvRemote.UP -> sectionIds.getOrNull(section - 1)
                TvRemote.DOWN -> sectionIds.getOrNull(section + 1)
                TvRemote.RIGHT -> contentTarget()
                else -> null
            }
        } else {
            when (key) {
                TvRemote.UP -> order.getOrNull(option - 1)
                TvRemote.DOWN -> order.getOrNull(option + 1)
                TvRemote.LEFT -> lastSection
                else -> null
            }
        }
    }
    LaunchedEffect(panel, entry) {
        withFrameNanos { }
        withFrameNanos { }
        val target = if (browse) panel.focusId else contentTarget()
        if (targets?.request(target) != true) targets?.request(panel.focusId)
    }
    val panelScroll = remember { mutableMapOf<TvPanel, ScrollState>() }
    val bodyScroll = panelScroll.getOrPut(panel) { ScrollState(0) }
    Row(modifier.padding(end = TvHorizontalSafe, top = TvVerticalSafe, bottom = TvVerticalSafe)
        .widthIn(max = 630.dp).fillMaxWidth(.92f).fillMaxHeight().testTag(TvTags.PLAYER_DRAWER)
        .background(colors.surface, LocalRexShapes.current.panel).rexOverlaySurface(3).padding(12.dp)
        .onPreviewKeyEvent {
            val event = it.nativeKeyEvent
            val key = tvRemote(event.keyCode)
            when (key) {
                TvRemote.LEFT, TvRemote.RIGHT, TvRemote.UP, TvRemote.DOWN -> {
                    if (focused?.startsWith("adjust:") == true && (key == TvRemote.LEFT || key == TvRemote.RIGHT)) {
                        false
                    } else {
                        if (event.action == KeyEvent.ACTION_DOWN) navigate(key)?.let { id -> targets?.request(id) }
                        true
                    }
                }
                else -> false
            }
        }, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Column(Modifier.widthIn(max = 180.dp).weight(.42f).fillMaxHeight().verticalScroll(rememberScrollState())
            .padding(horizontal = 4.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TvText(stringResource(R.string.tv_player_settings), style = LocalRexTypography.current.emphasis, lines = 2)
            drawerSections.forEach { section ->
                TvDrawerButton(stringResource(section.shortLabel), section.focusId,
                    modifier = Modifier.onFocusChanged {
                        if (it.isFocused) {
                            focused = section.focusId
                            lastSection = section.focusId
                            if (section != panel) open(section, true)
                        }
                    }, selected = section == panel) {
                    if (section == panel) targets?.request(contentTarget()) else open(section, false)
                }
            }
        }
        Spacer(Modifier.fillMaxHeight().width(1.dp).background(colors.lineStrong))
        Column(Modifier.weight(1f).fillMaxHeight().padding(horizontal = 4.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)) {
            TvTitle(stringResource(panel.title))
            TvCaption(stringResource(R.string.tv_current_playback))
            key(panel) {
                CompositionLocalProvider(LocalDrawerOptions provides options) {
                    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(bodyScroll).padding(5.dp),
                        verticalArrangement = Arrangement.spacedBy(7.dp)) {
                        DrawerOptionsContent(options, { id ->
                            focused = id
                            memory.record(panel, id)
                        }) {
                            when (panel) {
                                TvPanel.SOURCE -> TvPlayerSources(player, media, snapshot)
                                TvPanel.EPISODES -> TvPlayerEpisodes(player, media, close)
                                TvPanel.AUDIO -> {
                                    TvTracks(tracks.filter { it.kind == "audio" }, audio, false, "audio") {
                                        changes.audio = it
                                        player.selectTracks(it, primary, secondary)
                                    }
                                    if (snapshot.engineKind == PlayerEngineKind.LIBMPV) TvStepRow(
                                        stringResource(R.string.tv_audio_delay), "%.1f s".format(changes.audioDelay), "audio-delay",
                                    ) {
                                        changes.audioDelay = (changes.audioDelay + it * .1).coerceIn(-10.0, 10.0)
                                        player.delays(changes.audioDelay, changes.subtitleDelay)
                                    }
                                }
                                TvPanel.SUBTITLES -> {
                                    val subtitles = tracks.filter { it.kind == "subtitle" }
                                    TvTitle(stringResource(R.string.tv_primary_subtitles))
                                    TvTracks(subtitles, primary, true, "primary") {
                                        selectSubtitles(it, secondary?.takeIf { current -> current != it })
                                    }
                                    if (snapshot.capabilities.supportsDualSubtitles) {
                                        TvTitle(stringResource(R.string.tv_secondary_subtitles))
                                        val mainBitmap = subtitles.any { it.id == primary && it.bitmap }
                                        val bitmapConflict = mainBitmap && subtitles.any { it.id != primary && it.bitmap }
                                        if (bitmapConflict || snapshot.warning?.contains("bitmap", true) == true) {
                                            TvCaption(stringResource(R.string.tv_dual_bitmap),
                                                Modifier.testTag(TvTags.BITMAP_WARNING), color = colors.warning)
                                            TvDrawerButton(stringResource(R.string.tv_disable_secondary), "subtitle-off") {
                                                selectSubtitles(primary, null)
                                            }
                                        }
                                        TvTracks(subtitles.filter { it.id != primary }, secondary, true, "secondary",
                                            allowed = { !mainBitmap || !it.bitmap }) { selectSubtitles(primary, it) }
                                        TvStepRow(stringResource(R.string.tv_subtitle_delay), "%.1f s".format(changes.subtitleDelay),
                                            "subtitle-delay") {
                                            changes.subtitleDelay = (changes.subtitleDelay + it * .1).coerceIn(-10.0, 10.0)
                                            player.delays(changes.audioDelay, changes.subtitleDelay)
                                        }
                                    } else {
                                        TvCaption(stringResource(R.string.tv_dual_subtitles))
                                        TvEngineSwitch(snapshot, mpv, available) { player.switchEngine(it) }
                                    }
                                    TvStepRow(stringResource(R.string.tv_subtitle_size), "${subtitleStyle.size} sp", "subtitle-size") {
                                        val updated = subtitleStyle.copy(size = (subtitleStyle.size + it * 2).coerceIn(18, 72))
                                        changes.style = updated
                                        player.subtitleStyle(updated)
                                    }
                                }
                                TvPanel.DANMU -> {
                                    TvPlayerToggle(stringResource(R.string.tv_danmu), "danmu-toggle", danmu.enabled) {
                                        setDanmu(danmu.copy(enabled = it))
                                    }
                                    TvStepRow(stringResource(R.string.tv_opacity), "${(danmu.opacity * 100).roundToInt()}%", "danmu-opacity") {
                                        setDanmu(danmu.copy(opacity = (danmu.opacity + it * .05f).coerceIn(.1f, 1f)))
                                    }
                                    TvStepRow(stringResource(R.string.tv_danmu_lines), "${danmu.maxLines}", "danmu-lines") {
                                        setDanmu(danmu.copy(maxLines = (danmu.maxLines + it).coerceIn(1, 20)))
                                    }
                                    TvPlayerToggle(stringResource(R.string.tv_danmu_scroll), "danmu-scroll", danmu.allowScroll) {
                                        setDanmu(danmu.copy(allowScroll = it))
                                    }
                                    TvPlayerToggle(stringResource(R.string.tv_danmu_top), "danmu-top", danmu.allowTop) {
                                        setDanmu(danmu.copy(allowTop = it))
                                    }
                                    TvPlayerToggle(stringResource(R.string.tv_danmu_bottom), "danmu-bottom", danmu.allowBottom) {
                                        setDanmu(danmu.copy(allowBottom = it))
                                    }
                                    TvDanmuSources(player, media, locale)
                                }
                                TvPanel.VIDEO -> {
                                    TvTitle(stringResource(R.string.tv_speed))
                                    listOf(.5f, .75f, 1f, 1.25f, 1.5f, 1.75f, 2f).forEach { rate ->
                                        TvDrawerButton("${rate}×", "rate:$rate", selected = snapshot.rate == rate) { player.speed(rate) }
                                    }
                                    TvTitle(stringResource(R.string.tv_fit))
                                    VideoFit.entries.forEach { option ->
                                        val label = listOf(R.string.tv_fit, R.string.tv_zoom, R.string.tv_stretch, R.string.tv_original)[option.ordinal]
                                        TvDrawerButton(stringResource(label), "fit:$option", selected = option == snapshot.videoFit) {
                                            player.fit(option)
                                        }
                                    }
                                }
                                TvPanel.INFO -> {
                                    TvEngineSwitch(snapshot, mpv, available) { player.switchEngine(it) }
                                    TvCaption(snapshot.tvEngineLabel, Modifier.testTag("player_engine_badge"))
                                    val spec = snapshot.specs
                                    TvCaption(listOfNotNull(
                                        "${spec.width} × ${spec.height}".takeIf { spec.width > 0 },
                                        "%.3f Hz".format(spec.fps).takeIf { spec.fps > 0 },
                                        spec.dynamicRange, spec.codec, spec.audio,
                                    ).joinToString(" · "))
                                    snapshot.localizedPlaybackError()?.let { TvCaption(it, color = colors.warning) }
                                    if (snapshot.engineKind == PlayerEngineKind.LIBMPV) {
                                        val names = listOf(R.string.tv_brightness, R.string.tv_contrast, R.string.tv_saturation, R.string.tv_gamma)
                                        names.forEachIndexed { index, id ->
                                            val tone = changes.tuning
                                            val value = listOf(tone.brightness, tone.contrast, tone.saturation, tone.gamma)[index]
                                            TvStepRow(stringResource(id), value.toString(), "video:$index") {
                                                val next = (value + it * 5).coerceIn(-100, 100)
                                                changes.tuning = when (index) {
                                                    0 -> tone.copy(brightness = next)
                                                    1 -> tone.copy(contrast = next)
                                                    2 -> tone.copy(saturation = next)
                                                    else -> tone.copy(gamma = next)
                                                }
                                                player.tuning(changes.tuning)
                                            }
                                        }
                                        TvPlayerChoice(stringResource(R.string.tv_shader), "shader", shader.name,
                                            ShaderPreset.entries.map { it.name to if (it == ShaderPreset.OFF) stringResource(R.string.tv_off)
                                            else it.name.replace('_', ' ') }) {
                                            changes.shader = ShaderPreset.valueOf(it)
                                            player.shader(requireNotNull(changes.shader))
                                        }
                                    }
                                }
                                TvPanel.SEGMENTS -> {
                                    if (snapshot.skipSegments.isEmpty()) TvCaption(stringResource(R.string.tv_empty))
                                    snapshot.skipSegments.forEach { segment ->
                                        val name = stringResource(segment.kind.tvSegmentLabel)
                                        val time = formatPlaybackTime((segment.end * 1000).toLong())
                                        TvDrawerButton("$name · $time", "skip:${segment.id}") {
                                            seek((segment.end * 1000).toLong())
                                            close()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                if (defaults.isNotEmpty()) TvDrawerButton(stringResource(R.string.tv_save_default), DrawerSave,
                    modifier = Modifier.weight(1f).onFocusChanged { if (it.isFocused) focused = DrawerSave }) {
                    scope.launch { announce(tvRequest { player.setDefaults(defaults) }.error?.message ?: saved) }
                }
                TvDrawerButton(stringResource(R.string.tv_close), DrawerClose, modifier = Modifier.weight(1f)
                    .onFocusChanged { if (it.isFocused) focused = DrawerClose }, click = close)
            }
        }
    }
}

@Composable
private fun TvPlayerSources(player: PlayerViewModel, media: PlaybackPresentation, snapshot: PlayerSnapshot) {
    val item = media.item
    val script = media.script
    var retry by remember { mutableIntStateOf(0) }
    val sources by produceState(UiState<List<com.rex.android.core.model.MediaSource>>(loading = item != null), item?.id, retry) {
        value = if (item != null) tvRequest { player.sources(item) } else UiState()
    }
    if (sources.loading) TvCaption(stringResource(R.string.tv_loading))
    sources.error?.let {
        TvCaption(it.message)
        TvDrawerButton(stringResource(R.string.tv_retry), "player-source-retry") { retry++ }
    }
    if (!sources.loading && sources.error == null && sources.data.isNullOrEmpty() && script?.options.isNullOrEmpty()) {
        TvCaption(stringResource(R.string.tv_no_sources))
    }
    script?.options.orEmpty().forEachIndexed { index, source ->
        val candidate = source.string("candidateId") ?: return@forEachIndexed
        TvDrawerButton(source.string("title") ?: source.string("name") ?: candidate, "source:script:$index",
            selected = candidate == script?.candidate) {
            script?.let { player.openScript(it.copy(candidate = candidate), replaceSource = snapshot.firstFrameRendered) }
        }
    }
    sources.data.orEmpty().forEach { source ->
        TvDrawerButton(source.tvLabel(), "source:${source.id}", selected = source.id == (snapshot.mediaSourceId ?: media.sourceId)) {
            if (item != null) player.openCatalog(item, source.id, replaceSource = snapshot.firstFrameRendered, episodes = media.episodes)
        }
    }
}

@Composable
private fun TvPlayerEpisodes(player: PlayerViewModel, media: PlaybackPresentation, close: () -> Unit) {
    if (media.episodes.isEmpty() && media.script?.episodes.isNullOrEmpty()) TvCaption(stringResource(R.string.tv_empty))
    media.episodes.forEach { episode ->
        TvDrawerButton(episode.name, "episode:${episode.id}", selected = episode.id == media.item?.id) {
            close()
            player.openCatalog(episode, episodes = media.episodes)
        }
    }
    media.script?.episodes.orEmpty().forEach { episode ->
        TvDrawerButton(episode.title, "episode:script:${episode.id}", selected = episode.id == media.script?.item?.id) {
            close()
            player.openScriptEpisode(episode)
        }
    }
}

@Composable
private fun TvTracks(tracks: List<PlayerTrack>, selected: String?, off: Boolean, id: String,
                     allowed: (PlayerTrack) -> Boolean = { true }, change: (String?) -> Unit) {
    if (off) TvDrawerButton(stringResource(R.string.tv_off), "track:$id:off", selected = selected == null) { change(null) }
    if (tracks.isEmpty()) TvCaption(stringResource(R.string.tv_no_track))
    tracks.forEach { track ->
        val title = listOfNotNull(track.title, track.language, track.codec).distinct().joinToString(" · ").ifBlank { track.id }
        TvDrawerButton(title, "track:$id:${track.id}", selected = selected == track.id, enabled = allowed(track)) { change(track.id) }
    }
}

@Composable
private fun TvEngineSwitch(snapshot: PlayerSnapshot, mpv: Boolean, available: Boolean, switch: (PlayerEngineKind) -> Unit) {
    val next = if (snapshot.engineKind == PlayerEngineKind.MEDIA3) PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3
    val supported = mpv || next != PlayerEngineKind.LIBMPV
    TvButton(stringResource(R.string.tv_switch_engine, next.tvLabel), { switch(next) },
        Modifier.fillMaxWidth().heightIn(min = 52.dp).testTag(TvTags.ENGINE)
            .drawerOption("engine-switch", false, supported && available), "engine-switch", enabled = supported && available)
    if (!supported) TvCaption("${next.tvLabel} · ${stringResource(R.string.tv_unsupported)}")
}

@Composable
private fun TvStepRow(label: String, value: String, id: String, update: (Int) -> Unit) {
    TvButton("$label · $value", { update(1) }, Modifier.fillMaxWidth().heightIn(min = 52.dp)
        .drawerOption("adjust:$id", false, true).onPreviewKeyEvent {
        val event = it.nativeKeyEvent
        val delta = when (event.keyCode) { KeyEvent.KEYCODE_DPAD_LEFT -> -1; KeyEvent.KEYCODE_DPAD_RIGHT -> 1; else -> 0 }
        if (delta == 0) false else {
            if (event.action == KeyEvent.ACTION_DOWN) update(delta)
            true
        }
    }, "adjust:$id")
}

@Composable
private fun TvDrawerButton(text: String, id: String, modifier: Modifier = Modifier,
                           selected: Boolean = false, enabled: Boolean = true, click: () -> Unit) {
    TvButton(text, click, modifier.fillMaxWidth().heightIn(min = 48.dp).drawerOption(id, selected, enabled)
        .semantics { this.selected = selected },
        id, selected, enabled)
}

@Composable
private fun TvPlayerToggle(label: String, id: String, value: Boolean, change: (Boolean) -> Unit) {
    val status = stringResource(if (value) R.string.tv_on else R.string.tv_off)
    TvDrawerButton("$label · $status", id, selected = value) { change(!value) }
}

@Composable
private fun TvPlayerChoice(label: String, id: String, value: String, items: List<Pair<String, String>>, change: (String) -> Unit) {
    var opened by remember { mutableStateOf(false) }
    val current = items.firstOrNull { it.first == value }?.second ?: value
    TvDrawerButton("$label · $current", id) { opened = true }
    if (opened) CompositionLocalProvider(LocalDrawerOptions provides null) {
        TvDialog(label, { opened = false }) {
            items.forEach { (key, name) ->
                TvDrawerButton(name, "option:$id:$key", selected = value == key) {
                    change(key)
                    opened = false
                }
            }
        }
    }
}

@Composable
private fun TvDanmuSources(player: PlayerViewModel, media: PlaybackPresentation, locale: String) {
    val scope = rememberCoroutineScope()
    var opened by remember { mutableStateOf(false) }
    TvDrawerButton(stringResource(R.string.tv_danmu_source), "danmu-source") { opened = true }
    if (opened) {
        val modules by produceState(emptyList<com.rex.android.core.model.RexModule>()) {
            value = tvRequest { player.modules() }.data.orEmpty().filter { module ->
                module.capabilities.any { it.contains("danmu", true) } || module.metadata["danmu"] != null
            }
        }
        var query by remember { mutableStateOf(media.title) }
        var source by remember { mutableStateOf<String?>(null) }
        var results by remember { mutableStateOf(UiState<List<JsonObject>>()) }
        var episodes by remember { mutableStateOf<List<JsonObject>>(emptyList()) }
        CompositionLocalProvider(LocalDrawerOptions provides null) {
        TvDialog(stringResource(R.string.tv_danmu_source), { opened = false }) {
            TvInput(stringResource(R.string.tv_query), query, { query = it }, Modifier.fillMaxWidth())
            modules.forEach { module ->
                TvDrawerButton(module.title, "danmu:${module.installId}", selected = source == module.installId) {
                    source = module.installId
                    results = UiState(loading = true)
                    episodes = emptyList()
                    scope.launch {
                        val data = tvRequest { player.searchDanmu(module.installId, query, locale) }
                        if (source == module.installId) results = data
                    }
                }
            }
            results.error?.let { TvCaption(it.message) }
            if (results.loading) TvCaption(stringResource(R.string.tv_loading))
            results.data.orEmpty().forEachIndexed { index, row ->
                TvDrawerButton(row.string("title") ?: row.string("name").orEmpty(), "danmu-result:$index") {
                    source?.let { id -> scope.launch {
                        episodes = row["episodes"].objects().ifEmpty {
                            val ref = row.string("animeRef")
                            if (ref == null) listOf(row) else tvRequest { player.danmuEpisodes(id, ref, locale) }.data.orEmpty()
                        }
                    } }
                }
            }
            episodes.forEachIndexed { index, episode ->
                TvDrawerButton(episode.string("title") ?: episode.string("name") ?: "${index + 1}", "danmu-episode:$index") {
                    source?.let { id -> scope.launch {
                        val result = tvRequest { player.loadDanmu(id, episode.string("episodeRef"), locale) }
                        if (result.error == null) opened = false else results = UiState(error = result.error)
                    } }
                }
            }
        }
        }
    }
}
