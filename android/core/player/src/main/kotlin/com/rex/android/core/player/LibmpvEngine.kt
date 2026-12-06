package com.rex.android.core.player

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.view.Surface
import android.util.Log
import com.rex.android.core.nativebridge.isMpvSupported
import `is`.xyz.mpv.MPV
import `is`.xyz.mpv.MPVNode
import java.io.File
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

class LibmpvEngine(private val context: Context) : RexPlayerEngine {
    override val kind = PlayerEngineKind.LIBMPV
    private val state = MutableStateFlow(PlayerSnapshot(engineKind = kind))
    override val snapshot = state.asStateFlow()
    private val clock = MutableStateFlow(PlaybackTick())
    override val tick = clock.asStateFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val surfaceLock = Any()
    private var player: MPV? = null
    private var attached = false
    private var surface: Surface? = null
    private var playbackRestarted = false
    private val audioFocus = MpvAudioFocus(context.applicationContext, ::pause)
    private var loaded = false
    private var descriptor: ParcelFileDescriptor? = null
    private val subtitleDescriptors = mutableListOf<ParcelFileDescriptor>()
    private var request: PlaybackMediaRequest? = null

    init {
        try {
            check(isMpvSupported()) { "Unsupported libmpv client API" }
            val native = MPV(context.applicationContext, context.noBackupFilesDir.resolve("mpv").absolutePath)
            player = native
            val options = linkedMapOf(
                "config" to "no", "msg-level" to "all=no", "load-scripts" to "no", "ytdl" to "no", "osc" to "no",
                "input-default-bindings" to "no", "idle" to "yes", "keep-open" to "yes", "hr-seek" to "yes",
                "vo" to "gpu", "gpu-context" to "android", "opengl-es" to "yes",
                "force-window" to "no", "network-timeout" to "10", "tls-verify" to "yes",
                "load-unsafe-playlists" to "no", "autoload-files" to "no",
            )
            options.forEach { (key, value) -> native.setOptionString(key, value).verify("mpv option $key") }
            state.update { it.copy(capabilities = EngineCapabilities(supportsDualSubtitles = true, supportsShaders = true)) }
            scope.launch(start = CoroutineStart.UNDISPATCHED) {
                native.eventFlow.collect { (event, data) -> onEvent(native, event, data) }
            }
            scope.launch {
                while (isActive) {
                    if (loaded) sample(native)
                    delay(100)
                }
            }
        } catch (_: LinkageError) {
            unavailable("libmpv could not load for this ABI")
        } catch (_: Exception) {
            unavailable("libmpv initialization failed")
        }
    }

    private fun unavailable(reason: String) {
        runCatching { player?.close() }
        player = null
        state.update { it.copy(capabilities = EngineCapabilities(isAvailable = false, unavailableReason = reason)) }
    }

    override fun attachSurface(surface: Surface, width: Int, height: Int) = synchronized(surfaceLock) {
        val native = player ?: return@synchronized
        if (attached || !surface.isValid) return@synchronized
        native.attachSurface(surface)
        this.surface = surface
        attached = true
        try {
            resizeSurface(width, height)
            native.setPropertyString("vo", "gpu").verify("mpv video output")
        } catch (error: Exception) {
            detachSurface()
            throw error
        }
    }

    override fun detachSurface() = synchronized(surfaceLock) {
        val native = player
        val shouldDetach = native != null && attached
        val failure = detachMpvSurface(
            { if (shouldDetach) native.setPropertyString("vo", "null").verify("mpv video detach") },
            { if (shouldDetach) native.setPropertyLong("wid", 0).verify("mpv window detach") },
            { if (shouldDetach) native.detachSurface() },
            {
                surface = null
                attached = false
            },
        )
        if (failure != null) Log.w(TAG, "libmpv surface cleanup returned an error")
    }

    override fun resizeSurface(width: Int, height: Int) {
        synchronized(surfaceLock) {
            if (width > 0 && height > 0) player?.setPropertyString("android-surface-size", "${width}x$height")
        }
    }

