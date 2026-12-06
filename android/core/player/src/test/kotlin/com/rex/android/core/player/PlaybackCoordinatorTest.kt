package com.rex.android.core.player

import android.view.Surface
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

    private class FakeEngine(override val kind: PlayerEngineKind, val events: MutableList<String>) : RexPlayerEngine {
        override val snapshot = MutableStateFlow(PlayerSnapshot(engineKind = kind))
        override val tick = MutableStateFlow(PlaybackTick())
        var startMs = 0L
        fun firstFrame(at: Long) {
            tick.value = PlaybackTick(at, 100_000, 100_000)
            snapshot.value = snapshot.value.copy(firstFrameRendered = true, phase = PlaybackPhase.PLAYING)
        }
        override fun load(generation: Long, request: PlaybackMediaRequest) {
            startMs = request.startPositionMs
            snapshot.value = snapshot.value.copy(generation = generation, phase = PlaybackPhase.LOADING)
        }
        override fun attachSurface(surface: Surface, width: Int, height: Int) = Unit
        override fun resizeSurface(width: Int, height: Int) = Unit
        override fun detachSurface() { events += "$kind:detach" }
        override fun play() = Unit
        override fun pause() = Unit
        override fun seek(positionMs: Long) = Unit
        override fun setRate(rate: Float) = Unit
        override fun selectTracks(audio: String?, primarySubtitle: String?, secondarySubtitle: String?) = Unit
        override fun setVideoFit(fit: VideoFit) = Unit
        override fun stop() { events += "$kind:stop" }
        override fun release() { events += "$kind:release" }
    }
}
