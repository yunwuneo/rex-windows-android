@file:androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)

package com.rex.android.core.player

import android.content.Context
import android.net.Uri
import android.view.Surface
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.PlaceholderDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import com.rex.android.core.network.SafeRedirectInterceptor
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

class Media3Engine(private val context: Context) : RexPlayerEngine {
    override val kind = PlayerEngineKind.MEDIA3
    private val state = MutableStateFlow(PlayerSnapshot(engineKind = kind))
    override val snapshot = state.asStateFlow()
    private val clock = MutableStateFlow(PlaybackTick())
    override val tick = clock.asStateFlow()
    internal val cues = MutableStateFlow<List<Cue>>(emptyList())
    internal val subtitleStyle = MutableStateFlow(SubtitleStyle())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val prober = DeviceCapabilityProber(context)
    private var player: ExoPlayer? = null
    private var mediaSession: MediaSession? = null
    private var surface: Surface? = null
    private var request: PlaybackMediaRequest? = null
    private val trackOverrides = mutableMapOf<String, Pair<Int, TrackSelectionOverride>>()
    private var preferencesApplied = false

    init {
        scope.launch { prober.capabilities.collect { caps -> state.update { it.copy(capabilities = caps) } } }
        scope.launch {
            while (isActive) {
                player?.let(::sample)
                delay(100)
            }
        }
    }

    override fun attachSurface(surface: Surface, width: Int, height: Int) {
        this.surface = surface
        player?.setVideoSurface(surface)
        applyFrameRate(state.value.specs.fps)
    }

    override fun detachSurface() {
        player?.clearVideoSurface()
        prober.applyFrameRate(surface, 0f, AutoFrameRate.OFF)
        surface = null
    }

    override fun resizeSurface(width: Int, height: Int) = Unit

