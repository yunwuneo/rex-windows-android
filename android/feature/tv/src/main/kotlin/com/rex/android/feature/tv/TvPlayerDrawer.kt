@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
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
internal fun TvPlayerDrawer(modifier: Modifier, panel: TvPanel, open: (TvPanel) -> Unit, close: () -> Unit,
                            player: PlayerViewModel, snapshot: PlayerSnapshot, media: PlaybackPresentation,
                            changes: TvAdjustments, danmu: DanmuSettings, setDanmu: (DanmuSettings) -> Unit,
                            settings: Map<String, JsonElement>, locale: String, mpv: Boolean, focused: String,
                            announce: (String) -> Unit) {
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
    Box(modifier.fillMaxHeight().width(360.dp).testTag(TvTags.PLAYER_DRAWER).rexOverlaySurface(3)
        .onPreviewKeyEvent {
            val event = it.nativeKeyEvent
            val firstTabInRow = focused == "player-panel:${TvPanel.SOURCE}" || focused == "player-panel:${TvPanel.DANMU}"
            val inTab = focused.startsWith("player-panel:")
            if (event.keyCode != KeyEvent.KEYCODE_DPAD_LEFT || focused.startsWith("adjust:") || inTab && !firstTabInRow) false
            else {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) close()
                true
            }
        }) {
        Spacer(Modifier.fillMaxHeight().width(1.dp).background(colors.lineStrong))
        val body = 10.dp
        Column(Modifier.fillMaxSize().padding(start = 10.dp, end = TvHorizontalSafe,
            top = TvVerticalSafe, bottom = TvVerticalSafe), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TvTitle(stringResource(panel.title))
            TvCaption(stringResource(R.string.tv_current_playback))
            TvPanel.entries.chunked(4).forEach { tabs ->
                Row(Modifier.fillMaxWidth().focusRestorer().focusGroup(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    tabs.forEachIndexed { index, tab ->
                        TvButton(stringResource(tab.shortLabel), { open(tab) }, Modifier.weight(1f).heightIn(min = 52.dp)
                            .focusProperties { if (index == tabs.lastIndex) right = FocusRequester.Cancel },
                            "player-panel:$tab", selected = tab == panel)
                    }
                }
            }
            key(panel) {
                LazyColumn(Modifier.weight(1f).fillMaxWidth().focusRestorer().focusGroup(),
                    contentPadding = PaddingValues(horizontal = 5.dp, vertical = 7.dp),
                    verticalArrangement = Arrangement.spacedBy(body)) {
                    item {
                        Column(verticalArrangement = Arrangement.spacedBy(body)) {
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
                                    TvBooleanSetting(stringResource(R.string.tv_danmu), "danmu-toggle", danmu.enabled) {
                                        setDanmu(danmu.copy(enabled = it))
                                    }
                                    TvStepRow(stringResource(R.string.tv_opacity), "${(danmu.opacity * 100).roundToInt()}%", "danmu-opacity") {
                                        setDanmu(danmu.copy(opacity = (danmu.opacity + it * .05f).coerceIn(.1f, 1f)))
                                    }
                                    TvStepRow(stringResource(R.string.tv_danmu_lines), "${danmu.maxLines}", "danmu-lines") {
                                        setDanmu(danmu.copy(maxLines = (danmu.maxLines + it).coerceIn(1, 20)))
                                    }
                                    TvBooleanSetting(stringResource(R.string.tv_danmu_scroll), "danmu-scroll", danmu.allowScroll) {
                                        setDanmu(danmu.copy(allowScroll = it))
                                    }
                                    TvBooleanSetting(stringResource(R.string.tv_danmu_top), "danmu-top", danmu.allowTop) {
                                        setDanmu(danmu.copy(allowTop = it))
                                    }
                                    TvBooleanSetting(stringResource(R.string.tv_danmu_bottom), "danmu-bottom", danmu.allowBottom) {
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
                                        TvPreferenceChoice(stringResource(R.string.tv_shader), "shader", shader.name,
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
                                            player.seekTo((segment.end * 1000).toLong())
                                            close()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if (defaults.isNotEmpty()) TvDrawerButton(stringResource(R.string.tv_save_default), "player-save") {
                scope.launch { announce(tvRequest { player.setDefaults(defaults) }.error?.message ?: saved) }
            }
            TvDrawerButton(stringResource(R.string.tv_close), "player-close-drawer", click = close)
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
    sources.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), { retry++ }, "player-source-retry") }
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
        Modifier.fillMaxWidth().heightIn(min = 52.dp).testTag(TvTags.ENGINE), "engine-switch", enabled = supported && available)
    if (!supported) TvCaption("${next.tvLabel} · ${stringResource(R.string.tv_unsupported)}")
}

@Composable
private fun TvStepRow(label: String, value: String, id: String, update: (Int) -> Unit) {
    TvButton("$label · $value", { update(1) }, Modifier.fillMaxWidth().heightIn(min = 52.dp).onPreviewKeyEvent {
        val event = it.nativeKeyEvent
        val delta = when (event.keyCode) { KeyEvent.KEYCODE_DPAD_LEFT -> -1; KeyEvent.KEYCODE_DPAD_RIGHT -> 1; else -> 0 }
        if (delta == 0) false else {
            if (event.action == KeyEvent.ACTION_DOWN) update(delta)
            true
        }
    }, "adjust:$id")
}

@Composable
private fun TvDrawerButton(text: String, id: String, selected: Boolean = false, enabled: Boolean = true, click: () -> Unit) {
    TvButton(text, click, Modifier.fillMaxWidth().heightIn(min = 52.dp), id, selected, enabled)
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
