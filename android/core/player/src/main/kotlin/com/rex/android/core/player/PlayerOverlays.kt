@file:androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)

package com.rex.android.core.player

import android.graphics.Paint
import android.graphics.Typeface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.ui.CaptionStyleCompat
import androidx.media3.ui.SubtitleView
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.DanmuComment
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

@Composable
fun RexPlayerSurfaceHost(coordinator: AndroidPlaybackCoordinator, snapshot: PlayerSnapshot, modifier: Modifier = Modifier) {
    key(snapshot.engineKind, snapshot.surfaceEpoch) {
        val epoch = snapshot.surfaceEpoch
        val media3 = snapshot.engineKind == PlayerEngineKind.MEDIA3
        BoxWithConstraints(modifier.clipToBounds().testTag("player_surface_host"), contentAlignment = Alignment.Center) {
            val density = LocalDensity.current
            val videoWidth = snapshot.specs.width
            val videoHeight = snapshot.specs.height
            val size = if (media3 && videoWidth > 0 && videoHeight > 0) {
                when (snapshot.videoFit) {
                    VideoFit.FIT -> {
                        val aspect = videoWidth.toFloat() / videoHeight.toFloat()
                        val boxAspect = if (maxHeight > 0.dp) maxWidth / maxHeight else aspect
                        if (boxAspect > aspect) Modifier.size(maxHeight * aspect, maxHeight)
                        else Modifier.size(maxWidth, maxWidth / aspect)
                    }
                    VideoFit.ZOOM -> {
                        val aspect = videoWidth.toFloat() / videoHeight.toFloat()
                        val boxAspect = if (maxHeight > 0.dp) maxWidth / maxHeight else aspect
                        if (boxAspect > aspect) Modifier.size(maxWidth, maxWidth / aspect)
                        else Modifier.size(maxHeight * aspect, maxHeight)
                    }
                    VideoFit.ORIGINAL -> {
                        val width = with(density) { videoWidth.toDp() }
                        val height = with(density) { videoHeight.toDp() }
                        val scale = minOf(1f, maxWidth / width, maxHeight / height)
                        Modifier.size(width * scale, height * scale)
                    }
                    VideoFit.STRETCH -> Modifier.matchParentSize()
                }
            } else Modifier.matchParentSize()
            AndroidView(
                modifier = size,
                factory = { context -> SurfaceView(context).apply {
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) = Unit

                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                            val surface = holder.surface
                            if (!surface.isValid || width <= 0 || height <= 0) return
                            coordinator.onSurfaceRecreated(epoch, surface, width, height)
                            coordinator.onSurfaceResized(epoch, surface, width, height)
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            coordinator.onSurfaceDestroyed(epoch, holder.surface)
                        }
                    })
                } },
                update = { view ->
                    if (media3 && snapshot.videoFit == VideoFit.STRETCH && videoWidth > 0 && videoHeight > 0) {
                        view.holder.setFixedSize(videoWidth, videoHeight)
                    } else {
                        view.holder.setSizeFromLayout()
                    }
                },
            )
            if (media3) {
                val cues by coordinator.subtitleCues.collectAsState()
                val style by coordinator.subtitleStyle.collectAsState()
                AndroidView(modifier = size, factory = ::SubtitleView, update = { view ->
                    view.setCues(cues)
                    val foreground = runCatching { android.graphics.Color.parseColor(style.color) }
                        .getOrDefault(android.graphics.Color.WHITE)
                    val background = android.graphics.Color.argb((style.backgroundOpacity * 255).roundToInt().coerceIn(0, 255), 0, 0, 0)
                    view.setStyle(CaptionStyleCompat(foreground, background, android.graphics.Color.TRANSPARENT,
                        if (style.outline > 0) CaptionStyleCompat.EDGE_TYPE_OUTLINE else CaptionStyleCompat.EDGE_TYPE_NONE,
                        android.graphics.Color.BLACK, null))
                    view.setFractionalTextSize((style.size / 800f).coerceIn(.015f, .125f))
                    view.setBottomPaddingFraction((1f - style.position / 100f).coerceIn(.02f, .8f))
                    view.setApplyEmbeddedStyles(!style.overrideAss)
                })
            }
        }
    }
}

