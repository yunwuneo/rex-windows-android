package com.rex.android.feature.tv

import android.os.SystemClock
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.rexOverlaySurface
import com.rex.android.core.player.*
import com.rex.android.feature.shared.PlayerViewModel
import com.rex.android.feature.shared.mpvAvailable
import kotlinx.coroutines.delay

private const val IdleFocus = "player-idle"
private const val ErrorFocus = "player-error-main"
private const val ErrorSourceFocus = "player-error-source"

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
    val script = media.script
    val itemKey = item?.id ?: script?.item?.id ?: mediaId
    val sourceId = snapshot.mediaSourceId ?: media.sourceId
    val trickplay = remember(item, sourceId, settings) {
        if (settings.tvBool("player.timelinePreview", true)) {
            item?.trickplay?.get(sourceId)?.values?.maxByOrNull { it.width }
                ?: item?.trickplay?.values?.firstOrNull()?.values?.maxByOrNull { it.width }
        } else null
    }
    val timeline = PlayerTimelineModel(tick.durationMs, tick.positionMs, tick.bufferedMs, item?.chapters.orEmpty(),
        snapshot.skipSegments, trickplay, item?.catalogId, item?.id, sourceId)
    val adjustments = remember(mediaId, itemKey) { TvAdjustments() }
    val danmuDefault = remember(settings, itemKey) { tvDanmuDefaults(settings) }
    var danmu by remember(danmuDefault, itemKey) { mutableStateOf(danmuDefault) }
    var osd by remember { mutableStateOf(TvOsd.HIDDEN) }
    var panel by remember { mutableStateOf<TvPanel?>(null) }
    var lastPanel by remember { mutableStateOf(TvPanel.SOURCE) }
    var browsePanels by remember { mutableStateOf(false) }
    var panelEntry by remember { mutableIntStateOf(0) }
    val panelMemory = remember(mediaId, itemKey) { TvFocusStack<TvPanel>() }
    var drawerReturn by remember { mutableStateOf(IdleFocus) }
    var lastAction by remember { mutableStateOf(TvPlayerControl.PLAY) }
    var preview by remember(itemKey, snapshot.generation) { mutableStateOf<TvSeek?>(null) }
    var hardwareSeek by remember(itemKey, snapshot.generation) { mutableStateOf<TvSeek?>(null) }
    var prompt by remember(itemKey, snapshot.generation) { mutableStateOf<SkipPrompt?>(null) }
    val machine = remember(itemKey, snapshot.generation) { SkipOverlayStateMachine() }
    var seekEpoch by remember { mutableLongStateOf(0L) }
    var interaction by remember { mutableIntStateOf(0) }
    var focusRequest by remember { mutableIntStateOf(0) }
    var target by remember { mutableStateOf(IdleFocus) }
    var focusId by remember { mutableStateOf(IdleFocus) }
    val targets = remember { TvFocusTargets { focusId = it } }
    val consumedKeys = remember { mutableSetOf<Int>() }
    var backAt by remember { mutableLongStateOf(0L) }
    var notice by remember { mutableStateOf<String?>(null) }
    var noticeSerial by remember { mutableIntStateOf(0) }
    val failed = error != null || snapshot.phase == PlaybackPhase.FAILED
    val shareMissing = (error?.code ?: snapshot.errorCode).orEmpty().isMissingShare()
    val alternate = if (snapshot.engineKind == PlayerEngineKind.MEDIA3) PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3
    val exitText = stringResource(R.string.tv_exit_player)
    val noEpisode = stringResource(R.string.tv_no_episode)
    val skipVisible = prompt != null && preview == null
    val episodeIndex = if (script != null) script.episodes.indexOfFirst { it.id == script.item.id }
        else media.episodes.indexOfFirst { it.id == item?.id }
    val episodeCount = script?.episodes?.size ?: media.episodes.size
    val canGoPrevious = episodeIndex > 0
    val canGoNext = episodeIndex >= 0 && episodeIndex < episodeCount - 1
    val actions = tvPlayerActions.filter {
        when (it) {
            TvPlayerControl.PREVIOUS -> canGoPrevious
            TvPlayerControl.NEXT -> canGoNext
            else -> true
        }
    }

    fun focus(id: String) {
        target = id
        focusRequest++
    }

    fun announce(text: String) {
        notice = text
        noticeSerial++
    }

    fun showControls(control: TvPlayerControl) {
        osd = TvOsd.CONTROLS
        interaction++
        focus(control.focusId)
    }

    fun hideControls() {
        osd = TvOsd.HIDDEN
        focus(IdleFocus)
    }

    fun seek(ms: Long) {
        hardwareSeek = null
        seekEpoch++
        val duration = tick.durationMs
        player.coordinator.seek(if (duration > 0) ms.coerceIn(0L, duration) else ms.coerceAtLeast(0L), snapshot.generation)
    }

    fun advanceSkip(action: SkipAction, elapsed: Long = 0) {
        if (!snapshot.firstFrameRendered || failed) {
            prompt = null
            return
        }
        if (preview != null && action == SkipAction.TICK) return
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
                when (settings.tvString(key)) {
                    "auto" -> SkipMode.AUTO
                    "manual" -> SkipMode.MANUAL
                    else -> SkipMode.OFF
                }
            }, noticeMode, elapsed, snapshot.paused,
            keepManual = settings.tvBool("player.skipKeepManualAfterCancel", true), action = action)
        if (position != null) seek(position)
        prompt = machine.prompt
        if (action != SkipAction.TICK) interaction++
    }

    fun activateSkip() {
        val current = prompt ?: return
        advanceSkip(if (current is SkipPrompt.Undo) SkipAction.UNDO else SkipAction.JUMP)
    }

    fun commitPreview() {
        val pending = preview ?: return
        preview = null
        if (tick.durationMs > 0L) seek(pending.position)
        interaction++
    }

    fun stepPreview(direction: Int) {
        if (tick.durationMs <= 0L) return
        val now = SystemClock.elapsedRealtime()
        val base = preview?.takeIf { it.isRecent(now) }?.position ?: tick.positionMs
        preview = TvSeek.step(preview, direction, now, base, tick.durationMs)
        if (osd == TvOsd.HIDDEN || focusId != TvPlayerControl.TIMELINE.focusId) {
            showControls(TvPlayerControl.TIMELINE)
        } else interaction++
    }

    fun stepHardware(direction: Int) {
        if (tick.durationMs <= 0L) return
        val now = SystemClock.elapsedRealtime()
        val recent = hardwareSeek?.takeIf { it.isRecent(now) }
        val base = recent?.position ?: tick.positionMs
        val next = TvSeek.step(recent, direction, now, base, tick.durationMs)
        preview = null
        seek(next.position)
        hardwareSeek = next
        if (panel == null && osd == TvOsd.HIDDEN) showControls(TvPlayerControl.TIMELINE)
    }

    fun openPanel(next: TvPanel, browse: Boolean = false, origin: String = focusId) {
        if (panel == null) drawerReturn = origin
        preview = null
        lastPanel = next
        panel = next
        browsePanels = browse
        panelEntry++
    }

    fun closePanel() {
        panel = null
        when {
            failed -> focus(if (drawerReturn == ErrorSourceFocus) ErrorSourceFocus else ErrorFocus)
            drawerReturn == IdleFocus -> hideControls()
            else -> {
                val control = TvPlayerControl.entries.firstOrNull { it.focusId == drawerReturn }
                showControls(
                    when {
                        (control != null && control in actions) || control == TvPlayerControl.BACK -> control
                        control == TvPlayerControl.SKIP && skipVisible -> TvPlayerControl.SKIP
                        control == TvPlayerControl.TIMELINE || control == TvPlayerControl.SKIP -> TvPlayerControl.TIMELINE
                        else -> TvPlayerControl.PLAY
                    },
                )
            }
        }
    }

    fun adjacent(offset: Int) {
        val next = episodeIndex + offset
        if (episodeIndex >= 0 && next in 0 until episodeCount) {
            preview = null
            hardwareSeek = null
            if (script != null) player.openScriptEpisode(script.episodes[next])
            else player.openCatalog(media.episodes[next], episodes = media.episodes)
        } else announce(noEpisode)
    }

    fun back() {
        val now = SystemClock.elapsedRealtime()
        when (tvPlayerBack(panel != null, preview != null, osd, prompt, backAt > 0 && now - backAt < 2000)) {
            TvPlayerBack.CLOSE_DRAWER -> closePanel()
            TvPlayerBack.CANCEL_SEEK -> {
                preview = null
                interaction++
            }
            TvPlayerBack.HIDE_OSD -> hideControls()
            TvPlayerBack.CANCEL_SKIP -> advanceSkip(SkipAction.CANCEL)
            TvPlayerBack.CONFIRM -> {
                if (failed) onClose()
                else {
                    backAt = now
                    announce(exitText)
                }
            }
            TvPlayerBack.EXIT -> onClose()
        }
    }

    fun remote(event: KeyEvent): Boolean {
        if (!active) return false
        val key = tvRemote(event.keyCode) ?: return false
        if (key == TvRemote.BACK) return false
        val down = event.action == KeyEvent.ACTION_DOWN
        val first = down && event.repeatCount == 0
        if (first) consumedKeys.remove(event.keyCode)
        if (event.action == KeyEvent.ACTION_UP && consumedKeys.remove(event.keyCode)) return true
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
                    if (osd == TvOsd.HIDDEN && panel == null && !failed) showControls(TvPlayerControl.PLAY)
                }
                return true
            }
            TvRemote.MENU, TvRemote.CAPTIONS, TvRemote.NEXT, TvRemote.PREVIOUS -> {
                if (first) when (key) {
                    TvRemote.MENU -> if (panel != null) closePanel() else openPanel(TvPanel.INFO)
                    TvRemote.CAPTIONS -> openPanel(TvPanel.SUBTITLES)
                    TvRemote.NEXT -> adjacent(1)
                    TvRemote.PREVIOUS -> adjacent(-1)
                }
                return true
            }
            TvRemote.REWIND, TvRemote.FORWARD -> {
                if (down && !failed) stepHardware(if (key == TvRemote.REWIND) -1 else 1)
                return true
            }
            else -> Unit
        }
        if (panel != null || failed) return false
        val current = TvPlayerControl.entries.firstOrNull { it.focusId == focusId } ?: TvPlayerControl.PLAY
        when (key) {
            TvRemote.OK -> {
                if (osd != TvOsd.HIDDEN && preview == null && event.keyCode !in consumedKeys) return false
                if (first) {
                    consumedKeys += event.keyCode
                    if (preview != null) commitPreview()
                    else {
                        val skip = tvSkipShortcut(key, osd, panel, false, prompt)
                            if (skip == null) {
                                player.toggle()
                                showControls(TvPlayerControl.PLAY)
                            } else advanceSkip(skip)
                    }
                }
            }
            TvRemote.UP, TvRemote.DOWN, TvRemote.LEFT, TvRemote.RIGHT -> {
                if (down) consumedKeys += event.keyCode
                if (key == TvRemote.LEFT || key == TvRemote.RIGHT) {
                    val scrubbing = osd == TvOsd.HIDDEN || current == TvPlayerControl.TIMELINE || preview != null
                    if (scrubbing && (first || down && preview != null)) {
                        if (osd == TvOsd.HIDDEN && tick.durationMs <= 0L) showControls(TvPlayerControl.TIMELINE)
                        else stepPreview(if (key == TvRemote.LEFT) -1 else 1)
                    } else if (first && osd == TvOsd.CONTROLS) {
                        tvPlayerControlAfter(current, key, actions, lastAction, skipVisible)?.let { focus(it.focusId) }
                    }
                } else if (first) {
                    if (osd == TvOsd.HIDDEN) {
                        showControls(if (key == TvRemote.UP) TvPlayerControl.TIMELINE else TvPlayerControl.PLAY)
                    } else {
                        preview = null
                        tvPlayerControlAfter(if (current == TvPlayerControl.SKIP && !skipVisible) TvPlayerControl.TIMELINE else current,
                            key, actions, lastAction, skipVisible)?.let { focus(it.focusId) }
                    }
                }
            }
        }
        return true
    }

    val updatedRemote by rememberUpdatedState<(KeyEvent) -> Boolean>(::remote)
    DisposableEffect(Unit) {
        bindKeys { updatedRemote(it) }
        onDispose { bindKeys(null) }
    }
    BackHandler(enabled = active) { back() }
    val skipTick by rememberUpdatedState<(Long) -> Unit>({ advanceSkip(SkipAction.TICK, it) })
    LaunchedEffect(snapshot.generation, itemKey, active) {
        if (!active) {
            consumedKeys.clear()
            return@LaunchedEffect
        }
        var last = SystemClock.elapsedRealtime()
        while (true) {
            delay(100)
            val now = SystemClock.elapsedRealtime()
            skipTick((now - last).coerceIn(0, 250))
            last = now
        }
    }
    LaunchedEffect(active, osd, interaction, snapshot.phase, snapshot.paused, panel, failed, preview) {
        if (active && osd == TvOsd.CONTROLS && panel == null && !failed && preview == null &&
            snapshot.phase == PlaybackPhase.PLAYING && !snapshot.paused) {
            delay(5_000)
            hideControls()
        }
    }
    LaunchedEffect(noticeSerial) { if (notice != null) { delay(2500); notice = null } }
    LaunchedEffect(snapshot.generation) { adjustments.resetTracks() }
    LaunchedEffect(failed) {
        if (failed) {
            preview = null
            osd = TvOsd.HIDDEN
            if (panel == null) focus(ErrorFocus)
        } else if (panel == null && focusId.startsWith("player-error-")) showControls(TvPlayerControl.PLAY)
    }
    LaunchedEffect(itemKey, snapshot.generation) {
        if (panel == null && !failed && osd == TvOsd.CONTROLS) showControls(TvPlayerControl.PLAY)
    }
    LaunchedEffect(focusId, actions, skipVisible, osd, panel) {
        if (panel != null || osd != TvOsd.CONTROLS) return@LaunchedEffect
        val control = TvPlayerControl.entries.firstOrNull { it.focusId == focusId }
        when {
            control != null && control in actions -> lastAction = control
            control == TvPlayerControl.SKIP && !skipVisible -> focus(TvPlayerControl.TIMELINE.focusId)
            control != null && control in tvPlayerActions -> focus(TvPlayerControl.PLAY.focusId)
        }
    }
    LaunchedEffect(target, focusRequest, active, panel) {
        if (!active || panel != null) return@LaunchedEffect
        repeat(3) {
            withFrameNanos { }
            if (targets.request(target)) return@LaunchedEffect
        }
        val fallback = when {
            failed -> ErrorFocus
            osd == TvOsd.HIDDEN -> IdleFocus
            else -> TvPlayerControl.PLAY.focusId
        }
        targets.request(fallback)
    }
    CompositionLocalProvider(LocalTvFocus provides targets, LocalTvDrawer provides null) {
        Box(Modifier.fillMaxSize().background(Color.Black).onPreviewKeyEvent { remote(it.nativeKeyEvent) }) {
            if (active) RexPlayerSurfaceHost(player.coordinator, snapshot, Modifier.fillMaxSize())
            if (panel == null && !failed && osd == TvOsd.HIDDEN) {
                Box(Modifier.size(1.dp).tvTarget(IdleFocus).focusable())
            }
            DanmuCanvas(comments, tick.positionMs, snapshot.paused, seekEpoch, danmu,
                Modifier.fillMaxSize().padding(bottom = if (osd == TvOsd.CONTROLS && panel == null) 152.dp else 0.dp))
            PixelDinoLoader(snapshot, settings.tvBool("player.startupLoadingAnimation", true), Modifier.align(Alignment.Center))
            StartupSpecHud(snapshot, Modifier.align(Alignment.TopStart).padding(start = TvHorizontalSafe,
                top = TvVerticalSafe + if (osd == TvOsd.CONTROLS) 56.dp else 0.dp),
                enabled = panel == null && !failed && settings.tvBool("player.showStartupSpecHud", true))
            if (panel == null && !failed) {
                if (osd == TvOsd.CONTROLS) {
                    TvPlayerChrome(media.title, snapshot, timeline, preview, focusId, prompt.takeIf { skipVisible },
                        episodeIndex >= 0 && episodeCount > 1, canGoPrevious, canGoNext, onClose, player::toggle,
                        ::adjacent, { next, from -> openPanel(next, origin = from.focusId) },
                        { openPanel(lastPanel, browse = true, origin = TvPlayerControl.MORE.focusId) },
                        ::commitPreview, { ms -> preview = null; seek(ms); interaction++ }, ::activateSkip)
                } else {
                    if (snapshot.phase == PlaybackPhase.BUFFERING) TvCaption(stringResource(R.string.tv_buffering),
                        Modifier.align(Alignment.TopEnd).padding(top = TvVerticalSafe, end = TvHorizontalSafe)
                            .rexOverlaySurface(1).padding(10.dp))
                    prompt?.let {
                        TvPlayerSkipPrompt(it, Modifier.align(Alignment.BottomEnd)
                            .padding(end = TvHorizontalSafe, bottom = TvVerticalSafe), remoteShortcut = true, ::activateSkip)
                    }
                }
            }
            if (failed && panel == null) {
                val canSwitch = alternate == PlayerEngineKind.LIBMPV && canMpv && snapshot.phase == PlaybackPhase.FAILED
                Column(Modifier.align(Alignment.Center).padding(horizontal = TvHorizontalSafe, vertical = TvVerticalSafe)
                    .widthIn(max = 460.dp).fillMaxWidth().rexOverlaySurface(3).verticalScroll(rememberScrollState()).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    TvTitle(stringResource(R.string.tv_failed))
                    TvText(error?.message ?: snapshot.localizedPlaybackError().orEmpty(), lines = 4)
                    if (shareMissing) TvButton(stringResource(R.string.tv_bind_smb), bindSmb, Modifier.fillMaxWidth(), ErrorFocus)
                    else if (canSwitch) TvButton(stringResource(R.string.tv_switch_engine, alternate.tvLabel),
                        { player.switchEngine(alternate) }, Modifier.fillMaxWidth().testTag(TvTags.ENGINE), ErrorFocus)
                    TvButton(stringResource(R.string.tv_retry), player::retry, Modifier.fillMaxWidth(),
                        id = if (shareMissing || canSwitch) "player-error-retry" else ErrorFocus)
                    TvButton(stringResource(R.string.tv_sources), { openPanel(TvPanel.SOURCE, origin = ErrorSourceFocus) },
                        Modifier.fillMaxWidth(), ErrorSourceFocus)
                    TvButton(stringResource(R.string.tv_back), onClose, Modifier.fillMaxWidth(), "player-error-back")
                }
            }
            panel?.let { activePanel ->
                Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = .44f)))
                TvPlayerDrawer(Modifier.align(Alignment.CenterEnd), activePanel, { next, stay -> openPanel(next, browse = stay) }, ::closePanel,
                    player, snapshot, media, adjustments, danmu, { danmu = it }, settings, locale, canMpv,
                    browsePanels, panelEntry, panelMemory, ::seek, ::announce)
            }
            val feedback = notice ?: snapshot.warning
            if (feedback != null && (!failed || panel != null)) TvCaption(feedback,
                Modifier.align(if (panel == null) Alignment.TopEnd else Alignment.BottomStart)
                    .padding(start = TvHorizontalSafe, end = TvHorizontalSafe, bottom = TvVerticalSafe,
                        top = TvVerticalSafe + if (osd == TvOsd.CONTROLS && panel == null) 58.dp else 0.dp)
                    .widthIn(max = if (panel == null) 360.dp else 208.dp)
                    .rexOverlaySurface(2).padding(10.dp), lines = 3)
        }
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
