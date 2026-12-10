package com.rex.android.core.player

import android.content.Context
import android.net.Uri
import android.view.Surface
import androidx.media3.common.text.Cue
import com.rex.android.core.model.PlaybackReport
import com.rex.android.core.model.Ticks
import com.rex.android.core.nativebridge.RexAppError
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.network.AndroidSmbLoopbackProxy
import com.rex.android.core.network.GuardedMediaProxy
import java.util.UUID
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.*
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

class AndroidPlaybackCoordinator internal constructor(
    private val scope: CoroutineScope,
    private val makeEngine: (PlayerEngineKind) -> RexPlayerEngine,
    private val prepare: suspend (PlaybackMediaRequest, PlayerEngineKind, Long) -> PlaybackMediaRequest,
    private val report: suspend (PlaybackReport) -> Unit,
    private val skipSegments: suspend (JsonObject) -> List<com.rex.android.core.model.SkipSegment>,
    private val closeProxies: suspend () -> Unit = {},
    private val releaseDispatcher: (PlayerEngineKind) -> CoroutineDispatcher = {
        if (it == PlayerEngineKind.LIBMPV) Dispatchers.IO else Dispatchers.Main.immediate
    },
) {
    constructor(context: Context, scope: CoroutineScope, repository: RexCoreRepository) :
        this(context.applicationContext, scope, repository, PlayerSources(context.applicationContext, repository))

    private constructor(context: Context, scope: CoroutineScope, repository: RexCoreRepository, sources: PlayerSources) :
        this(scope, { kind -> if (kind == PlayerEngineKind.LIBMPV) LibmpvEngine(context) else Media3Engine(context) },
            sources::prepare, repository::reportPlayback, repository::skipSegments, sources::close)

    private val lock = Mutex()
    private val state = MutableStateFlow(PlayerSnapshot())
    val snapshot = state.asStateFlow()
    private val clock = MutableStateFlow(PlaybackTick())
    val tick = clock.asStateFlow()
    internal val subtitleCues = MutableStateFlow<List<Cue>>(emptyList())
    internal val subtitleStyle = MutableStateFlow(SubtitleStyle())
    private val reportQueue = Channel<PlaybackReport>(Channel.UNLIMITED)
    private val reporter = scope.launch {
        for (event in reportQueue) {
            try {
                report(event)
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                state.update { it.copy(warning = "Playback progress could not be synchronized") }
            }
        }
    }
    private val periodic = scope.launch {
        while (isActive) {
            delay(10_000)
            if (snapshot.value.firstFrameRendered && !snapshot.value.paused) queueProgress("progress")
        }
    }

    private data class Session(
        val id: String,
        val request: PlaybackMediaRequest,
        val kind: PlayerEngineKind,
        val started: Boolean = false,
        val retryCodecFailureWithMpv: Boolean = false,
    )
    private data class Attempt(val session: Session, val restore: Session?, val notice: String?)
    private var generation = 0L
    private var epoch = 0L
    private var engine: RexPlayerEngine? = null
    private var attachedEngine: RexPlayerEngine? = null
    private var activeSurface: Surface? = null
    private var attempt: Attempt? = null
    private var prepared: PlaybackMediaRequest? = null
    private var callbacks: Job? = null
    private var firstFrameWatch: Job? = null
    private var prepareJob: Job? = null
    private var skipJob: Job? = null
    private var retiring: Deferred<Boolean>? = null
    private var closed = false

    /** Called from the main dispatcher. Each transition retires the previous decoder before a new surface is published. */
    suspend fun open(request: PlaybackMediaRequest, kind: PlayerEngineKind = PlayerEngineKind.AUTO) = lock.withLock {
        check(!closed)
        queueProgress("stopped")
        val selected = when (kind) {
            PlayerEngineKind.AUTO -> if (request.secondarySubtitle != null || request.shader != ShaderPreset.OFF)
                PlayerEngineKind.LIBMPV else PlayerEngineKind.MEDIA3
            else -> kind
        }
        val session = Session(UUID.randomUUID().toString(), request, selected,
            retryCodecFailureWithMpv = kind == PlayerEngineKind.AUTO && selected == PlayerEngineKind.MEDIA3)
        val fallback = session.copy(kind = PlayerEngineKind.MEDIA3).takeIf { selected == PlayerEngineKind.LIBMPV }
        start(Attempt(session, fallback, null))
    }

    suspend fun switchEngine(kind: PlayerEngineKind, expectedGeneration: Long = snapshot.value.generation) = lock.withLock {
        if (closed || expectedGeneration != generation || kind == PlayerEngineKind.AUTO) return@withLock
        val saved = capturedSession()?.copy(retryCodecFailureWithMpv = false) ?: return@withLock
        if (saved.kind == kind) return@withLock
        queueProgress("progress")
        start(Attempt(saved.copy(kind = kind), saved, null))
    }

    suspend fun replaceSource(request: PlaybackMediaRequest, expectedGeneration: Long = snapshot.value.generation) = lock.withLock {
        if (closed || expectedGeneration != generation) return@withLock
        val previous = capturedSession() ?: return@withLock
        require(request.mediaId == previous.request.mediaId) { "Use open for a different episode" }
        val next = previous.request.copy(
            uri = request.uri, headers = request.headers, subtitleUris = request.subtitleUris,
            subtitleMimeTypes = request.subtitleMimeTypes, subtitleFailures = request.subtitleFailures,
            startPositionMs = clock.value.positionMs, sync = request.sync, lease = request.lease,
            allowHttp = request.allowHttp, allowPrivateSource = request.allowPrivateSource, trustedLoopback = request.trustedLoopback,
            pluginCandidateId = request.pluginCandidateId,
        )
        queueProgress("progress")
        start(Attempt(previous.copy(request = next), previous, null))
    }

    suspend fun addExternalSubtitle(uri: String, fileName: String? = null,
                                    expectedGeneration: Long = snapshot.value.generation) = lock.withLock {
        if (closed || expectedGeneration != generation) return@withLock
        val previous = capturedSession() ?: return@withLock
        if (uri in previous.request.subtitleUris) return@withLock
        val mime = subtitleMimeType(fileName)
        val mimeTypes = if (mime == null) previous.request.subtitleMimeTypes else previous.request.subtitleMimeTypes + (uri to mime)
        val next = previous.request.copy(subtitleUris = previous.request.subtitleUris + uri,
            subtitleMimeTypes = mimeTypes, subtitleEnabled = true)
        queueProgress("progress")
        start(Attempt(previous.copy(request = next), previous, null))
    }

    private fun capturedSession(): Session? {
        val session = attempt?.session ?: return null
        val old = state.value
        val tracks = old.tracks.filter { it.selected }
        fun PlayerTrack.preference() = TrackPreference(language, title, codec)
        val subtitles = tracks.filter { it.kind == "subtitle" }
        return session.copy(request = session.request.copy(
            startPositionMs = clock.value.positionMs, initiallyPaused = old.paused, rate = old.rate,
            audio = tracks.firstOrNull { it.kind == "audio" }?.preference() ?: session.request.audio,
            subtitle = subtitles.firstOrNull()?.preference() ?: session.request.subtitle,
            secondarySubtitle = subtitles.getOrNull(1)?.preference() ?: session.request.secondarySubtitle,
        ))
    }

    private suspend fun start(next: Attempt, codecFailure: PlayerSnapshot? = null) {
        val inherited = listOfNotNull(next.session.request.lease, next.restore?.request?.lease)
        val previousAttempts = listOfNotNull(attempt?.session?.request?.lease, attempt?.restore?.request?.lease)
        val gen = ++generation
        firstFrameWatch?.cancel()
        prepareJob?.cancelAndJoin()
        skipJob?.cancel()
        callbacks?.cancel()
        callbacks = null
        subtitleCues.value = emptyList()
        var choice = next
        attempt = choice
        val stopped = retireEngine()
        releasePrepared()
        previousAttempts.distinct().filterNot { it in inherited }.forEach { closeLease(it) }
        if (!stopped) {
            state.update { it.copy(generation = gen, phase = PlaybackPhase.FAILED,
                error = "The previous decoder has not released its surface") }
            return
        }
        var candidate = createEngine(choice.session.kind)
        if (candidate == null || !candidate.snapshot.value.capabilities.isAvailable) {
            candidate?.release()
            val fallback = choice.restore
            if (fallback == null) {
                if (codecFailure != null) {
                    attempt = choice.copy(session = choice.session.copy(kind = PlayerEngineKind.MEDIA3))
                }
                state.update { it.copy(generation = gen, phase = PlaybackPhase.FAILED,
                    error = codecFailure?.error ?: "The requested playback engine is unavailable",
                    errorCode = codecFailure?.errorCode) }
                return
            }
            choice = Attempt(fallback, null, "${choice.session.kind} unavailable. Continuing with ${fallback.kind}.")
            candidate = createEngine(fallback.kind)
            if (candidate == null || !candidate.snapshot.value.capabilities.isAvailable) {
                candidate?.release()
                state.update { it.copy(generation = gen, phase = PlaybackPhase.FAILED, error = "Playback engine is unavailable") }
                return
            }
        }
        attempt = choice
        engine = candidate
        activeSurface = null
        state.value = PlayerSnapshot(generation = gen, surfaceEpoch = ++epoch, engineKind = candidate.kind,
            phase = PlaybackPhase.WAITING_SURFACE, capabilities = candidate.snapshot.value.capabilities,
            paused = choice.session.request.initiallyPaused, rate = choice.session.request.rate, warning = choice.notice,
            skipSegments = if (choice.session.started) state.value.skipSegments else emptyList(),
            mediaSourceId = choice.session.request.sync?.sourceId)
        clock.value = PlaybackTick(positionMs = choice.session.request.startPositionMs)
    }

    private fun createEngine(kind: PlayerEngineKind): RexPlayerEngine? = try {
        makeEngine(kind)
    } catch (_: LinkageError) {
        null
    } catch (_: Exception) {
        null
    }

    private suspend fun retireEngine(): Boolean {
        val old = engine
        engine = null
        if (old != null) {
            val destroy: suspend () -> Unit = {
                try {
                    old.stop()
                } finally {
                    try {
                        old.detachSurface()
                    } finally {
                        old.release()
                    }
                }
            }
            retiring = scope.async(releaseDispatcher(old.kind)) {
                runCatching { destroy() }.isSuccess
            }
        }
        val pending = retiring ?: return true
        return try {
            withTimeoutOrNull(3_000) {
                try {
                    pending.await()
                } catch (_: CancellationException) {
                    currentCoroutineContext().ensureActive()
                    false
                }
            } ?: false
        } finally {
            if (pending.isCompleted) {
                retiring = null
                attachedEngine = null
                activeSurface = null
            }
        }
    }

    fun onSurfaceReady(surfaceEpoch: Long, surface: Surface, width: Int, height: Int) {
        attach(surfaceEpoch, surface) { it.attachSurface(surface, width, height) }
    }

    internal fun attach(surfaceEpoch: Long, surface: Surface? = null, bind: (RexPlayerEngine) -> Unit) {
        val current = engine ?: return
        val pending = attempt ?: return
        if (surfaceEpoch != epoch || attachedEngine === current || closed) return
        val gen = generation
        try {
            bind(current)
        } catch (_: Exception) {
            scheduleFailure(gen, "Video surface could not be attached")
            return
        }
        activeSurface = surface
        attachedEngine = current
        if (prepared != null || prepareJob?.isActive == true) return
        state.update { it.copy(phase = PlaybackPhase.LOADING) }
        prepareJob = scope.launch {
            var media: PlaybackMediaRequest? = null
            try {
                media = prepare(pending.session.request, current.kind, gen)
                if (generation != gen || engine !== current) return@launch
                prepared = media
                if (attachedEngine === current) load(current, gen, media)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RexAppError) {
                scheduleFailure(gen, error.message, error.code)
            } catch (_: Exception) {
                scheduleFailure(gen, "The media source could not be opened")
            } finally {
                if (media != null && prepared !== media) closeLease(media.lease)
            }
        }
    }

    private fun load(current: RexPlayerEngine, gen: Long, media: PlaybackMediaRequest) {
        callbacks?.cancel()
        try {
            current.load(gen, media)
        } catch (failure: Exception) {
            if (current.kind != PlayerEngineKind.MEDIA3 || !failure.isMedia3CodecException()) throw failure
            val incoming = current.snapshot.value.copy(phase = PlaybackPhase.FAILED,
                error = "The media decoder failed", errorCode = MEDIA3_DECODER_ERROR_CODE)
            scheduleEngineFailure(gen, incoming)
            return
        }
        callbacks = scope.launch {
            if (current is Media3Engine) {
                launch { current.cues.collect { if (gen == generation) subtitleCues.value = it } }
                launch { current.subtitleStyle.collect { if (gen == generation) subtitleStyle.value = it } }
            }
            launch {
                current.snapshot.collect { incoming ->
                    if (gen != generation || incoming.generation != gen) return@collect
                    val previous = state.value
                    if (incoming.phase == PlaybackPhase.FAILED && attempt?.canRetryWithMpv(incoming) == true) {
                        // Keep the startup overlay visible until the replacement engine is ready.
                        firstFrameWatch?.cancel()
                        scheduleEngineFailure(gen, incoming)
                        return@collect
                    }
                    state.value = incoming.copy(surfaceEpoch = epoch, skipSegments = previous.skipSegments,
                        warning = incoming.warning ?: previous.warning ?: if (media.subtitleFailures > 0)
                            "An external subtitle was blocked by the media proxy" else null,
                        mediaSourceId = previous.mediaSourceId)
                    if (incoming.firstFrameRendered && !previous.firstFrameRendered) {
                        clock.value = current.tick.value
                        firstFrameWatch?.cancel()
                        firstFrame(gen)
                    }
                    if (incoming.phase == PlaybackPhase.FAILED) {
                        scheduleFailure(gen, incoming.error ?: "Playback failed", incoming.errorCode)
                    }
                    if (incoming.phase == PlaybackPhase.ENDED && previous.phase != PlaybackPhase.ENDED) {
                        queueProgress("stopped", completed = true)
                    }
                }
            }
            launch {
                current.tick.collect { if (gen == generation) clock.value = it }
            }
        }
        firstFrameWatch = scope.launch {
            delay(10_000)
            if (gen == generation && !state.value.firstFrameRendered) scheduleFailure(gen, "The first frame timed out")
        }
    }

    private suspend fun firstFrame(gen: Long) {
        lock.withLock {
            val current = attempt ?: return
            if (gen != generation) return
            if (current.restore?.request?.lease !== current.session.request.lease) {
                closeLease(current.restore?.request?.lease)
            }
            attempt = current.copy(
                session = current.session.copy(started = true, retryCodecFailureWithMpv = false),
                restore = null,
            )
            queueProgress(if (current.session.started) "progress" else "playing")
            refreshSkipSegments()
        }
    }

    fun refreshSkipSegments() {
        val query = attempt?.session?.request?.skipQuery ?: return
        val gen = generation
        skipJob?.cancel()
        skipJob = scope.launch {
            try {
                val withDuration = JsonObject(query + ("duration" to JsonPrimitive(clock.value.durationMs / 1000.0)))
                val segments = skipSegments(withDuration)
                if (gen == generation) state.update { it.copy(skipSegments = segments) }
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                // A provider failure never ends playback.
            }
        }
    }

    private fun Attempt.canRetryWithMpv(failure: PlayerSnapshot): Boolean =
        restore == null && session.retryCodecFailureWithMpv && session.kind == PlayerEngineKind.MEDIA3 &&
            !failure.firstFrameRendered && !state.value.firstFrameRendered && isMedia3CodecError(failure.errorCode)

    private fun scheduleEngineFailure(gen: Long, failure: PlayerSnapshot) =
        scheduleFailure(gen, failure.error ?: "Playback failed", failure.errorCode, failure)

    private fun scheduleFailure(gen: Long, reason: String, code: String? = null, failure: PlayerSnapshot? = null) {
        scope.launch {
            lock.withLock {
                val pending = attempt ?: return@withLock
                if (gen != generation || closed) return@withLock
                val original = pending.restore
                if (original != null) {
                    start(Attempt(original, null, "$reason. Restored ${original.kind}."))
                } else if (failure != null && pending.canRetryWithMpv(failure)) {
                    val fallback = pending.session.copy(kind = PlayerEngineKind.LIBMPV, retryCodecFailureWithMpv = false)
                    start(Attempt(fallback, null, null), codecFailure = failure)
                } else {
                    firstFrameWatch?.cancel()
                    callbacks?.cancel()
                    retireEngine()
                    releasePrepared()
                    state.update { it.copy(phase = PlaybackPhase.FAILED, error = reason, errorCode = code) }
                }
            }
        }
    }

    fun onSurfaceResized(surfaceEpoch: Long, surface: Surface, width: Int, height: Int) {
        if (surfaceEpoch == epoch && surface === activeSurface) attachedEngine?.resizeSurface(width, height)
    }

    fun onSurfaceDestroyed(surfaceEpoch: Long, surface: Surface) {
        if (surfaceEpoch != epoch || surface !== activeSurface) return
        firstFrameWatch?.cancel()
        attachedEngine?.detachSurface()
        attachedEngine = null
        activeSurface = null
    }

    fun onSurfaceRecreated(surfaceEpoch: Long, surface: Surface, width: Int, height: Int) {
        val current = engine ?: return
        val media = prepared
        if (surfaceEpoch != epoch || attachedEngine != null || media == null) {
            onSurfaceReady(surfaceEpoch, surface, width, height)
            return
        }
        try {
            current.attachSurface(surface, width, height)
            attachedEngine = current
            activeSurface = surface
            if (callbacks == null) load(current, generation, media)
            else if (!state.value.firstFrameRendered) {
                val gen = generation
                firstFrameWatch = scope.launch {
                    delay(10_000)
                    if (gen == generation && !state.value.firstFrameRendered) scheduleFailure(gen, "The first frame timed out")
                }
            }
        } catch (_: Exception) {
            scheduleFailure(generation, "Video surface could not be reattached")
        }
    }

    fun background() {
        pause()
        val surface = activeSurface ?: return
        onSurfaceDestroyed(epoch, surface)
        state.update { it.copy(surfaceEpoch = ++epoch) }
    }

    fun play(expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.play()
    }

    fun pause(expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.pause()
        queueProgress("progress", paused = true)
    }

    fun seek(positionMs: Long, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration == generation) engine?.seek(positionMs)
    }

    fun setRate(rate: Float, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration == generation && rate.isFinite()) engine?.setRate(rate)
    }

    fun selectTracks(audio: String?, subtitle: String?, secondary: String?,
        expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration == generation) engine?.selectTracks(audio, subtitle, secondary)
    }

    fun setSubtitleStyle(style: SubtitleStyle, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.setSubtitleStyle(style)
        updateRequest { it.copy(subtitleStyle = style) }
    }

    fun setDelays(audioSeconds: Double, subtitleSeconds: Double, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation || !audioSeconds.isFinite() || !subtitleSeconds.isFinite()) return
        engine?.setDelays(audioSeconds, subtitleSeconds)
        updateRequest { it.copy(audioDelay = audioSeconds, subtitleDelay = subtitleSeconds) }
    }

    fun setTuning(tuning: VideoTuning, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.setTuning(tuning)
        updateRequest { it.copy(tuning = tuning) }
    }

    fun setShader(shader: ShaderPreset, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.setShader(shader)
        updateRequest { it.copy(shader = shader) }
    }

    fun setVideoFit(fit: VideoFit, expectedGeneration: Long = snapshot.value.generation) {
        if (expectedGeneration != generation) return
        engine?.setVideoFit(fit)
        updateRequest { it.copy(videoFit = fit) }
    }

    private inline fun updateRequest(transform: (PlaybackMediaRequest) -> PlaybackMediaRequest) {
        val current = attempt ?: return
        attempt = current.copy(session = current.session.copy(request = transform(current.session.request)))
    }

    private fun queueProgress(kind: String, paused: Boolean = state.value.paused, completed: Boolean = false) {
        val pending = attempt ?: return
        val session = pending.session
        val target = prepared?.sync ?: session.request.sync ?: return
        if (!session.started) return
        val t = clock.value
        reportQueue.trySend(PlaybackReport(kind, session.id, target.catalogId, target.itemId, target.sourceId,
            target.playSessionId, t.positionMs.toTicks(), t.durationMs.takeIf { it > 0 }?.toTicks(), paused, completed))
        if (kind == "stopped") attempt = pending.copy(session = session.copy(started = false))
    }

    suspend fun stop() = lock.withLock { stopLocked() }

    private suspend fun stopLocked() {
        queueProgress("stopped")
        generation++
        firstFrameWatch?.cancel()
        prepareJob?.cancelAndJoin()
        skipJob?.cancel()
        callbacks?.cancel()
        callbacks = null
        retireEngine()
        releasePrepared()
        val pending = attempt
        attempt = null
        listOfNotNull(pending?.session?.request?.lease, pending?.restore?.request?.lease).distinct().forEach { closeLease(it) }
        state.value = PlayerSnapshot(generation = generation, surfaceEpoch = ++epoch)
        clock.value = PlaybackTick()
    }

    suspend fun shutdown() {
        lock.withLock {
            if (closed) return
            closed = true
            stopLocked()
            periodic.cancel()
            reportQueue.close()
            closeProxies()
        }
        reporter.join()
    }

    private suspend fun releasePrepared() {
        val lease = prepared?.lease
        prepared = null
        closeLease(lease)
    }

    private suspend fun closeLease(lease: MediaLease?) {
        withContext(NonCancellable) { runCatching { lease?.close?.invoke() } }
    }

    private fun Long.toTicks() = Ticks(coerceIn(0, Long.MAX_VALUE / 10_000) * 10_000)
}

