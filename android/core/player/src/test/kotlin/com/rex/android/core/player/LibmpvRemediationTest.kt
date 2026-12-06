package com.rex.android.core.player

import android.media.AudioManager
import org.junit.Assert.*
import org.junit.Test

class LibmpvRemediationTest {
    @Test fun detachesNativeSurfaceAndResetsStateAfterAnEarlierFailure() {
        var attached = true
        var surface: Any? = Any()
        val calls = mutableListOf<String>()
        val original = IllegalStateException("vo=null failed")
        val error = detachMpvSurface(
            { calls += "vo"; throw original },
            { calls += "wid"; error("wid=0 failed") },
            { calls += "JNI"; error("native detach failed") },
            { attached = false; surface = null },
        )
        assertSame(original, error)
        assertEquals(listOf("vo", "wid", "JNI"), calls)
        assertFalse(attached)
        assertNull(surface)
    }

    @Test fun confirmsVideoAfterPlaybackRestartAndHandlesAudioOnly() {
        assertTrue(mpvFirstFrameReady(true, true, true, 0, true, 0, true))
        assertTrue(mpvFirstFrameReady(true, true, false, 1920, true, 120, false))
        assertFalse(mpvFirstFrameReady(false, true, true, 1920, true, 500, false))
        assertFalse(mpvFirstFrameReady(true, true, false, 0, true, 500, false, startPositionMs = 500))
        assertTrue(mpvFirstFrameReady(true, true, false, 0, true, 600, false, startPositionMs = 500))
        assertTrue(mpvFirstFrameReady(false, false, false, 0, true, 100, false))
        assertTrue(mpvFirstFrameReady(true, false, false, 0, true, 0, true))
        assertFalse(mpvFirstFrameReady(true, false, false, 0, false, 100, false))
    }

    @Test fun acceptsOnlySupportedHardwareAndAudioOptions() {
        assertEquals("mediacodec-copy,mediacodec", mpvHardwareDecoder("auto"))
        assertEquals("mediacodec", mpvHardwareDecoder("mediacodec"))
        assertEquals("mediacodec-copy", mpvHardwareDecoder("mediacodec-copy"))
        assertEquals("no", mpvHardwareDecoder("no"))
        assertEquals("mediacodec-copy,mediacodec", mpvHardwareDecoder("d3d11va"))
        assertEquals("audiotrack,opensles", mpvAudioOutput("wasapi"))
        listOf("audiotrack", "opensles", "aaudio").forEach { assertEquals(it, mpvAudioOutput(it)) }
    }

    @Test fun probesDisplayModeSupportBeforeThereIsAPlaybackSurface() {
        assertTrue(supportsDisplayFrameRate(30, listOf(59.94f, 60f)))
        assertTrue(supportsDisplayFrameRate(35, listOf(24f, 60f)))
        assertFalse(supportsDisplayFrameRate(29, listOf(24f, 60f)))
        assertFalse(supportsDisplayFrameRate(35, listOf(Float.NaN, 60f, 60f)))
        assertFalse(supportsDisplayFrameRate(35, emptyList()))
    }

    @Test fun pausesOnAudioFocusLossAndHeadphoneDisconnect() {
        assertTrue(shouldPauseMpvAudio(AudioManager.AUDIOFOCUS_LOSS, null))
        assertTrue(shouldPauseMpvAudio(AudioManager.AUDIOFOCUS_LOSS_TRANSIENT, null))
        assertTrue(shouldPauseMpvAudio(AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK, null))
        assertTrue(shouldPauseMpvAudio(null, AudioManager.ACTION_AUDIO_BECOMING_NOISY))
        assertFalse(shouldPauseMpvAudio(AudioManager.AUDIOFOCUS_GAIN, null))
        assertFalse(shouldPauseMpvAudio(null, "another.broadcast"))
    }

    @Test fun keepsScreenOnOnlyDuringVisibleActivePlayback() {
        val playing = PlayerSnapshot(phase = PlaybackPhase.PLAYING)
        assertTrue(shouldKeepPlaybackScreenOn(playing, true))
        assertTrue(shouldKeepPlaybackScreenOn(playing.copy(phase = PlaybackPhase.BUFFERING), true))
        assertFalse(shouldKeepPlaybackScreenOn(playing.copy(paused = true), true))
        assertFalse(shouldKeepPlaybackScreenOn(playing.copy(phase = PlaybackPhase.ENDED), true))
        assertFalse(shouldKeepPlaybackScreenOn(playing, false))
    }

    @Test fun proxiesAuthorizedCleartextForBothEnginesAndHttpsForLibmpv() {
        for (engine in listOf(PlayerEngineKind.MEDIA3, PlayerEngineKind.LIBMPV)) {
            assertTrue(shouldProxyCatalogMedia(engine, https = false, allowHttp = true))
            assertFalse(shouldProxyCatalogMedia(engine, https = false, allowHttp = false))
        }
        assertTrue(shouldProxyCatalogMedia(PlayerEngineKind.LIBMPV, https = true, allowHttp = false))
        assertFalse(shouldProxyCatalogMedia(PlayerEngineKind.MEDIA3, https = true, allowHttp = false))
        assertTrue(shouldProxyCatalogMedia(PlayerEngineKind.MEDIA3, https = true, allowHttp = false, hasCleartextSubtitle = true))
    }
}