@Composable
fun StartupSpecHud(snapshot: PlayerSnapshot, modifier: Modifier = Modifier, enabled: Boolean = true) {
    var visible by remember(snapshot.generation) { mutableStateOf(false) }
    val reduced = LocalRexReducedMotion.current
    LaunchedEffect(snapshot.generation, snapshot.firstFrameRendered) {
        if (snapshot.firstFrameRendered) {
            visible = true
            delay(2600)
            visible = false
        }
    }
    AnimatedVisibility(visible && enabled, modifier, enter = fadeIn(tween(if (reduced) 0 else 160)),
        exit = fadeOut(tween(if (reduced) 0 else 180))) {
        val typography = LocalRexTypography.current
        val colors = LocalRexColors.current
        val specs = snapshot.specs
        val labels = listOfNotNull(
            "Media3".takeIf { snapshot.engineKind == PlayerEngineKind.MEDIA3 } ?: "libmpv",
            "4K".takeIf { specs.width >= 3840 || specs.height >= 2160 },
            specs.dynamicRange, specs.audio?.takeIf { it.equals("Atmos", true) },
            specs.codec?.substringBefore('.')?.substringAfter('/'),
        )
        Column(Modifier.testTag("player_startup_hud").widthIn(max = 420.dp)
            .rexOverlaySurface().padding(12.dp)) {
            Text(labels.joinToString("  ·  "), color = colors.accent, style = typography.microBadge.tabular())
            if (specs.width > 0 && specs.height > 0) {
                val frameRate = "%.3f".format(java.util.Locale.ROOT, specs.fps).trimEnd('0').trimEnd('.')
                val rate = if (specs.fps > 0) "  ·  $frameRate Hz" else ""
                Text("${specs.width} × ${specs.height}$rate", color = colors.text, style = typography.caption.tabular())
            }
        }
    }
}

