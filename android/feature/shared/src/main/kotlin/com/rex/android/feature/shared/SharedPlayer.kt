package com.rex.android.feature.shared

import com.rex.android.core.model.normalizeExternalImageUri
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import coil3.BitmapImage
import coil3.imageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Size
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.DanmuComment
import com.rex.android.core.model.MediaChapter
import com.rex.android.core.model.TrickplayInfo
import com.rex.android.core.player.*
import com.rex.android.core.nativebridge.isMpvSupported
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun SharedPlayer(
    player: PlayerViewModel,
    mediaId: String,
    inPictureInPicture: Boolean,
    active: Boolean,
    onBack: () -> Unit,
    comments: List<DanmuComment> = emptyList(),
    danmuSettings: DanmuSettings = DanmuSettings(),
    skipMode: (String) -> SkipMode = { if (it in setOf("intro", "credits")) SkipMode.MANUAL else SkipMode.OFF },
    skipNotice: SkipNotice = SkipNotice.BEFORE,
    chapters: List<MediaChapter> = emptyList(),
    trickplay: TrickplayInfo? = null,
    catalogId: String? = null,
    sourceId: String? = null,
) {
    val snapshot by player.snapshot.collectAsState()
    val tick by player.tick.collectAsState()
    val error by player.error.collectAsState()
    val machine = remember { SkipOverlayStateMachine() }
    var prompt by remember { mutableStateOf<SkipPrompt?>(null) }
    var seekEpoch by remember { mutableLongStateOf(0) }
    val scope = player.coordinator
    fun seek(toMs: Long) {
        seekEpoch++
        scope.seek(toMs, snapshot.generation)
    }
    fun skip(action: SkipAction, elapsedMs: Long = 0) {
        if (snapshot.firstFrameRendered) {
            machine.advance(snapshot.generation, mediaId, tick.positionMs, snapshot.skipSegments,
                skipMode, skipNotice, elapsedMs, snapshot.paused, action = action)?.let(::seek)
            prompt = machine.prompt
        } else prompt = null
    }
    val onSkipTick by rememberUpdatedState<(Long) -> Unit>({ elapsed -> skip(SkipAction.TICK, elapsed) })
    LaunchedEffect(snapshot.generation) {
        var previousTick = android.os.SystemClock.elapsedRealtime()
        while (true) {
            kotlinx.coroutines.delay(100)
            val now = android.os.SystemClock.elapsedRealtime()
            onSkipTick((now - previousTick).coerceIn(0L, 250L))
            previousTick = now
        }
    }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        if (active) RexPlayerSurfaceHost(scope, snapshot, Modifier.fillMaxSize())
        val spacing = LocalRexSpacing.current
        val horizontal = spacing.pageHorizontal
        val top = spacing.pageVertical + 12.dp
        StartupSpecHud(snapshot, Modifier.align(Alignment.TopStart).padding(start = horizontal, top = top),
            enabled = !inPictureInPicture)
        if (!inPictureInPicture) {
            DanmuCanvas(comments, tick.positionMs, snapshot.paused, seekEpoch, danmuSettings, Modifier.fillMaxSize())
            PixelDinoLoader(snapshot, modifier = Modifier.align(Alignment.Center))
            if (snapshot.phase == PlaybackPhase.BUFFERING) {
                Text("Buffering", Modifier.align(Alignment.TopEnd).padding(end = horizontal, top = top)
                    .rexOverlaySurface(1).padding(8.dp), color = LocalRexColors.current.text)
            }
            SkipOverlay(prompt, { skip(it) }, Modifier.align(Alignment.BottomEnd).padding(end = horizontal, bottom = 98.dp))
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .padding(horizontal = horizontal, vertical = spacing.pageVertical)
                .rexOverlaySurface(3).padding(horizontal = 12.dp, vertical = 6.dp)) {
                val status = error?.message ?: snapshot.localizedPlaybackError() ?: snapshot.warning
                if (status != null) Text(status, style = LocalRexTypography.current.caption, color = LocalRexColors.current.warning)
                PlayerTimeline(PlayerTimelineModel(tick.durationMs, tick.positionMs, tick.bufferedMs, chapters,
                    snapshot.skipSegments, trickplay, catalogId, mediaId, sourceId), ::seek, preview = { TrickplayPreview(it) })
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                    TextButton(onClick = onBack) { Text("Close") }
                    TextButton(onClick = { if (snapshot.paused) scope.play() else scope.pause() }) {
                        Text(if (snapshot.paused) "Play" else "Pause")
                    }
                    Text(formatPlaybackTime(tick.positionMs) + " / " + formatPlaybackTime(tick.durationMs),
                        style = LocalRexTypography.current.caption.tabular(), color = LocalRexColors.current.text,
                        modifier = Modifier.weight(1f))
                    TextButton(
                        onClick = { player.switchEngine(if (snapshot.engineKind == PlayerEngineKind.MEDIA3)
                            PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3) },
                        enabled = snapshot.phase in setOf(PlaybackPhase.PLAYING, PlaybackPhase.PAUSED, PlaybackPhase.BUFFERING),
                        modifier = Modifier.testTag("player_engine_switch_btn"),
                    ) { Text(if (snapshot.engineKind == PlayerEngineKind.MEDIA3) "Media3" else "libmpv") }
                }
            }
        }
    }
}

@Composable
fun TrickplayPreview(tile: TrickplayTile) {
    val context = LocalContext.current
    val bitmap by produceState<Bitmap?>(null, tile.uri) {
        val request = ImageRequest.Builder(context).data(normalizeExternalImageUri(tile.uri) ?: return@produceState).allowHardware(false).size(Size.ORIGINAL).build()
        val loaded = context.imageLoader.execute(request) as? SuccessResult
        value = (loaded?.image as? BitmapImage)?.bitmap
    }
    val grid = bitmap ?: return
    if (tile.x < 0 || tile.y < 0 || tile.x + tile.width > grid.width || tile.y + tile.height > grid.height) return
    val image = remember(grid, tile) { Bitmap.createBitmap(grid, tile.x, tile.y, tile.width, tile.height).asImageBitmap() }
    Image(image, contentDescription = null, modifier = Modifier.fillMaxWidth().aspectRatio(tile.width.toFloat() / tile.height))
}


@Composable
fun mpvAvailable(): Boolean {
    val available by produceState(false) { value = withContext(Dispatchers.IO) { isMpvSupported() } }
    return available
}

@Composable
fun catalogTlsHelp(): String = stringResource(R.string.catalog_tls_help)