private class PlayerSources(private val context: Context, private val core: RexCoreRepository) {
    private var smb: AndroidSmbLoopbackProxy? = null
    private var media: GuardedMediaProxy? = null

    suspend fun prepare(request: PlaybackMediaRequest, kind: PlayerEngineKind, generation: Long): PlaybackMediaRequest {
        val plugin = request.pluginCandidateId
        if (plugin != null) {
            val id = nextLease.getAndIncrement().toULong()
            val url = core.openPluginStream(plugin, id)
            return request.copy(uri = url, headers = emptyMap(), trustedLoopback = true,
                lease = MediaLease(url) { core.releasePluginGeneration(id) })
        }
        if (request.uri.startsWith("smb://", true)) {
            val proxy = smb ?: AndroidSmbLoopbackProxy(context, core).also { smb = it }
            val session = UUID.randomUUID().toString()
            try {
                val url = proxy.openVideo(session, request.uri)
                val mimeTypes = request.subtitleMimeTypes.toMutableMap()
                val subs = request.subtitleUris.map { uri ->
                    if (!uri.startsWith("smb://", true)) return@map uri
                    val local = proxy.openSubtitle(session, uri)
                    val mime = mimeTypes.remove(uri) ?: subtitleMimeType(Uri.parse(uri).lastPathSegment)
                    if (mime != null) mimeTypes[local] = mime
                    local
                }
                return request.copy(uri = url, subtitleUris = subs, subtitleMimeTypes = mimeTypes,
                    headers = emptyMap(), trustedLoopback = true,
                    lease = MediaLease(url) { proxy.revokeSession(session) })
            } catch (error: Exception) {
                proxy.revokeSession(session)
                throw error
            }
        }
        val url = request.uri.toHttpUrlOrNull()
        val catalog = request.sync
        val hasCleartextSubtitle = request.subtitleUris.any { it.toHttpUrlOrNull()?.isHttps == false }
        if (!request.trustedLoopback && url != null && catalog != null &&
            shouldProxyCatalogMedia(kind, url.isHttps, request.allowHttp, hasCleartextSubtitle)) {
            val id = nextLease.getAndIncrement().toULong()
            try {
                val target = core.openCatalogPlaybackProxy(catalog.catalogId, catalog.itemId, catalog.sourceId, id)
                val types = target.subtitles.mapNotNull { uri ->
                    subtitleMimeType(Uri.parse(uri).lastPathSegment)?.let { uri to it }
                }.toMap()
                val localSubtitles = request.subtitleUris.filter { it.toHttpUrlOrNull() == null }
                return request.copy(uri = target.uri, headers = emptyMap(), allowHttp = false, allowPrivateSource = false, trustedLoopback = true,
                    subtitleUris = target.subtitles + localSubtitles,
                    subtitleMimeTypes = types + request.subtitleMimeTypes.filterKeys { it in localSubtitles }, subtitleFailures = target.subtitleFailures,
                    sync = catalog.copy(playSessionId = target.playSessionId ?: catalog.playSessionId),
                    lease = MediaLease(target.uri) { core.releaseCatalogPlaybackProxy(id) })
            } catch (error: Exception) {
                withContext(NonCancellable) { runCatching { core.releaseCatalogPlaybackProxy(id) } }
                throw error
            }
        }
        if (!request.trustedLoopback && url != null && kind == PlayerEngineKind.LIBMPV) {
            val proxy = media ?: GuardedMediaProxy().also { media = it }
            val local = withContext(Dispatchers.IO) { proxy.open(url, request.headers, request.allowHttp, request.allowPrivateSource) }
            return request.copy(uri = local.uri, headers = emptyMap(), allowPrivateSource = false, trustedLoopback = true,
                lease = MediaLease(local.uri, local.revoke))
        }
        return request.copy(lease = null)
    }

    private companion object {
        // Candidate generations belong to the shared native module APIs. Keep proxy leases separate.
        val nextLease = AtomicLong(Long.MIN_VALUE)
    }

    suspend fun close(): Unit = withContext(Dispatchers.IO) {
        smb?.close()
        media?.close()
    }
}


internal fun shouldProxyCatalogMedia(
    kind: PlayerEngineKind, https: Boolean, allowHttp: Boolean, hasCleartextSubtitle: Boolean = false,
): Boolean = if (https) kind == PlayerEngineKind.LIBMPV || hasCleartextSubtitle else allowHttp
