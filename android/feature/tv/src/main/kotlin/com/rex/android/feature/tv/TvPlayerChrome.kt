package com.rex.android.feature.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.tv.material3.Icon
import com.rex.android.core.designsystem.*
import com.rex.android.core.player.*
import com.rex.android.feature.shared.TrickplayPreview

@Composable
internal fun TvPlayerChrome(
    title: String, snapshot: PlayerSnapshot, timeline: PlayerTimelineModel, preview: TvSeek?,
    focusId: String, prompt: SkipPrompt?, showEpisodeSteps: Boolean, canGoPrevious: Boolean, canGoNext: Boolean,
    close: () -> Unit, toggle: () -> Unit, adjacent: (Int) -> Unit,
    open: (TvPanel, TvPlayerControl) -> Unit, more: () -> Unit, commit: () -> Unit, seek: (Long) -> Unit, skip: () -> Unit,
) {
    val colors = LocalRexColors.current
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(
        0f to Color.Black.copy(alpha = .65f), .26f to Color.Transparent, .48f to Color.Transparent,
        1f to Color.Black.copy(alpha = .80f),
    ))) {
        Row(Modifier.fillMaxWidth().padding(horizontal = TvHorizontalSafe, vertical = TvVerticalSafe),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            TvButton(stringResource(R.string.tv_back), close, id = TvPlayerControl.BACK.focusId)
            Row(Modifier.weight(1f).rexOverlaySurface(2).padding(horizontal = 14.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                TvText(title, Modifier.weight(1f), LocalRexTypography.current.section, lines = 1)
                if (snapshot.phase == PlaybackPhase.BUFFERING) {
                    TvCaption(stringResource(R.string.tv_buffering), color = colors.text)
                }
                TvCaption(snapshot.tvEngineLabel, Modifier.testTag("player_engine_badge"), lines = 1)
            }
        }
        Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()
            .padding(horizontal = TvHorizontalSafe, vertical = TvVerticalSafe),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            prompt?.let {
                TvPlayerSkipPrompt(it, Modifier.align(Alignment.End).widthIn(max = 400.dp), false, skip)
            }
            Column(Modifier.fillMaxWidth().rexOverlaySurface(3).padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                TvPlayerTimeline(timeline, preview, focusId == TvPlayerControl.TIMELINE.focusId,
                    if (preview == null) toggle else commit, seek)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (showEpisodeSteps) TvPlayerAction(TvPlayerControl.PREVIOUS,
                        stringResource(R.string.tv_player_previous), { adjacent(-1) }, Modifier.weight(1f), canGoPrevious)
                    TvPlayerAction(TvPlayerControl.PLAY,
                        stringResource(if (snapshot.paused) R.string.tv_play else R.string.tv_pause), toggle,
                        Modifier.weight(1.15f), playIcon = if (snapshot.paused) RexIcons.Play else RexIcons.Pause)
                    if (showEpisodeSteps) TvPlayerAction(TvPlayerControl.NEXT, stringResource(R.string.tv_player_next),
                        { adjacent(1) }, Modifier.weight(1f), canGoNext)
                    TvPlayerAction(TvPlayerControl.EPISODES, stringResource(R.string.tv_episodes_tab),
                        { open(TvPanel.EPISODES, TvPlayerControl.EPISODES) }, Modifier.weight(1.15f))
                    TvPlayerAction(TvPlayerControl.SUBTITLES, stringResource(R.string.tv_subtitles),
                        { open(TvPanel.SUBTITLES, TvPlayerControl.SUBTITLES) }, Modifier.weight(1.2f))
                    TvPlayerAction(TvPlayerControl.AUDIO, stringResource(R.string.tv_audio),
                        { open(TvPanel.AUDIO, TvPlayerControl.AUDIO) }, Modifier.weight(1f))
                    TvPlayerAction(TvPlayerControl.MORE, stringResource(R.string.tv_player_more), more, Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun TvPlayerAction(
    control: TvPlayerControl, label: String, click: () -> Unit, modifier: Modifier, enabled: Boolean = true,
    playIcon: androidx.compose.ui.graphics.vector.ImageVector? = null,
) {
    val colors = LocalRexColors.current
    TvTile(control.focusId, modifier.heightIn(min = 50.dp), selected = playIcon != null,
        enabled = enabled, focusedScale = 1.035f, corner = 10.dp, onClick = click) {
        Row(Modifier.align(Alignment.Center).padding(horizontal = 5.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            playIcon?.let { Icon(it, null, Modifier.size(18.dp), tint = colors.text) }
            TvText(label, style = LocalRexTypography.current.bodyStrong, lines = 2)
        }
    }
}

@Composable
private fun TvPlayerTimeline(
    model: PlayerTimelineModel, preview: TvSeek?, focused: Boolean, activate: () -> Unit, seek: (Long) -> Unit,
) {
    val current = preview?.position ?: model.positionMs
    val time = formatPlaybackTime(current)
    val duration = formatPlaybackTime(model.durationMs)
    val label = stringResource(R.string.tv_timeline)
    val hint = when {
        preview != null -> stringResource(R.string.tv_player_seek_confirm)
        model.durationMs <= 0 -> stringResource(R.string.tv_player_seek_unavailable)
        else -> stringResource(R.string.tv_player_seek_hint)
    }
    val clockWidth = if (model.durationMs >= 3_600_000L) 72.dp else 54.dp
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val width = maxWidth
        TvTile(TvPlayerControl.TIMELINE.focusId, Modifier.fillMaxWidth().testTag(TvTags.TIMELINE)
            .semantics { contentDescription = label; stateDescription = "$time / $duration" },
            focusedScale = 1f, corner = 10.dp, onClick = activate) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TvCaption(time, Modifier.width(clockWidth), lines = 1, color = LocalRexColors.current.text)
                    PlayerTimeline(model.copy(positionMs = current), { if (model.durationMs > 0L) seek(it) }, Modifier.weight(1f))
                    Box(Modifier.width(clockWidth), contentAlignment = Alignment.CenterEnd) {
                        TvCaption(if (model.durationMs > 0L) duration else "–:–", lines = 1)
                    }
                }
                TvCaption(if (focused || preview != null) hint else label,
                    Modifier.align(Alignment.CenterHorizontally), lines = 1)
            }
        }
        if (preview != null) {
            val previewWidth = 196.dp.coerceAtMost(width)
            val trackInset = clockWidth + 16.dp
            val position = trackInset + (width - trackInset * 2).coerceAtLeast(0.dp) * model.fraction(current)
            val offset = (position - previewWidth / 2).coerceIn(0.dp, (width - previewWidth).coerceAtLeast(0.dp))
            val tile = model.trickplayAt(current)
            Column(Modifier.offset(x = offset, y = if (tile == null) (-48).dp else (-152).dp)
                .width(previewWidth).rexOverlaySurface(3).padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                tile?.let {
                    Box(Modifier.fillMaxWidth().height(102.dp), contentAlignment = Alignment.Center) { TrickplayPreview(it) }
                }
                TvText(listOfNotNull(time, model.chapterAt(current)?.name, stringResource(R.string.tv_player_seek_confirm)).joinToString(" · "),
                    Modifier.padding(horizontal = 4.dp, vertical = 3.dp), lines = if (tile == null) 1 else 2)
            }
        }
    }
}

@Composable
internal fun TvPlayerSkipPrompt(prompt: SkipPrompt, modifier: Modifier, remoteShortcut: Boolean, click: () -> Unit) {
    val remaining = when (prompt) {
        is SkipPrompt.Countdown -> stringResource(R.string.tv_player_skip_countdown, (prompt.remainingMs + 999) / 1000)
        is SkipPrompt.Manual -> formatPlaybackTime(((prompt.segment.end - prompt.segment.start) * 1000).toLong())
        is SkipPrompt.Undo -> null
    }
    val label = if (prompt is SkipPrompt.Undo) stringResource(R.string.tv_skip_undo)
        else stringResource(R.string.tv_skip_segment, stringResource(prompt.segment.kind.tvSegmentLabel))
    val text = listOfNotNull(label, remaining).joinToString(" · ")
    val cancel = if (prompt is SkipPrompt.Countdown) stringResource(R.string.tv_skip_cancel) else null
    if (remoteShortcut) {
        Row(modifier.testTag(TvTags.SKIP).rexOverlaySurface(3).padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            TvCaption(stringResource(R.string.tv_player_ok), color = TvFocusBlue)
            Column {
                TvText(text, lines = 1)
                cancel?.let { TvCaption(it, lines = 1) }
            }
        }
    } else {
        TvTile(TvPlayerControl.SKIP.focusId, modifier.testTag(TvTags.SKIP).heightIn(min = 48.dp),
            focusedScale = 1.02f, corner = 10.dp, onClick = click) {
            Column(Modifier.padding(horizontal = 12.dp, vertical = 5.dp)) {
                TvText(text, style = LocalRexTypography.current.bodyStrong, lines = 2)
                cancel?.let { TvCaption(it, lines = 1) }
            }
        }
    }
}
