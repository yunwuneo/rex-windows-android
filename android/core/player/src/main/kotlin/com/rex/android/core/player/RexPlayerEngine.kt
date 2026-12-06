package com.rex.android.core.player

import android.view.Surface
import com.rex.android.core.model.SkipSegment
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.json.JsonObject

enum class PlayerEngineKind { AUTO, MEDIA3, LIBMPV }
enum class AutoFrameRate { OFF, SEAMLESS, ALWAYS }
enum class VideoFit { FIT, ZOOM, STRETCH, ORIGINAL }
enum class ShaderPreset(val file: String?) {
    OFF(null), CAS("cas.glsl"), ANIME4K_FAST("anime4k-fast.glsl"), ANIME4K_HQ("anime4k-hq.glsl"),
}
enum class PlaybackPhase { IDLE, WAITING_SURFACE, LOADING, BUFFERING, PLAYING, PAUSED, ENDED, FAILED }

data class EngineCapabilities(
    val isAvailable: Boolean = true,
    val unavailableReason: String? = null,
    val hdrFormats: Set<String> = emptySet(),
    val supportsDolbyVisionDirect: Boolean = false,
    val supportsAudioPassthrough: Boolean = false,
    val passthroughEncodings: Set<Int> = emptySet(),
    val supportsAutoFrameRate: Boolean = false,
    val supportsDualSubtitles: Boolean = false,
    val supportsShaders: Boolean = false,
)

data class PlaybackTick(val positionMs: Long = 0, val durationMs: Long = 0, val bufferedMs: Long = 0)
data class PlayerTrack(
    val id: String, val kind: String, val language: String?, val title: String?,
    val codec: String?, val selected: Boolean, val bitmap: Boolean = false,
)
data class TrackPreference(val language: String? = null, val title: String? = null, val codec: String? = null) {
    fun pick(tracks: List<PlayerTrack>): PlayerTrack? = tracks
        .map { track ->
            val score = (if (language != null && language.equals(track.language, true)) 4 else 0) +
                (if (title != null && title == track.title) 2 else 0) +
                (if (codec != null && codec.equals(track.codec, true)) 1 else 0)
            track to score
        }
        .maxByOrNull { it.second }?.takeIf { it.second > 0 }?.first
}
data class SubtitleStyle(
    val size: Int = 42, val color: String = "#FFFFFFFF", val outline: Int = 2,
    val position: Int = 100, val overrideAss: Boolean = false,
    val backgroundOpacity: Float = 0f, val bitmapScale: Float = 1f,
)
data class VideoTuning(val brightness: Int = 0, val contrast: Int = 0, val saturation: Int = 0, val gamma: Int = 0)
data class VideoSpecs(
    val width: Int = 0, val height: Int = 0, val fps: Float = 0f, val codec: String? = null,
    val dynamicRange: String? = null, val audio: String? = null,
)

data class PlaybackSyncTarget(
    val catalogId: String, val itemId: String, val sourceId: String?, val playSessionId: String,
)

class MediaLease(val url: String, val close: suspend () -> Unit)

data class PlaybackMediaRequest(
    val uri: String,
    val mediaId: String,
    val headers: Map<String, String> = emptyMap(),
    val startPositionMs: Long = 0,
    val initiallyPaused: Boolean = false,
    val rate: Float = 1f,
    val audio: TrackPreference? = null,
    val subtitle: TrackPreference? = null,
    val secondarySubtitle: TrackPreference? = null,
    val subtitleEnabled: Boolean = true,
    val subtitleUris: List<String> = emptyList(),
    val subtitleMimeTypes: Map<String, String> = emptyMap(),
    val subtitleDelay: Double = 0.0,
    val audioDelay: Double = 0.0,
    val subtitleStyle: SubtitleStyle = SubtitleStyle(),
    val tuning: VideoTuning = VideoTuning(),
    val videoFit: VideoFit = VideoFit.FIT,
    val shader: ShaderPreset = ShaderPreset.OFF,
    val afr: AutoFrameRate = AutoFrameRate.SEAMLESS,
    val passthrough: Boolean = false,
    val hwdec: String = "auto",
    val audioEngine: String = "auto",
    val subtitleFailures: Int = 0,
    val allowHttp: Boolean = false,
    val allowPrivateSource: Boolean = false,
    val trustedLoopback: Boolean = false,
    val sync: PlaybackSyncTarget? = null,
    val skipQuery: JsonObject? = null,
    val lease: MediaLease? = null,
    val pluginCandidateId: String? = null,
) {
    // Media URLs and headers can contain lease tokens and credentials.
    override fun toString() = "PlaybackMediaRequest"
}

data class PlayerSnapshot(
    val generation: Long = 0, val surfaceEpoch: Long = 0, val engineKind: PlayerEngineKind = PlayerEngineKind.MEDIA3,
    val phase: PlaybackPhase = PlaybackPhase.IDLE, val firstFrameRendered: Boolean = false,
    val capabilities: EngineCapabilities = EngineCapabilities(), val tracks: List<PlayerTrack> = emptyList(),
    val specs: VideoSpecs = VideoSpecs(), val error: String? = null, val warning: String? = null,
    val skipSegments: List<SkipSegment> = emptyList(), val paused: Boolean = false, val rate: Float = 1f,
    val videoFit: VideoFit = VideoFit.FIT,
    val mediaSourceId: String? = null,
    val errorCode: String? = null,
)

interface RexPlayerEngine {
    val kind: PlayerEngineKind
    val snapshot: StateFlow<PlayerSnapshot>
    val tick: StateFlow<PlaybackTick>
    fun attachSurface(surface: Surface, width: Int, height: Int)
    fun detachSurface()
    fun resizeSurface(width: Int, height: Int)
    fun load(generation: Long, request: PlaybackMediaRequest)
    fun play()
    fun pause()
    fun seek(positionMs: Long)
    fun setRate(rate: Float)
    fun selectTracks(audio: String?, primarySubtitle: String?, secondarySubtitle: String? = null)
    fun setVideoFit(fit: VideoFit)
    fun setDelays(audioSeconds: Double, subtitleSeconds: Double) {}
    fun setSubtitleStyle(style: SubtitleStyle) {}
    fun setTuning(tuning: VideoTuning) {}
    fun setShader(preset: ShaderPreset) {}
    fun stop()
    fun release()
}


fun shouldKeepPlaybackScreenOn(snapshot: PlayerSnapshot, visible: Boolean): Boolean =
    visible && !snapshot.paused && (snapshot.phase == PlaybackPhase.PLAYING || snapshot.phase == PlaybackPhase.BUFFERING)