@Composable
fun PixelDinoLoader(snapshot: PlayerSnapshot, enabled: Boolean = true, modifier: Modifier = Modifier) {
    val loading = !snapshot.firstFrameRendered &&
        snapshot.phase in setOf(PlaybackPhase.WAITING_SURFACE, PlaybackPhase.LOADING)
    var visible by remember(snapshot.generation) { mutableStateOf(false) }
    var frame by remember(snapshot.generation) { mutableIntStateOf(0) }
    val reduced = LocalRexReducedMotion.current
    val tv = LocalRexTypography.current.tv
    LaunchedEffect(loading, snapshot.generation) {
        if (loading) delay(300)
        visible = loading
    }
    LaunchedEffect(visible, enabled, reduced) {
        if (visible && enabled && !reduced) {
            while (true) {
                delay(100)
                frame = (frame + 1) % 12
            }
        }
    }
    AnimatedVisibility(visible, modifier, enter = fadeIn(tween(if (reduced) 0 else 160)),
        exit = fadeOut(tween(if (reduced) 0 else 120))) {
        if (!enabled) {
            CircularProgressIndicator(Modifier.size(32.dp), color = LocalRexColors.current.accent)
            return@AnimatedVisibility
        }
        Column(Modifier.width(if (tv) 280.dp else 192.dp).rexOverlaySurface().padding(12.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            Canvas(Modifier.size(if (tv) 192.dp else 160.dp, if (tv) 128.dp else 108.dp)
                .testTag("player_pixel_dino_canvas")) {
                val pixel = (minOf(size.width, size.height) / 32).toInt().coerceAtLeast(1).toFloat()
                val left = ((size.width - pixel * 32) / 2).roundToInt().toFloat()
                val top = ((size.height - pixel * 32) / 2).roundToInt().toFloat()
                for (run in PixelDinoMatrix.frame(if (reduced) 0 else frame)) {
                    drawRect(run.color, Offset(left + run.x * pixel, top + run.y * pixel), Size(run.width * pixel, pixel))
                }
            }
            Text(stringResource(R.string.player_loading), style = LocalRexTypography.current.caption, color = LocalRexColors.current.text)
        }
    }
}

@Composable
fun DanmuCanvas(
    comments: List<DanmuComment>, positionMs: Long, paused: Boolean, seekEpoch: Long,
    settings: DanmuSettings, modifier: Modifier = Modifier,
) {
    if (!settings.enabled || comments.isEmpty()) return
    val engine = remember(comments, settings) { DanmuEngine(comments, settings) }
    val currentPosition by rememberUpdatedState(positionMs)
    val currentPaused by rememberUpdatedState(paused)
    val reduced = LocalRexReducedMotion.current
    val tv = LocalRexTypography.current.tv
    val paint = remember { Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.DEFAULT_BOLD } }
    val dimensions = remember { mutableStateOf(Size.Zero) }
    var items by remember(engine) { mutableStateOf<List<DanmuEngine.Visible>>(emptyList()) }
    LaunchedEffect(engine, seekEpoch, reduced, tv) {
        engine.seek(currentPosition)
        var previousFrame = 0L
        while (true) {
            if (currentPaused) {
                snapshotFlow { currentPaused }.first { !it }
                previousFrame = 0L
            }
            withFrameNanos { nanos ->
                val size = dimensions.value
                val dt = if (previousFrame == 0L || currentPaused) 0f else (nanos - previousFrame) / 1e9f
                previousFrame = nanos
                val lineHeight = (paint.textSize * settings.lineSpacing).coerceAtLeast(1f)
                val lines = (size.height * if (tv) .78f else .8f).div(lineHeight).toInt()
                    .coerceIn(0, settings.maxLines.coerceIn(0, 32))
                items = engine.frame(currentPosition, dt, size.width, lines, reduced, paint::measureText)
            }
        }
    }
    Canvas(modifier.testTag("player_danmu_canvas")) {
        if (dimensions.value != size) dimensions.value = size
        paint.textSize = (if (tv) 28.sp else 18.sp).toPx()
        val lineHeight = paint.textSize * settings.lineSpacing
        drawIntoCanvas { canvas ->
            val alpha = (settings.opacity.coerceIn(0f, 1f) * 255).roundToInt()
            for (item in items) {
                val baseline = item.lane * lineHeight + paint.textSize
                val base = item.comment.color
                val rgb = ((base shr 16 and 255) * 299 + (base shr 8 and 255) * 587 + (base and 255) * 114) / 1000
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = 1.6.dp.toPx()
                paint.strokeJoin = Paint.Join.ROUND
                paint.color = if (rgb < 55) android.graphics.Color.WHITE else android.graphics.Color.BLACK
                paint.alpha = alpha
                canvas.nativeCanvas.drawText(item.comment.text, item.x, baseline, paint)
                paint.style = Paint.Style.FILL
                paint.color = base
                paint.alpha = alpha
                canvas.nativeCanvas.drawText(item.comment.text, item.x, baseline, paint)
            }
        }
    }
}

@Composable
fun SkipOverlay(prompt: SkipPrompt?, action: (SkipAction) -> Unit, modifier: Modifier = Modifier) {
    prompt ?: return
    val label = stringResource(when (prompt.segment.kind) {
        "intro" -> R.string.player_skip_intro
        "credits", "outro" -> R.string.player_skip_credits
        "recap" -> R.string.player_skip_recap
        "preview" -> R.string.player_skip_preview
        else -> R.string.player_skip_segment
    })
    Column(modifier.testTag("player_skip_overlay").rexOverlaySurface().widthIn(max = 400.dp)
        .padding(horizontal = 8.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        when (prompt) {
            is SkipPrompt.Manual -> TextButton(onClick = { action(SkipAction.JUMP) }) {
                Text(stringResource(R.string.player_skip_manual, label,
                    formatPlaybackTime((prompt.segment.end - prompt.segment.start).times(1000).toLong())),
                    style = LocalRexTypography.current.caption.tabular())
            }
            is SkipPrompt.Countdown -> {
                Text(stringResource(R.string.player_skip_countdown, label, (prompt.remainingMs + 999) / 1000),
                    style = LocalRexTypography.current.caption.tabular())
                TextButton(onClick = { action(SkipAction.JUMP) }) { Text(stringResource(R.string.player_skip_now)) }
                TextButton(onClick = { action(SkipAction.CANCEL) }) { Text(stringResource(R.string.player_skip_cancel)) }
            }
            is SkipPrompt.Undo -> TextButton(onClick = { action(SkipAction.UNDO) }) { Text(stringResource(R.string.player_skip_undo)) }
        }
      }
      if (prompt is SkipPrompt.Countdown) LinearProgressIndicator(
          progress = { (prompt.remainingMs / 3000f).coerceIn(0f, 1f) },
          modifier = Modifier.width(220.dp).height(2.dp),
      )
    }
}

