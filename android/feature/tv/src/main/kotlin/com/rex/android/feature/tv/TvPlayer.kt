package com.rex.android.feature.tv

import com.rex.android.feature.shared.mpvAvailable
import android.os.SystemClock
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.player.*
import com.rex.android.feature.shared.PlayerViewModel
import com.rex.android.feature.shared.TrickplayPreview
import kotlinx.coroutines.delay

@Composable
fun TvPlayerScreen(player: PlayerViewModel, mediaId: String, active: Boolean, locale: String,
                   bindKeys: (((KeyEvent) -> Boolean)?) -> Unit, bindSmb: () -> Unit, onClose: () -> Unit) {
    val snapshot by player.snapshot.collectAsState()
    val tick by player.tick.collectAsState()
    val media by player.presentation.collectAsState()
    val settings by player.settings.collectAsState()
    val comments by player.comments.collectAsState()
    val error by player.error.collectAsState()
    val canMpv = mpvAvailable()
    val item = media.item
    val itemKey = item?.id ?: media.script?.item?.id ?: mediaId
    val sourceId = snapshot.mediaSourceId ?: media.sourceId
    val trickplay = if (settings.tvBool("player.timelinePreview", true)) {
        item?.trickplay?.get(sourceId)?.values?.maxByOrNull { it.width }
            ?: item?.trickplay?.values?.firstOrNull()?.values?.maxByOrNull { it.width }
    } else null
    val timeline = PlayerTimelineModel(tick.durationMs, tick.positionMs, tick.bufferedMs, item?.chapters.orEmpty(),
        snapshot.skipSegments, trickplay, item?.catalogId, item?.id, sourceId)
    val adjustments = remember(mediaId, itemKey) { TvAdjustments() }
    val danmuDefault = remember(settings, itemKey) { tvDanmuDefaults(settings) }
    var danmu by remember(danmuDefault, itemKey) { mutableStateOf(danmuDefault) }
    var osd by remember { mutableStateOf(TvOsd.HIDDEN) }
    var panel by remember { mutableStateOf<TvPanel?>(null) }
    var preview by remember(itemKey, snapshot.generation) { mutableStateOf<TvSeek?>(null) }
    var history by remember(itemKey, snapshot.generation) { mutableStateOf<TvSeek?>(null) }
    var heldSeek by remember(itemKey, snapshot.generation) { mutableStateOf(false) }
    var prompt by remember { mutableStateOf<SkipPrompt?>(null) }
    var seekEpoch by remember { mutableLongStateOf(0L) }
    var interaction by remember { mutableIntStateOf(0) }
    var explicitFocus by remember { mutableIntStateOf(0) }
    var target by remember { mutableStateOf("player-idle") }
    var drawerReturn by remember { mutableStateOf("player-more") }
    var timelineFocused by remember { mutableStateOf(false) }
    var backAt by remember { mutableLongStateOf(0L) }
    var notice by remember { mutableStateOf<String?>(null) }
    var noticeSerial by remember { mutableIntStateOf(0) }
    var focusId by remember { mutableStateOf("player-idle") }
    val targets = remember { TvFocusTargets { focusId = it } }
    val machine = remember { SkipOverlayStateMachine() }
    val failed = error != null || snapshot.phase == PlaybackPhase.FAILED
    val shareMissing = (error?.code ?: snapshot.errorCode).orEmpty().isMissingShare()
    val alternate = if (snapshot.engineKind == PlayerEngineKind.MEDIA3) PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3
    val exitText = stringResource(R.string.tv_exit_player)
    val noEpisode = stringResource(R.string.tv_no_episode)

    fun focus(id: String) { target = id; explicitFocus++ }
    fun announce(text: String) { notice = text; noticeSerial++ }
    fun show(mode: TvOsd, id: String) {
        osd = mode
        interaction++
        focus(id)
    }
    fun seek(ms: Long) {
        seekEpoch++
        player.coordinator.seek(ms.coerceIn(0L, tick.durationMs.coerceAtLeast(0)), snapshot.generation)
    }
    fun advanceSkip(action: SkipAction, elapsed: Long = 0) {
        if (!snapshot.firstFrameRendered) { prompt = null; return }
        val noticeMode = when (settings.tvString("player.skipAutoNotice")) {
            "none" -> SkipNotice.NONE
            "after" -> SkipNotice.AFTER
            else -> SkipNotice.BEFORE
        }
        val position = machine.advance(snapshot.generation, itemKey, tick.positionMs, snapshot.skipSegments,
            { kind ->
                val key = when (kind) {
                    "intro" -> "player.skipIntroMode"
                    "credits", "outro" -> "player.skipCreditsMode"
                    else -> "player.skipClipsMode"
                }
                when (settings.tvString(key)) { "auto" -> SkipMode.AUTO; "manual" -> SkipMode.MANUAL; else -> SkipMode.OFF }
            }, noticeMode, elapsed, snapshot.paused, seeking = preview != null,
            keepManual = settings.tvBool("player.skipKeepManualAfterCancel", true), action = action)
        if (position != null) seek(position)
        prompt = machine.prompt
    }
    fun commit() {
        val pending = preview ?: return
        preview = null
        history = pending
        seek(pending.position)
        interaction++
    }
    fun step(direction: Int) {
        if (tick.durationMs <= 0L) return
        val now = SystemClock.elapsedRealtime()
        val previous = preview ?: history?.takeIf { it.direction == direction && now - it.lastAt in 0..800 }
        preview = TvSeek.step(previous, direction, now, tick.positionMs, tick.durationMs)
        if (osd == TvOsd.HIDDEN || osd == TvOsd.TOP) show(TvOsd.TIMELINE, "player-timeline")
        else if (!timelineFocused) focus("player-timeline")
    }
    fun seekKey(event: KeyEvent, direction: Int) {
        if (event.action == KeyEvent.ACTION_DOWN) {
            heldSeek = event.repeatCount > 0
            step(direction)
        } else if (event.action == KeyEvent.ACTION_UP && heldSeek) {
            heldSeek = false
            commit()
        }
    }
    fun openPanel(next: TvPanel) {
        if (panel == null) drawerReturn = focusId.takeIf { it.startsWith("player-control:") } ?: "player-more"
        preview = null
        history = null
        panel = next
        focus("player-panel:$next")
    }
    fun closePanel() {
        panel = null
        if (failed) focus("player-error-main") else show(TvOsd.CONTROLS, drawerReturn)
    }
    fun adjacent(offset: Int) {
        val script = media.script
        if (script != null) {
            val index = script.episodes.indexOfFirst { it.id == script.item.id }
            script.episodes.getOrNull(index + offset)?.takeIf { index >= 0 }?.let {
                player.openScriptEpisode(it)
                return
            }
        } else {
            val index = media.episodes.indexOfFirst { it.id == item?.id }
            media.episodes.getOrNull(index + offset)?.takeIf { index >= 0 }?.let {
                player.openCatalog(it, episodes = media.episodes)
                return
            }
        }
        announce(noEpisode)
    }
    fun back() {
        val now = SystemClock.elapsedRealtime()
        when (tvPlayerBack(panel != null, preview != null, osd, prompt, backAt > 0 && now - backAt < 2000)) {
            TvPlayerBack.CLOSE_DRAWER -> closePanel()
            TvPlayerBack.CANCEL_SEEK -> { preview = null; history = null; interaction++ }
            TvPlayerBack.HIDE_OSD -> show(TvOsd.HIDDEN, "player-idle")
            TvPlayerBack.CANCEL_SKIP -> advanceSkip(SkipAction.CANCEL)
            TvPlayerBack.CONFIRM -> {
                if (failed) onClose()
                else { backAt = now; announce(exitText) }
            }
            TvPlayerBack.EXIT -> onClose()
        }
    }

    fun remote(event: KeyEvent): Boolean {
        val key = tvRemote(event.keyCode) ?: return false
        if (key == TvRemote.BACK) return false
        val down = event.action == KeyEvent.ACTION_DOWN
        val first = down && event.repeatCount == 0
        if (down) {
            interaction++
            backAt = 0L
        }
        when (key) {
            TvRemote.TOGGLE, TvRemote.PLAY, TvRemote.PAUSE -> {
                if (first) {
                    when (key) {
                        TvRemote.PLAY -> player.coordinator.play()
                        TvRemote.PAUSE -> player.coordinator.pause()
                        else -> player.toggle()
                    }
                    if (osd == TvOsd.HIDDEN && panel == null && !failed) show(TvOsd.CONTROLS, "player-play")
                }
                return true
            }
            TvRemote.MENU, TvRemote.CAPTIONS, TvRemote.NEXT, TvRemote.PREVIOUS -> {
                if (first) when (key) {
                    TvRemote.MENU -> if (panel != null) closePanel() else {
                        openPanel(TvPanel.INFO)
                        if (snapshot.firstFrameRendered && (canMpv || alternate == PlayerEngineKind.MEDIA3)) focus("engine-switch")
                    }
                    TvRemote.CAPTIONS -> openPanel(TvPanel.SUBTITLES)
                    TvRemote.NEXT -> adjacent(1)
                    TvRemote.PREVIOUS -> adjacent(-1)
                    else -> Unit
                }
                return true
            }
            TvRemote.REWIND, TvRemote.FORWARD -> {
                if (panel == null && !failed) seekKey(event, if (key == TvRemote.REWIND) -1 else 1)
                return true
            }
            else -> Unit
        }
        if (panel != null || failed) return false
        return when (key) {
            TvRemote.OK -> when {
                preview != null -> { if (first) commit(); true }
                osd == TvOsd.HIDDEN -> {
                    if (first) {
                        val skip = tvSkipShortcut(key, osd, panel, false, prompt)
                        if (skip != null) advanceSkip(skip) else {
                            player.toggle()
                            show(TvOsd.CONTROLS, "player-play")
                        }
                    }
                    true
                }
                else -> false
            }
            TvRemote.LEFT, TvRemote.RIGHT -> {
                if (osd == TvOsd.HIDDEN || osd == TvOsd.TIMELINE || timelineFocused) {
                    seekKey(event, if (key == TvRemote.LEFT) -1 else 1)
                    true
                } else false
            }
            TvRemote.UP, TvRemote.DOWN -> {
                if (osd == TvOsd.HIDDEN || osd == TvOsd.TIMELINE || osd == TvOsd.TOP && key == TvRemote.DOWN) {
                    if (first) {
                        commit()
                        if (key == TvRemote.UP) show(TvOsd.TOP, "player-top")
                        else if (osd == TvOsd.TOP) show(TvOsd.CONTROLS, "player-timeline")
                        else show(TvOsd.CONTROLS, "player-control:${TvPanel.EPISODES}")
                    }
                    true
                } else false
            }
            else -> false
        }
    }

    val updatedRemote by rememberUpdatedState<(KeyEvent) -> Boolean>(::remote)
    DisposableEffect(Unit) { bindKeys { updatedRemote(it) }; onDispose { bindKeys(null) } }
    BackHandler { back() }
    val skipTick by rememberUpdatedState<(Long) -> Unit>({ advanceSkip(SkipAction.TICK, it) })
    LaunchedEffect(snapshot.generation, itemKey, active) {
        if (!active) return@LaunchedEffect
        var last = SystemClock.elapsedRealtime()
        while (true) {
            delay(100)
            val now = SystemClock.elapsedRealtime()
            skipTick((now - last).coerceIn(0, 250))
            last = now
        }
    }
    LaunchedEffect(preview) {
        if (preview != null) { delay(800); commit() }
    }
    LaunchedEffect(osd, interaction, snapshot.paused, panel, failed, preview) {
        if (osd != TvOsd.HIDDEN && panel == null && !failed && preview == null) {
            delay(if (osd == TvOsd.TIMELINE) 1300 else 3500)
            show(TvOsd.HIDDEN, "player-idle")
        }
    }
    LaunchedEffect(noticeSerial) { if (notice != null) { delay(2500); notice = null } }
    LaunchedEffect(snapshot.generation) { adjustments.resetTracks() }
    LaunchedEffect(failed, canMpv, shareMissing) {
        if (failed && panel == null) {
            osd = TvOsd.HIDDEN
            focus("player-error-main")
        }
    }
    LaunchedEffect(target, explicitFocus) {
        repeat(4) {
            withFrameNanos { }
            if (targets.request(target)) return@LaunchedEffect
        }
    }
    CompositionLocalProvider(LocalTvFocus provides targets, LocalTvDrawer provides null) {
        Box(Modifier.fillMaxSize().background(Color.Black).onPreviewKeyEvent { remote(it.nativeKeyEvent) }) {
            if (active) RexPlayerSurfaceHost(player.coordinator, snapshot, Modifier.fillMaxSize())
            Box(Modifier.size(1.dp).align(Alignment.TopStart).tvTarget("player-idle").focusable(panel == null && !failed))
            DanmuCanvas(comments, tick.positionMs, snapshot.paused, seekEpoch, danmu,
                Modifier.fillMaxSize().padding(bottom = if (osd == TvOsd.CONTROLS) 54.dp else 0.dp))
            PixelDinoLoader(snapshot, settings.tvBool("player.startupLoadingAnimation", true), Modifier.align(Alignment.Center))
            StartupSpecHud(snapshot, Modifier.align(Alignment.TopStart).padding(start = TvHorizontalSafe,
                top = TvVerticalSafe + if (osd == TvOsd.TOP) 70.dp else 0.dp),
                enabled = osd in setOf(TvOsd.TOP, TvOsd.HIDDEN) && settings.tvBool("player.showStartupSpecHud", true))
            if (media.title.isNotBlank() && snapshot.phase == PlaybackPhase.BUFFERING && panel == null) {
                TvCaption(stringResource(R.string.tv_buffering),
                    Modifier.align(Alignment.TopEnd).padding(top = TvVerticalSafe, end = TvHorizontalSafe)
                        .rexOverlaySurface(1).padding(10.dp))
            }
            if (panel == null && !failed) {
                if (osd == TvOsd.TOP || osd == TvOsd.CONTROLS) {
                    Row(Modifier.align(Alignment.TopStart).padding(start = TvHorizontalSafe, top = TvVerticalSafe)
                        .rexOverlaySurface(2).padding(8.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        TvButton(stringResource(R.string.tv_back), onClose, id = "player-top")
                        TvText(media.title, Modifier.widthIn(max = 440.dp), LocalRexTypography.current.section, lines = 1)
                        TvCaption(snapshot.tvEngineLabel, Modifier.testTag("player_engine_badge"))
                    }
                }
                if (osd == TvOsd.TIMELINE || osd == TvOsd.CONTROLS) {
                    Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                        .padding(horizontal = TvHorizontalSafe, vertical = TvVerticalSafe + 4.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        TvPlayerTimeline(timeline, preview, Modifier.onFocusChanged { timelineFocused = it.isFocused }, ::commit)
                        if (osd == TvOsd.CONTROLS) {
                            TvPlayerActions(snapshot.paused, player::toggle, ::openPanel)
                        }
                    }
                }
            }
            if (failed && panel == null) {
                Column(Modifier.align(Alignment.Center).widthIn(max = 440.dp).fillMaxWidth().rexOverlaySurface(3).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    TvTitle(stringResource(R.string.tv_failed))
                    TvText(error?.message ?: snapshot.localizedPlaybackError().orEmpty(), lines = 4)
                    if (shareMissing) TvButton(stringResource(R.string.tv_bind_smb), bindSmb, id = "player-error-main")
                    else if (alternate == PlayerEngineKind.LIBMPV && canMpv && snapshot.phase == PlaybackPhase.FAILED) {
                        TvButton(stringResource(R.string.tv_switch_engine, alternate.tvLabel), { player.switchEngine(alternate) },
                            Modifier.testTag(TvTags.ENGINE), "player-error-main")
                    }
                    TvButton(stringResource(R.string.tv_retry), player::retry,
                        id = if (shareMissing || alternate == PlayerEngineKind.LIBMPV && canMpv && snapshot.phase == PlaybackPhase.FAILED)
                            "player-error-retry" else "player-error-main")
                    TvButton(stringResource(R.string.tv_sources), { openPanel(TvPanel.SOURCE) }, id = "player-error-source")
                    TvButton(stringResource(R.string.tv_back), onClose, id = "player-error-back")
                }
            }
            prompt?.takeIf { !failed && preview == null }?.let { current ->
                val right = if (panel != null) 376.dp else TvHorizontalSafe
                val bottom = if (osd == TvOsd.CONTROLS && panel == null) 148.dp else 36.dp
                TvSkipPrompt(current, Modifier.align(Alignment.BottomEnd).padding(end = right, bottom = bottom),
                    focusable = osd == TvOsd.CONTROLS && panel == null) {
                    advanceSkip(if (current is SkipPrompt.Undo) SkipAction.UNDO else SkipAction.JUMP)
                }
            }
            val feedback = notice ?: snapshot.warning
            if (feedback != null && !failed) TvCaption(feedback, Modifier.align(Alignment.TopEnd)
                .padding(top = TvVerticalSafe + 44.dp, end = if (panel == null) TvHorizontalSafe else 376.dp)
                .widthIn(max = 380.dp).rexOverlaySurface(2).padding(8.dp))
            panel?.let { activePanel ->
                TvPlayerDrawer(Modifier.align(Alignment.CenterEnd), activePanel, ::openPanel, ::closePanel,
                    player, snapshot, media, adjustments, danmu, { danmu = it }, settings, locale, canMpv, focusId, ::announce)
            }
        }
    }
}

@Composable
private fun TvPlayerActions(paused: Boolean, toggle: () -> Unit, open: (TvPanel) -> Unit) {
    val panels = listOf(TvPanel.EPISODES, TvPanel.SOURCE, TvPanel.SUBTITLES, TvPanel.AUDIO, TvPanel.DANMU)
    TvRail(panels.size + 2, Modifier.rexOverlaySurface(3)) { index, edge ->
        when (index) {
            0 -> TvButton(stringResource(if (paused) R.string.tv_play else R.string.tv_pause), toggle, edge, "player-play")
            panels.size + 1 -> TvButton(stringResource(R.string.tv_more), { open(TvPanel.INFO) }, edge, "player-more")
            else -> {
                val panel = panels[index - 1]
                TvButton(stringResource(panel.shortLabel), { open(panel) }, edge, "player-control:$panel")
            }
        }
    }
}

@Composable
private fun TvPlayerTimeline(model: PlayerTimelineModel, preview: TvSeek?, modifier: Modifier, commit: () -> Unit) {
    val current = preview?.position ?: model.positionMs
    val label = stringResource(R.string.tv_timeline)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val width = maxWidth
        TvTile("player-timeline", modifier.fillMaxWidth().testTag(TvTags.TIMELINE)
            .semantics { contentDescription = label }, focusedScale = 1f, onClick = commit) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                TvCaption(formatPlaybackTime(current), lines = 1)
                PlayerTimeline(model.copy(positionMs = current), {}, Modifier.weight(1f))
                TvCaption("-${formatPlaybackTime((model.durationMs - current).coerceAtLeast(0))}", lines = 1)
            }
        }
        if (preview != null) {
            val previewWidth = 192.dp.coerceAtMost(width)
            val offset = (width * model.fraction(current) - previewWidth / 2).coerceIn(0.dp, (width - previewWidth).coerceAtLeast(0.dp))
            val tile = model.trickplayAt(current)
            Column(Modifier.offset(x = offset, y = if (tile == null) (-48).dp else (-144).dp)
                .width(previewWidth).rexOverlaySurface(2), horizontalAlignment = Alignment.CenterHorizontally) {
                tile?.let { Box(Modifier.size(previewWidth, 108.dp), contentAlignment = Alignment.Center) { TrickplayPreview(it) } }
                TvText(listOfNotNull(formatPlaybackTime(current), model.chapterAt(current)?.name).joinToString(" · "),
                    Modifier.padding(5.dp), lines = 1)
            }
        }
    }
}