    override fun load(generation: Long, request: PlaybackMediaRequest) {
        val native = player ?: error("libmpv is unavailable")
        check(attached)
        require(request.trustedLoopback || !request.uri.startsWith("http", true)) {
            "Remote media requires a guarded loopback lease for libmpv"
        }
        val url = mediaUrl(request.uri)
        this.request = request
        loaded = false
        playbackRestarted = false
        val paused = request.initiallyPaused || !audioFocus.acquire()
        state.update { it.copy(generation = generation, phase = PlaybackPhase.LOADING, paused = paused,
            firstFrameRendered = false, rate = request.rate, tracks = emptyList(),
            warning = if (paused && !request.initiallyPaused) AUDIO_FOCUS_WARNING else null) }
        clock.value = PlaybackTick(request.startPositionMs)
        val options = linkedMapOf(
            "start" to (request.startPositionMs.coerceAtLeast(0) / 1000.0).toString(),
            "pause" to if (paused) "yes" else "no",
            "hwdec" to mpvHardwareDecoder(request.hwdec),
            "ao" to mpvAudioOutput(request.audioEngine),
            "speed" to request.rate.toString(),
        )
        options.putAll(fileHeaderOptions(request.headers))
        val packed = options.entries.joinToString(",") { (name, value) -> "$name=${mpvEscape(value)}" }
        native.command("loadfile", url, "replace", "-1", packed).verify("mpv load")
        setDelays(request.audioDelay, request.subtitleDelay)
        setSubtitleStyle(request.subtitleStyle)
        setTuning(request.tuning)
        setShader(request.shader)
        setVideoFit(request.videoFit)
    }

    private fun mediaUrl(value: String, subtitle: Boolean = false): String {
        val uri = Uri.parse(value)
        return when (uri.scheme?.lowercase()) {
            "content" -> {
                val file = context.contentResolver.openFileDescriptor(uri, "r") ?: error("Cannot open media document")
                if (subtitle) subtitleDescriptors.add(file)
                else {
                    descriptor?.close()
                    descriptor = file
                }
                "fd://${file.fd}"
            }
            "file" -> requireNotNull(uri.path)
            "http" -> {
                require(uri.host == "127.0.0.1" && uri.userInfo == null) { "mpv requires a loopback media lease" }
                value
            }
            null -> File(value).absolutePath
            else -> error("Unsupported mpv media scheme")
        }
    }

    private fun onEvent(native: MPV, event: Int, data: MPVNode) {
        if (native !== player || request == null) return
        when (event) {
            MPV.mpvEvent.MPV_EVENT_FILE_LOADED -> {
                loaded = true
                val options = requireNotNull(request)
                val subtitleFailed = options.subtitleUris.map { uri ->
                    runCatching { native.command("sub-add", mediaUrl(uri, true), "auto").verify("mpv subtitle load") }
                        .onFailure { Log.w(TAG, "libmpv could not attach an external subtitle") }.isFailure
                }.any { it }
                refreshTracks(native)
                val available = state.value.tracks
                val audio = options.audio?.pick(available.filter { it.kind == "audio" })?.id
                val primary = options.subtitle?.pick(available.filter { it.kind == "subtitle" })?.id
                    ?: available.firstOrNull { it.kind == "subtitle" && it.selected }?.id
                val secondary = options.secondarySubtitle?.pick(available.filter { it.kind == "subtitle" && it.id != primary })?.id
                selectTracks(audio, primary.takeIf { options.subtitleEnabled }, secondary.takeIf { options.subtitleEnabled })
                if (subtitleFailed) state.update { it.copy(warning = "An external subtitle could not be loaded") }
            }
            MPV.mpvEvent.MPV_EVENT_PLAYBACK_RESTART -> {
                if (!loaded) return
                playbackRestarted = true
                sample(native)
            }
            MPV.mpvEvent.MPV_EVENT_END_FILE -> {
                val reasonNode = (data as? MPVNode.MapNode)?.value?.get("reason")
                val reason = (reasonNode as? MPVNode.StringNode)?.value
                val reasonCode = (reasonNode as? MPVNode.IntNode)?.value?.toInt()
                if (reason == "eof" || reasonCode == 0) state.update { it.copy(phase = PlaybackPhase.ENDED) }
                else if (reason == "error" || reasonCode == 4) {
                    state.update { it.copy(phase = PlaybackPhase.FAILED, error = "libmpv could not play the source") }
                }
                loaded = false
                audioFocus.release()
            }
        }
    }

    private fun sample(native: MPV) {
        if (native !== player) return
        fun ms(property: String) = ((native.getPropertyDouble(property) ?: 0.0) * 1000).toLong().coerceAtLeast(0)
        val position = ms("time-pos")
        clock.value = PlaybackTick(position, ms("duration"), position + ms("demuxer-cache-duration"))
        val paused = native.getPropertyBoolean("pause") ?: false
        val cache = native.getPropertyBoolean("paused-for-cache") ?: false
        val specs = VideoSpecs(native.getPropertyLong("video-params/w")?.toInt() ?: 0,
            native.getPropertyLong("video-params/h")?.toInt() ?: 0,
            native.getPropertyDouble("container-fps")?.toFloat() ?: 0f,
            native.getPropertyString("video-codec"), native.getPropertyString("video-params/gamma"),
            native.getPropertyString("audio-codec-name"))
        val firstFrame = state.value.firstFrameRendered || mpvFirstFrameReady(
            restarted = playbackRestarted,
            videoSelected = specs.width > 0 || (native.getPropertyLong("vid") ?: 0) > 0,
            videoConfigured = native.getPropertyBoolean("vo-configured") == true,
            videoOutputWidth = native.getPropertyLong("video-out-params/w") ?: 0,
            audioSelected = (native.getPropertyLong("aid") ?: 0) > 0 ||
                specs.audio != null && native.getPropertyString("aid") != "no",
            positionMs = position,
            paused = paused,
            startPositionMs = request?.startPositionMs ?: 0,
        )
        state.update {
            val phase = when {
                !firstFrame -> PlaybackPhase.LOADING
                cache -> PlaybackPhase.BUFFERING
                paused -> PlaybackPhase.PAUSED
                else -> PlaybackPhase.PLAYING
            }
            it.copy(phase = phase, paused = paused, specs = specs, firstFrameRendered = firstFrame)
        }
    }