@Composable
fun PlayerTimeline(
    model: PlayerTimelineModel, onSeek: (Long) -> Unit, modifier: Modifier = Modifier,
    preview: (@Composable (TrickplayTile) -> Unit)? = null,
) {
    val currentModel by rememberUpdatedState(model)
    val onCommit by rememberUpdatedState(onSeek)
    var drag by remember { mutableStateOf<Long?>(null) }
    val accent = Color(0xFF9AB5FF)
    val type = LocalRexTypography.current
    BoxWithConstraints(modifier.testTag("player_timeline")) {
        val previewWidth = if (type.tv) 192.dp else 160.dp
        drag?.let { position ->
            val available = (maxWidth - previewWidth).coerceAtLeast(0.dp)
            val offset = (maxWidth * model.fraction(position) - previewWidth / 2).coerceIn(0.dp, available)
            Column(Modifier.offset(x = offset, y = if (type.tv) (-134).dp else (-116).dp)
                .width(previewWidth).rexOverlaySurface().padding(6.dp)) {
                if (preview != null) model.trickplayAt(position)?.let { preview(it) }
                Text(listOfNotNull(formatPlaybackTime(position), model.chapterAt(position)?.name).joinToString(" · "),
                    style = type.caption.tabular(), color = LocalRexColors.current.text)
            }
        }
        Canvas(Modifier.fillMaxWidth().height(32.dp)
            .pointerInput(Unit) {
                detectTapGestures { pos -> onCommit((currentModel.durationMs * (pos.x / size.width).coerceIn(0f, 1f)).toLong()) }
            }
            .pointerInput(Unit) {
                fun position(x: Float) = (currentModel.durationMs * (x / size.width).coerceIn(0f, 1f)).toLong()
                detectDragGestures(
                    onDragStart = { drag = position(it.x) },
                    onDragEnd = { drag?.let(onCommit); drag = null },
                    onDragCancel = { drag = null },
                ) { change, _ ->
                    change.consume()
                    drag = position(change.position.x)
                }
            }) {
            val height = (if (drag != null || type.tv) 6.dp else 4.dp).toPx()
            val y = (size.height - height) / 2
            val pos = model.fraction(drag ?: model.positionMs)
            drawRect(Color.White.copy(alpha = .20f), Offset(0f, y), Size(size.width, height))
            drawRect(Color.White.copy(alpha = .34f), Offset(0f, y), Size(size.width * model.fraction(model.bufferedMs), height))
            model.segments.forEach {
                val from = model.fraction((it.start * 1000).toLong()) * size.width
                val to = model.fraction((it.end * 1000).toLong()) * size.width
                if (to > from) drawRect((RexExtendedColors.skip[it.kind] ?: accent).copy(alpha = .82f),
                    Offset(from, y), Size(to - from, height))
            }
            drawRect(accent, Offset(0f, y + 2.dp.toPx()), Size(size.width * pos, height - 2.dp.toPx()))
            model.chapters.forEach { chapter ->
                val x = size.width * model.fraction(chapter.startPositionTicks.raw / 10_000)
                drawCircle(Color.White, 2.dp.toPx(), Offset(x, size.height / 2))
            }
            if (drag != null) drawCircle(accent.copy(alpha = .3f), 12.dp.toPx(), Offset(size.width * pos, size.height / 2))
            drawCircle(Color.White, (if (drag == null) 7.dp else 9.dp).toPx(), Offset(size.width * pos, size.height / 2))
        }
    }
}

fun formatPlaybackTime(ms: Long): String {
    val seconds = ms.coerceAtLeast(0) / 1000
    val minutes = (seconds % 3600) / 60
    val tail = "${minutes.toString().padStart(2, '0')}:${(seconds % 60).toString().padStart(2, '0')}"
    return if (seconds >= 3600) "${seconds / 3600}:$tail" else tail
}