@Composable
private fun TvSkipPrompt(prompt: SkipPrompt, modifier: Modifier, focusable: Boolean, click: () -> Unit) {
    val remaining = when (prompt) {
        is SkipPrompt.Countdown -> " · ${(prompt.remainingMs + 999) / 1000}s"
        is SkipPrompt.Manual -> " · ${formatPlaybackTime(((prompt.segment.end - prompt.segment.start) * 1000).toLong())}"
        is SkipPrompt.Undo -> ""
    }
    val label = if (prompt is SkipPrompt.Undo) stringResource(R.string.tv_skip_undo)
        else stringResource(R.string.tv_skip_segment, stringResource(prompt.segment.kind.tvSegmentLabel))
    val cancel = if (prompt is SkipPrompt.Countdown) " · ${stringResource(R.string.tv_skip_cancel)}" else ""
    Row(modifier.testTag(TvTags.SKIP).rexOverlaySurface(2).padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TvCaption("OK", Modifier.background(TvFocusBlue, LocalRexShapes.current.control).padding(horizontal = 8.dp, vertical = 5.dp),
            color = RexColors.Dark.onAccent)
        if (focusable) TvButton(label + remaining + cancel, click, id = "player-skip")
        else TvText(label + remaining + cancel, Modifier.padding(vertical = 8.dp), lines = 1)
    }
}

internal val String.tvSegmentLabel get() = when (this) {
    "intro" -> R.string.tv_intro
    "outro", "credits" -> R.string.tv_outro
    "recap" -> R.string.tv_recap
    "preview" -> R.string.tv_preview
    else -> R.string.tv_intermission
}

internal val PlayerEngineKind.tvLabel get() = when (this) {
    PlayerEngineKind.LIBMPV -> "libmpv"
    PlayerEngineKind.MEDIA3 -> "Media3"
    PlayerEngineKind.AUTO -> "Auto"
}
internal val PlayerSnapshot.tvEngineLabel get() = engineKind.tvLabel