    private fun refreshTracks(native: MPV) {
        val count = native.getPropertyLong("track-list/count")?.toInt()?.coerceIn(0, 256) ?: 0
        val tracks = (0 until count).mapNotNull { index ->
            val prefix = "track-list/$index"
            val id = native.getPropertyLong("$prefix/id")?.toString() ?: return@mapNotNull null
            val type = when (native.getPropertyString("$prefix/type")) {
                "audio" -> "audio"
                "sub" -> "subtitle"
                else -> return@mapNotNull null
            }
            val codec = native.getPropertyString("$prefix/codec")
            PlayerTrack(id, type, native.getPropertyString("$prefix/lang"), native.getPropertyString("$prefix/title"),
                codec, native.getPropertyBoolean("$prefix/selected") == true, codec in BITMAP_CODECS)
        }
        state.update { it.copy(tracks = tracks) }
    }

    override fun play() {
        val native = player ?: return
        if (request != null && audioFocus.acquire()) {
            native.setPropertyBoolean("pause", false)
            state.update { if (it.warning == AUDIO_FOCUS_WARNING) it.copy(warning = null) else it }
        }
    }

    override fun pause() {
        try {
            if (request != null) {
                player?.setPropertyBoolean("pause", true)
                state.update { it.copy(paused = true, phase = if (it.firstFrameRendered) PlaybackPhase.PAUSED else it.phase) }
            }
        } finally {
            audioFocus.release()
        }
    }
    override fun seek(positionMs: Long) {
        player?.command("seek", (positionMs.coerceAtLeast(0) / 1000.0).toString(), "absolute+exact")
    }
    override fun setRate(rate: Float) {
        val speed = rate.coerceIn(.25f, 4f)
        player?.setPropertyDouble("speed", speed.toDouble())
        state.update { it.copy(rate = speed) }
    }

    override fun selectTracks(audio: String?, primarySubtitle: String?, secondarySubtitle: String?) {
        val native = player ?: return
        val subtitles = state.value.tracks.filter { it.kind == "subtitle" }
        val primary = subtitles.firstOrNull { it.id == primarySubtitle }
        val secondary = subtitles.firstOrNull { it.id == secondarySubtitle && it.id != primary?.id }
        val conflict = primary?.bitmap == true && secondary?.bitmap == true
        native.setPropertyString("secondary-sid", "no")
        native.setPropertyString("aid", audio?.takeIf { id -> id.all(Char::isDigit) } ?: "auto")
        native.setPropertyString("sid", primary?.id ?: "no")
        if (!conflict && secondary != null) native.setPropertyString("secondary-sid", secondary.id)
        state.update { it.copy(warning = if (conflict) "Two bitmap subtitle tracks cannot play together" else it.warning) }
        refreshTracks(native)
    }

    override fun setDelays(audioSeconds: Double, subtitleSeconds: Double) {
        player?.setPropertyDouble("audio-delay", audioSeconds.coerceIn(-15.0, 15.0))
        player?.setPropertyDouble("sub-delay", subtitleSeconds.coerceIn(-15.0, 15.0))
    }

    override fun setSubtitleStyle(style: SubtitleStyle) {
        val native = player ?: return
        native.setPropertyString("sub-ass-override", if (style.overrideAss) "force" else "no")
        native.setPropertyLong("sub-font-size", style.size.coerceIn(12, 100).toLong())
        if (Regex("#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?").matches(style.color)) {
            native.setPropertyString("sub-color", style.color)
        }
        native.setPropertyLong("sub-border-size", style.outline.coerceIn(0, 8).toLong())
        native.setPropertyLong("sub-pos", style.position.coerceIn(0, 100).toLong())
        val alpha = (style.backgroundOpacity.coerceIn(0f, 1f) * 255).toInt()
        native.setPropertyString("sub-back-color", "#%02X000000".format(java.util.Locale.ROOT, alpha))
        native.setPropertyDouble("sub-scale", style.bitmapScale.coerceIn(.5f, 2f).toDouble())
    }