    override fun load(generation: Long, request: PlaybackMediaRequest) {
        releasePlayer()
        this.request = request
        preferencesApplied = false
        trackOverrides.clear()
        cues.value = emptyList()
        subtitleStyle.value = request.subtitleStyle
        state.value = PlayerSnapshot(generation = generation, engineKind = kind,
            phase = PlaybackPhase.LOADING, paused = request.initiallyPaused, rate = request.rate,
            capabilities = prober.capabilities.value)
        clock.value = PlaybackTick(positionMs = request.startPositionMs)
        val url = request.uri.toHttpUrlOrNull()
        val dataSource = if (url == null) DefaultDataSource.Factory(context, PlaceholderDataSource.FACTORY) else {
            val client = SafeRedirectInterceptor.client(url, request.allowHttp, request.trustedLoopback, request.allowPrivateSource)
            val http = OkHttpDataSource.Factory(client).setDefaultRequestProperties(request.headers.toMap())
            DefaultDataSource.Factory(context, http)
        }
        val renderers = if (request.passthrough) DefaultRenderersFactory(context) else PcmRenderers(context)
        renderers.setEnableDecoderFallback(true)
        val next = ExoPlayer.Builder(context, renderers)
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSource))
            .setAudioAttributes(AudioAttributes.DEFAULT, true)
            .setHandleAudioBecomingNoisy(true)
            .setReleaseTimeoutMs(2_500)
            .setDetachSurfaceTimeoutMs(2_500)
            .setVideoChangeFrameRateStrategy(
                if (request.afr == AutoFrameRate.SEAMLESS) C.VIDEO_CHANGE_FRAME_RATE_STRATEGY_ONLY_IF_SEAMLESS
                else C.VIDEO_CHANGE_FRAME_RATE_STRATEGY_OFF,
            )
            .build()
        player = next
        next.addListener(listener(next))
        mediaSession = MediaSession.Builder(context, next).setId(UUID.randomUUID().toString()).build()
        next.setVideoSurface(surface)
        setVideoFit(request.videoFit)
        val item = MediaItem.Builder().setMediaId(request.mediaId).setUri(request.uri)
            .setSubtitleConfigurations(request.subtitleUris.mapNotNull { subtitleConfiguration(it, request.subtitleMimeTypes[it]) }).build()
        next.setMediaItem(item, request.startPositionMs.coerceAtLeast(0))
        next.playWhenReady = !request.initiallyPaused
        next.setPlaybackSpeed(request.rate)
        next.prepare()
    }

    private fun listener(exo: ExoPlayer): Player.Listener = object : Player.Listener {
        override fun onCues(cueGroup: CueGroup) {
            if (player === exo) cues.value = cueGroup.cues
        }
        override fun onRenderedFirstFrame() {
            if (player !== exo) return
            state.update { it.copy(firstFrameRendered = true) }
            applyFrameRate(state.value.specs.fps)
        }

        override fun onVideoSizeChanged(videoSize: VideoSize) {
            if (player !== exo) return
            updateSpecs(exo)
        }

        override fun onEvents(player: Player, events: Player.Events) {
            if (this@Media3Engine.player !== exo) return
            sample(exo)
            updateSpecs(exo)
            state.update {
                val phase = when {
                    exo.playerError != null -> PlaybackPhase.FAILED
                    exo.playbackState == Player.STATE_ENDED -> PlaybackPhase.ENDED
                    exo.playbackState == Player.STATE_BUFFERING && it.firstFrameRendered -> PlaybackPhase.BUFFERING
                    exo.playbackState == Player.STATE_BUFFERING -> PlaybackPhase.LOADING
                    exo.playbackState == Player.STATE_READY && !exo.playWhenReady -> PlaybackPhase.PAUSED
                    exo.playbackState == Player.STATE_READY -> PlaybackPhase.PLAYING
                    else -> it.phase
                }
                it.copy(phase = phase, paused = !exo.playWhenReady, rate = exo.playbackParameters.speed)
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            if (player !== exo) return
            state.update { it.copy(phase = PlaybackPhase.FAILED, error = error.errorCodeName) }
        }

        override fun onTracksChanged(tracks: Tracks) {
            if (player !== exo) return
            val available = buildList {
                trackOverrides.clear()
                tracks.groups.forEachIndexed { groupIndex, group ->
                    val kind = when (group.type) {
                        C.TRACK_TYPE_AUDIO -> "audio"
                        C.TRACK_TYPE_TEXT -> "subtitle"
                        else -> return@forEachIndexed
                    }
                    for (index in 0 until group.length) {
                        if (!group.isTrackSupported(index)) continue
                        val format = group.getTrackFormat(index)
                        val id = "$groupIndex:$index"
                        trackOverrides[id] = group.type to TrackSelectionOverride(group.mediaTrackGroup, index)
                        add(PlayerTrack(id, kind, format.language, format.label, format.codecs ?: format.sampleMimeType,
                            group.isTrackSelected(index), format.sampleMimeType in BITMAP_SUBTITLES))
                    }
                }
            }
            val options = request
            if (options != null && !preferencesApplied && available.isNotEmpty()) {
                preferencesApplied = true
                val audio = options.audio?.pick(available.filter { it.kind == "audio" })?.id
                val subtitle = options.subtitle?.pick(available.filter { it.kind == "subtitle" })?.id
                val params = exo.trackSelectionParameters.buildUpon()
                    .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, !options.subtitleEnabled)
                listOfNotNull(audio, subtitle).forEach { trackOverrides[it]?.second?.let(params::setOverrideForType) }
                exo.trackSelectionParameters = params.build()
            }
            state.update { it.copy(tracks = available) }
        }
    }

    private fun updateSpecs(exo: ExoPlayer) {
        val video = exo.videoFormat ?: return
        val audio = exo.audioFormat
        val range = when {
            video.sampleMimeType == "video/dolby-vision" -> "DV"
            video.colorInfo?.colorTransfer == C.COLOR_TRANSFER_HLG -> "HLG"
            video.colorInfo?.colorTransfer == C.COLOR_TRANSFER_ST2084 ->
                if (video.codecs?.contains("hdr10+", true) == true) "HDR10+" else "HDR10"
            else -> null
        }
        val specs = VideoSpecs(video.width, video.height, video.frameRate.takeIf { it > 0f } ?: 0f,
            video.codecs ?: video.sampleMimeType, range,
            when (audio?.sampleMimeType) {
                "audio/eac3-joc" -> "Atmos"
                else -> audio?.codecs ?: audio?.sampleMimeType
            })
        val oldFps = state.value.specs.fps
        state.update { it.copy(specs = specs) }
        if (oldFps != specs.fps) applyFrameRate(specs.fps)
    }

    private fun applyFrameRate(fps: Float) {
        val mode = request?.afr ?: AutoFrameRate.SEAMLESS
        prober.applyFrameRate(surface, fps, mode)
    }

    private fun sample(exo: ExoPlayer) {
        clock.value = PlaybackTick(exo.currentPosition.coerceAtLeast(0), exo.duration.coerceAtLeast(0),
            exo.bufferedPosition.coerceAtLeast(0))
    }

    override fun play() { player?.play() }
    override fun pause() { player?.pause() }
    override fun seek(positionMs: Long) { player?.seekTo(positionMs.coerceAtLeast(0)) }
    override fun setRate(rate: Float) { player?.setPlaybackSpeed(rate.coerceIn(.25f, 4f)) }

    override fun selectTracks(audio: String?, primarySubtitle: String?, secondarySubtitle: String?) {
        val exo = player ?: return
        val params = exo.trackSelectionParameters.buildUpon()
            .clearOverridesOfType(C.TRACK_TYPE_AUDIO).clearOverridesOfType(C.TRACK_TYPE_TEXT)
            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, primarySubtitle == null)
        listOfNotNull(audio, primarySubtitle).forEach { trackOverrides[it]?.second?.let(params::setOverrideForType) }
        exo.trackSelectionParameters = params.build()
        state.update { it.copy(warning = if (secondarySubtitle == null) null else "Switch to libmpv for dual subtitles") }
    }

    override fun setSubtitleStyle(style: SubtitleStyle) {
        subtitleStyle.value = style
    }

    override fun setVideoFit(fit: VideoFit) {
        state.update { it.copy(videoFit = fit) }
        player?.videoScalingMode = if (fit == VideoFit.ZOOM) C.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING
            else C.VIDEO_SCALING_MODE_SCALE_TO_FIT
    }

    override fun stop() { player?.stop() }

    private fun releasePlayer() {
        mediaSession?.release()
        mediaSession = null
        player?.let {
            player = null
            it.clearVideoSurface()
            it.release()
        }
    }

    override fun release() {
        scope.cancel()
        releasePlayer()
        prober.close()
    }

    private fun subtitleConfiguration(url: String, explicitMimeType: String?): MediaItem.SubtitleConfiguration? {
        val uri = Uri.parse(url)
        val type = explicitMimeType ?: subtitleMimeType(uri.lastPathSegment) ?: return null
        return MediaItem.SubtitleConfiguration.Builder(uri).setMimeType(type).build()
    }

    private class PcmRenderers(context: Context) : DefaultRenderersFactory(context) {
        override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioTrackPlaybackParams: Boolean): AudioSink =
            object : ForwardingAudioSink(DefaultAudioSink.Builder(context)
                .setEnableFloatOutput(enableFloatOutput)
                .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                .build()) {
                override fun getFormatSupport(format: Format): Int =
                    if (format.sampleMimeType == "audio/raw") super.getFormatSupport(format) else AudioSink.SINK_FORMAT_UNSUPPORTED

                override fun supportsFormat(format: Format): Boolean =
                    getFormatSupport(format) != AudioSink.SINK_FORMAT_UNSUPPORTED
            }
    }

    private companion object {
        val BITMAP_SUBTITLES = setOf("application/pgs", "application/vobsub", "application/dvbsubs")
    }
}


internal fun subtitleMimeType(fileName: String?): String? = when (fileName?.substringAfterLast('.')?.lowercase()) {
    "srt" -> "application/x-subrip"
    "ssa", "ass" -> "text/x-ssa"
    "vtt" -> "text/vtt"
    else -> null
}
