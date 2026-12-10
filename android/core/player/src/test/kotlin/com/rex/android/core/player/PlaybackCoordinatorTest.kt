package com.rex.android.core.player

import android.view.Surface
import androidx.media3.common.PlaybackException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PlaybackCoordinatorTest {
    @Test fun serializesSurfaceReplacementAndRollsBackOnlyOnce() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val events = mutableListOf<String>()
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, events).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        try {
            playback.open(PlaybackMediaRequest("file:///local.mkv", "movie"))
            val initial = playback.snapshot.value
            playback.attach(initial.surfaceEpoch) { events += "surface:first" }
            runCurrent()
            engines[0].firstFrame(42_000)
            runCurrent()
            val switched = launch { playback.switchEngine(PlayerEngineKind.LIBMPV) }
            runCurrent()
            switched.join()
            val pending = playback.snapshot.value
            assertTrue(pending.generation > initial.generation)
            assertTrue(pending.surfaceEpoch > initial.surfaceEpoch)
            assertEquals(42_000L, playback.tick.value.positionMs)
            assertEquals(listOf("MEDIA3:stop", "MEDIA3:detach", "MEDIA3:release"), events.takeLast(3))
            playback.attach(initial.surfaceEpoch) { fail("A stale surface must never attach") }
            playback.attach(pending.surfaceEpoch) { events += "surface:mpv" }
            runCurrent()
            assertEquals(PlaybackPhase.LOADING, playback.snapshot.value.phase)
            advanceTimeBy(10_002)
            runCurrent()
            val restored = playback.snapshot.value
            assertEquals(PlayerEngineKind.MEDIA3, restored.engineKind)
            assertTrue(restored.surfaceEpoch > pending.surfaceEpoch)
            playback.attach(restored.surfaceEpoch) { events += "surface:restored" }
            runCurrent()
            assertEquals(42_000L, engines.last().startMs)
            advanceTimeBy(10_002)
            runCurrent()
            assertEquals(3, engines.size)
            assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        } finally {
            Dispatchers.resetMain()
        }
    }

    @Test fun unavailableLibmpvFallsBackBeforePublishingASurface() = runTest {
        val kinds = mutableListOf<PlayerEngineKind>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            kinds += kind
            FakeEngine(kind, mutableListOf()).apply {
                if (kind == PlayerEngineKind.LIBMPV) {
                    snapshot.value = snapshot.value.copy(capabilities = EngineCapabilities(isAvailable = false))
                }
            }
        }, { request, _, _ -> request }, {}, { emptyList() })
        playback.open(PlaybackMediaRequest("file:///local.mkv", "movie"), PlayerEngineKind.LIBMPV)
        assertEquals(listOf(PlayerEngineKind.LIBMPV, PlayerEngineKind.MEDIA3), kinds)
        assertEquals(PlayerEngineKind.MEDIA3, playback.snapshot.value.engineKind)
        assertEquals(PlaybackPhase.WAITING_SURFACE, playback.snapshot.value.phase)
        assertEquals(1L, playback.snapshot.value.surfaceEpoch)
        assertNotNull(playback.snapshot.value.warning)
    }

    @Test fun autoRetriesPreFirstFrameCodecFailureWithLibmpvExactlyOnce() = runTest {
        val events = mutableListOf<String>()
        val engines = mutableListOf<FakeEngine>()
        val phases = mutableListOf<PlaybackPhase>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, events).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            playback.snapshot.collect { phases += it.phase }
        }
        playback.open(PlaybackMediaRequest("file:///local.mkv", "episode", startPositionMs = 42_000))
        val initial = playback.snapshot.value
        playback.attach(initial.surfaceEpoch) {}
        runCurrent()

        engines.single().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        val fallback = playback.snapshot.value
        assertEquals(listOf(PlayerEngineKind.MEDIA3, PlayerEngineKind.LIBMPV), engines.map { it.kind })
        assertEquals(listOf("MEDIA3:stop", "MEDIA3:detach", "MEDIA3:release"), events)
        assertTrue(fallback.generation > initial.generation)
        assertTrue(fallback.surfaceEpoch > initial.surfaceEpoch)
        assertEquals(PlaybackPhase.WAITING_SURFACE, fallback.phase)
        assertFalse(PlaybackPhase.FAILED in phases)
        playback.attach(fallback.surfaceEpoch) {}
        runCurrent()
        assertEquals(42_000L, engines.last().startMs)

        engines.last().fail("mpv.failure")
        runCurrent()
        advanceTimeBy(10_001)
        runCurrent()

        assertEquals(2, engines.size)
        assertEquals(PlayerEngineKind.LIBMPV, playback.snapshot.value.engineKind)
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals("mpv.failure", playback.snapshot.value.errorCode)
    }

    @Test fun pinnedMedia3DoesNotRetryCodecFailureWithLibmpv() = runTest {
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, mutableListOf()).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        playback.open(PlaybackMediaRequest("file:///local.mkv", "episode"), PlayerEngineKind.MEDIA3)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()

        engines.single().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(PlayerEngineKind.MEDIA3, engines.single().kind)
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(MEDIA3_DECODER_ERROR_CODE, playback.snapshot.value.errorCode)
    }

    @Test fun autoKeepsMedia3ForNetworkErrorsAndFailuresAfterFirstFrame() = runTest {
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, mutableListOf()).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        val request = PlaybackMediaRequest("file:///local.mkv", "episode")
        playback.open(request)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        val networkError = "media3.${PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED}"
        engines.single().fail(networkError)
        runCurrent()
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(networkError, playback.snapshot.value.errorCode)

        playback.open(request)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.last().firstFrame(42_000)
        runCurrent()
        engines.last().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(listOf(PlayerEngineKind.MEDIA3, PlayerEngineKind.MEDIA3), engines.map { it.kind })
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(MEDIA3_DECODER_ERROR_CODE, playback.snapshot.value.errorCode)
    }

    @Test fun unavailableLibmpvPreservesOriginalMedia3Error() = runTest {
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, mutableListOf()).also(engines::add).apply {
                if (kind == PlayerEngineKind.LIBMPV) {
                    snapshot.value = snapshot.value.copy(capabilities = EngineCapabilities(isAvailable = false))
                }
            }
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        playback.open(PlaybackMediaRequest("file:///local.mkv", "episode"))
        val initial = playback.snapshot.value
        playback.attach(initial.surfaceEpoch) {}
        runCurrent()

        engines.single().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(listOf(PlayerEngineKind.MEDIA3, PlayerEngineKind.LIBMPV), engines.map { it.kind })
        assertEquals(initial.surfaceEpoch, playback.snapshot.value.surfaceEpoch)
        assertEquals(PlayerEngineKind.MEDIA3, playback.snapshot.value.engineKind)
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(MEDIA3_DECODER_ERROR_CODE, playback.snapshot.value.errorCode)
    }

    @Test fun openCanRecoverAfterThePreviousEngineThrowsOnRelease() = runTest {
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, mutableListOf()).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        val request = PlaybackMediaRequest("file:///local.mkv", "movie")
        playback.open(request)
        engines.single().releaseFailure = IllegalStateException("Release failed")

        playback.open(request)
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(1, engines.size)

        playback.open(request)
        assertEquals(PlaybackPhase.WAITING_SURFACE, playback.snapshot.value.phase)
        assertEquals(2, engines.size)
    }

    @Test fun autoFallbackCanRecoverAfterAnEngineThrowsOnDetach() = runTest {
        val events = mutableListOf<String>()
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, events).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        val request = PlaybackMediaRequest("file:///local.mkv", "episode")
        playback.open(request)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.single().detachFailure = IllegalStateException("Detach failed")
        engines.single().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(listOf("MEDIA3:stop", "MEDIA3:detach", "MEDIA3:release"), events)

        playback.open(request)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.last().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(listOf(PlayerEngineKind.MEDIA3, PlayerEngineKind.MEDIA3, PlayerEngineKind.LIBMPV),
            engines.map { it.kind })
        assertEquals(PlaybackPhase.WAITING_SURFACE, playback.snapshot.value.phase)
    }

    @Test fun autoDoesNotRetryCodecFailureWhenRestoringASourceThatRenderedAFrame() = runTest {
        val engines = mutableListOf<FakeEngine>()
        val playback = AndroidPlaybackCoordinator(backgroundScope, { kind ->
            FakeEngine(kind, mutableListOf()).also(engines::add)
        }, { request, _, _ -> request }, {}, { emptyList() },
            releaseDispatcher = { StandardTestDispatcher(testScheduler) })
        val request = PlaybackMediaRequest("file:///local.mkv", "episode")
        playback.open(request)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.single().firstFrame(42_000)
        runCurrent()

        playback.replaceSource(request.copy(uri = "file:///replacement.mkv"))
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.last().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(3, engines.size)
        assertEquals(PlaybackPhase.WAITING_SURFACE, playback.snapshot.value.phase)
        playback.attach(playback.snapshot.value.surfaceEpoch) {}
        runCurrent()
        engines.last().fail(MEDIA3_DECODER_ERROR_CODE)
        runCurrent()

        assertEquals(List(3) { PlayerEngineKind.MEDIA3 }, engines.map { it.kind })
        assertEquals(PlaybackPhase.FAILED, playback.snapshot.value.phase)
        assertEquals(MEDIA3_DECODER_ERROR_CODE, playback.snapshot.value.errorCode)
    }

    private class FakeEngine(override val kind: PlayerEngineKind, val events: MutableList<String>) : RexPlayerEngine {
        override val snapshot = MutableStateFlow(PlayerSnapshot(engineKind = kind))
        override val tick = MutableStateFlow(PlaybackTick())
        var startMs = 0L
        var detachFailure: Exception? = null
        var releaseFailure: Exception? = null
        fun firstFrame(at: Long) {
            tick.value = PlaybackTick(at, 100_000, 100_000)
            snapshot.value = snapshot.value.copy(firstFrameRendered = true, phase = PlaybackPhase.PLAYING)
        }
        fun fail(code: String) {
            snapshot.value = snapshot.value.copy(phase = PlaybackPhase.FAILED, error = "Playback failed", errorCode = code)
        }
        override fun load(generation: Long, request: PlaybackMediaRequest) {
            startMs = request.startPositionMs
            snapshot.value = snapshot.value.copy(generation = generation, phase = PlaybackPhase.LOADING)
        }
        override fun attachSurface(surface: Surface, width: Int, height: Int) = Unit
        override fun resizeSurface(width: Int, height: Int) = Unit
        override fun detachSurface() {
            events += "$kind:detach"
            detachFailure?.let { throw it }
        }
        override fun play() = Unit
        override fun pause() = Unit
        override fun seek(positionMs: Long) = Unit
        override fun setRate(rate: Float) = Unit
        override fun selectTracks(audio: String?, primarySubtitle: String?, secondarySubtitle: String?) = Unit
        override fun setVideoFit(fit: VideoFit) = Unit
        override fun stop() { events += "$kind:stop" }
        override fun release() {
            events += "$kind:release"
            releaseFailure?.let { throw it }
        }
    }
}
