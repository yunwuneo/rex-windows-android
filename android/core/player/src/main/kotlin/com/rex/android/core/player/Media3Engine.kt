@file:androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)

package com.rex.android.core.player

import android.content.Context
import android.net.Uri
import android.util.Log
import android.view.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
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
        try {
            player?.clearVideoSurface()
        } catch (_: Throwable) {
            Log.w(TAG, "Media3 could not detach the video surface")
        } finally {
            prober.applyFrameRate(surface, 0f, AutoFrameRate.OFF)
            surface = null
        }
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
            val (userAgents, headers) = request.headers.entries.partition { it.key.equals("User-Agent", ignoreCase = true) }
            val http = OkHttpDataSource.Factory(client)
                .setUserAgent(userAgents.lastOrNull()?.value)
                .setDefaultRequestProperties(headers.associate { it.key to it.value })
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
            val code = when {
                isMedia3CodecError(error.errorCode) -> error.errorCode
                error.isMedia3CodecException() -> PlaybackException.ERROR_CODE_DECODING_FAILED
                else -> error.errorCode
            }
            state.update {
                it.copy(phase = PlaybackPhase.FAILED, error = context.getString(media3ErrorMessage(code)),
                    errorCode = "$MEDIA3_ERROR_PREFIX$code")
            }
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
        val session = mediaSession
        mediaSession = null
        try {
            session?.release()
        } finally {
            player?.let {
                player = null
                try {
                    it.clearVideoSurface()
                } catch (_: Throwable) {
                    Log.w(TAG, "Media3 could not clear the video surface during release")
                } finally {
                    it.release()
                }
            }
        }
    }

    override fun release() {
        scope.cancel()
        try {
            releasePlayer()
        } finally {
            prober.close()
        }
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
        const val TAG = "Media3Engine"
        val BITMAP_SUBTITLES = setOf("application/pgs", "application/vobsub", "application/dvbsubs")
    }
}


internal fun subtitleMimeType(fileName: String?): String? = when (fileName?.substringAfterLast('.')?.lowercase()) {
    "srt" -> "application/x-subrip"
    "ssa", "ass" -> "text/x-ssa"
    "vtt" -> "text/vtt"
    else -> null
}

private const val MEDIA3_ERROR_PREFIX = "media3."
internal const val MEDIA3_DECODER_ERROR_CODE = "$MEDIA3_ERROR_PREFIX${PlaybackException.ERROR_CODE_DECODING_FAILED}"

private fun String?.media3ErrorNumber(): Int? = this?.takeIf { it.startsWith(MEDIA3_ERROR_PREFIX) }
    ?.removePrefix(MEDIA3_ERROR_PREFIX)?.toIntOrNull()

internal fun isMedia3CodecError(code: String?): Boolean = isMedia3CodecError(code.media3ErrorNumber())

private fun isMedia3CodecError(code: Int?): Boolean = when (code) {
    PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
    PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED,
    PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
    PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED,
    PlaybackException.ERROR_CODE_DECODER_INIT_FAILED,
    PlaybackException.ERROR_CODE_DECODER_QUERY_FAILED,
    PlaybackException.ERROR_CODE_DECODING_FAILED,
    PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES,
    PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
    PlaybackException.ERROR_CODE_DECODING_RESOURCES_RECLAIMED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_INIT_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_WRITE_FAILED,
    PlaybackException.ERROR_CODE_VIDEO_FRAME_PROCESSOR_INIT_FAILED,
    PlaybackException.ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED -> true
    else -> false
}

internal fun Throwable.isMedia3CodecException(): Boolean = generateSequence(this) { it.cause }.take(16).any { cause ->
    cause.javaClass.name.startsWith("android.media.MediaCodec") || cause.stackTrace.any {
        it.className.startsWith("android.media.MediaCodec") || it.className.endsWith(".LoudnessCodecController")
    }
}

@Composable
fun PlayerSnapshot.localizedPlaybackError(): String? {
    val media3Code = errorCode.media3ErrorNumber()
    return if (media3Code == null) error else stringResource(media3ErrorMessage(media3Code))
}

private fun media3ErrorMessage(code: Int): Int = when (code) {
    PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED -> R.string.player_error_network
    PlaybackException.ERROR_CODE_TIMEOUT,
    PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT -> R.string.player_error_timeout
    PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS,
    PlaybackException.ERROR_CODE_IO_INVALID_HTTP_CONTENT_TYPE -> R.string.player_error_server
    PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND -> R.string.player_error_missing
    PlaybackException.ERROR_CODE_IO_NO_PERMISSION -> R.string.player_error_permission
    PlaybackException.ERROR_CODE_IO_CLEARTEXT_NOT_PERMITTED -> R.string.player_error_cleartext
    PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
    PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED,
    PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
    PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES -> R.string.player_error_unsupported
    PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
    PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED -> R.string.player_error_malformed
    PlaybackException.ERROR_CODE_DECODER_INIT_FAILED,
    PlaybackException.ERROR_CODE_DECODER_QUERY_FAILED,
    PlaybackException.ERROR_CODE_DECODING_FAILED,
    PlaybackException.ERROR_CODE_DECODING_RESOURCES_RECLAIMED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_INIT_FAILED,
    PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_WRITE_FAILED,
    PlaybackException.ERROR_CODE_VIDEO_FRAME_PROCESSOR_INIT_FAILED,
    PlaybackException.ERROR_CODE_VIDEO_FRAME_PROCESSING_FAILED -> R.string.player_error_decoder
    else -> R.string.player_error_generic
}