    override fun setTuning(tuning: VideoTuning) {
        val native = player ?: return
        mapOf("brightness" to tuning.brightness, "contrast" to tuning.contrast,
            "saturation" to tuning.saturation, "gamma" to tuning.gamma).forEach { (key, value) ->
            native.setPropertyLong(key, value.coerceIn(-100, 100).toLong())
        }
    }

    override fun setVideoFit(fit: VideoFit) {
        val native = player ?: return
        native.setPropertyBoolean("keepaspect", fit != VideoFit.STRETCH)
        native.setPropertyString("video-unscaled", if (fit == VideoFit.ORIGINAL) "downscale-big" else "no")
        native.setPropertyDouble("panscan", if (fit == VideoFit.ZOOM) 1.0 else 0.0)
        state.update { it.copy(videoFit = fit) }
    }

    override fun setShader(preset: ShaderPreset) {
        val native = player ?: return
        native.command("change-list", "glsl-shaders", "clr", "")
        val name = preset.file ?: return
        runCatching {
            val destination = File(context.filesDir, "shaders").apply { mkdirs() }.resolve(name)
            val asset = context.assets.open("shaders/$name").use { it.readBytes() }
            if (!destination.isFile || !destination.readBytes().contentEquals(asset)) {
                val temp = File.createTempFile("shader-", ".tmp", destination.parentFile)
                try {
                    temp.writeBytes(asset)
                    java.nio.file.Files.move(temp.toPath(), destination.toPath(),
                        java.nio.file.StandardCopyOption.REPLACE_EXISTING, java.nio.file.StandardCopyOption.ATOMIC_MOVE)
                } finally {
                    temp.delete()
                }
            }
            native.command("change-list", "glsl-shaders", "append", destination.path).verify("mpv shader")
        }.onFailure { state.update { it.copy(warning = "This shader could not be applied") } }
    }

    override fun stop() {
        request = null
        loaded = false
        playbackRestarted = false
        audioFocus.release()
        player?.command("stop")
    }

    override fun release() {
        scope.cancel()
        audioFocus.release()
        synchronized(surfaceLock) {
            detachSurface()
            player?.close()
            player = null
            descriptor?.close()
            descriptor = null
            subtitleDescriptors.forEach { runCatching { it.close() } }
            subtitleDescriptors.clear()
        }
    }

    private fun Int.verify(operation: String) { check(this >= 0) { "$operation failed ($this)" } }

    private companion object {
        const val TAG = "RexLibmpv"
        const val AUDIO_FOCUS_WARNING = "Audio focus is unavailable"
        val BITMAP_CODECS = setOf("hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub")
    }
}

internal fun fileHeaderOptions(headers: Map<String, String>): Map<String, String> {
    val fileOptions = linkedMapOf<String, String>()
    val fields = mutableListOf<String>()
    headers.forEach { (key, value) ->
        require(Regex("[A-Za-z0-9!#$%&'*+.^_`|~-]+").matches(key) &&
            value.all { it == '\t' || it in ' '..'~' } && value.length <= 4096) { "Invalid media request header" }
        when (key.lowercase()) {
            "user-agent" -> fileOptions["user-agent"] = value
            "referer" -> fileOptions["referrer"] = value
            else -> fields += mpvEscape("$key: $value")
        }
    }
    if (fields.isNotEmpty()) fileOptions["http-header-fields-append"] = fields.joinToString(",")
    return fileOptions
}

private fun mpvEscape(value: String): String = "%${value.encodeToByteArray().size}%$value"


internal fun detachMpvSurface(
    resetVideo: () -> Unit, clearWindow: () -> Unit, detachNative: () -> Unit, resetState: () -> Unit,
): Throwable? = try {
    val video = runCatching(resetVideo)
    val window = runCatching(clearWindow)
    val surface = runCatching(detachNative)
    video.exceptionOrNull() ?: window.exceptionOrNull() ?: surface.exceptionOrNull()
} finally {
    resetState()
}

internal fun mpvHardwareDecoder(value: String) = when (value) {
    "mediacodec-copy", "mediacodec", "no" -> value
    else -> "mediacodec-copy,mediacodec"
}

internal fun mpvAudioOutput(value: String) = when (value) {
    "audiotrack", "opensles", "aaudio" -> value
    else -> "audiotrack,opensles"
}

internal fun mpvFirstFrameReady(
    restarted: Boolean, videoSelected: Boolean, videoConfigured: Boolean, videoOutputWidth: Long,
    audioSelected: Boolean, positionMs: Long, paused: Boolean, startPositionMs: Long = 0,
): Boolean = if (videoSelected) {
    restarted && (videoConfigured || videoOutputWidth > 0 || !paused && positionMs > startPositionMs)
} else {
    audioSelected && (positionMs > 0 || restarted && paused)
}
