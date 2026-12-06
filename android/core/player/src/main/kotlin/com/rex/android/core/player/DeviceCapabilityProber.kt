@file:androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)

package com.rex.android.core.player

import android.content.Context
import android.hardware.display.DisplayManager
import android.media.AudioFormat
import android.media.AudioTrack
import android.media.MediaCodecList
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.Display
import android.view.Surface
import androidx.media3.common.AudioAttributes
import androidx.media3.exoplayer.audio.AudioCapabilities
import androidx.media3.exoplayer.audio.AudioCapabilitiesReceiver
import java.io.Closeable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

class DeviceCapabilityProber(context: Context) : Closeable {
    private val displays = context.getSystemService(DisplayManager::class.java)
    private val updates = MutableStateFlow(EngineCapabilities())
    val capabilities = updates.asStateFlow()
    private val codecs = runCatching {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filterNot { it.isEncoder }
    }.getOrDefault(emptyList())
    private val receiver = AudioCapabilitiesReceiver(context, ::audioChanged, AudioAttributes.DEFAULT, null)
    private var audio = AudioCapabilities.DEFAULT_AUDIO_CAPABILITIES
    private val listener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) = refresh()
        override fun onDisplayRemoved(displayId: Int) = refresh()
        override fun onDisplayChanged(displayId: Int) = refresh()
    }

    init {
        audio = receiver.register()
        displays.registerDisplayListener(listener, Handler(Looper.getMainLooper()))
        refresh()
    }

    private fun audioChanged(value: AudioCapabilities) {
        audio = value
        refresh()
    }

    fun applyFrameRate(surface: Surface?, fps: Float, mode: AutoFrameRate) {
        if (Build.VERSION.SDK_INT < 30 || surface?.isValid != true) return
        runCatching {
            val rate = if (mode == AutoFrameRate.OFF || !fps.isFinite()) 0f else fps.coerceIn(0f, 240f)
            if (Build.VERSION.SDK_INT >= 31) {
                surface.setFrameRate(rate, Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE,
                    if (mode == AutoFrameRate.ALWAYS) Surface.CHANGE_FRAME_RATE_ALWAYS
                    else Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)
            } else {
                surface.setFrameRate(rate, Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE)
            }
        }
    }

    private fun refresh() {
        val display = displays.getDisplay(Display.DEFAULT_DISPLAY)
        val hdr = display?.hdrCapabilities?.supportedHdrTypes.orEmpty()
        fun decoder(mime: String) = codecs.any { codec -> codec.supportedTypes.any { it.equals(mime, true) } }
        val hasDv = Display.HdrCapabilities.HDR_TYPE_DOLBY_VISION in hdr && decoder("video/dolby-vision")
        val formats = buildSet {
            if (hasDv) add("DV")
            if (decoder("video/hevc") || decoder("video/av01") || decoder("video/x-vnd.on2.vp9")) {
                if (Display.HdrCapabilities.HDR_TYPE_HDR10 in hdr) add("HDR10")
                if (Display.HdrCapabilities.HDR_TYPE_HDR10_PLUS in hdr) add("HDR10+")
                if (Display.HdrCapabilities.HDR_TYPE_HLG in hdr) add("HLG")
            }
        }
        val encodings = listOf(AudioFormat.ENCODING_AC3, AudioFormat.ENCODING_E_AC3,
            AudioFormat.ENCODING_E_AC3_JOC, AudioFormat.ENCODING_DTS, AudioFormat.ENCODING_DTS_HD,
            AudioFormat.ENCODING_DOLBY_TRUEHD, AudioFormat.ENCODING_IEC61937).filter { encoding ->
            audio.supportsEncoding(encoding) || Build.VERSION.SDK_INT >= 29 && runCatching {
                AudioTrack.isDirectPlaybackSupported(
                    AudioFormat.Builder().setEncoding(encoding).setSampleRate(48000)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build(),
                    android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).build(),
                )
            }.getOrDefault(false)
        }.toSet()
        updates.value = EngineCapabilities(hdrFormats = formats, supportsDolbyVisionDirect = hasDv,
            supportsAudioPassthrough = encodings.isNotEmpty(), passthroughEncodings = encodings,
            supportsAutoFrameRate = supportsDisplayFrameRate(Build.VERSION.SDK_INT,
                display?.supportedModes.orEmpty().map { it.refreshRate }))
    }

    override fun close() {
        displays.unregisterDisplayListener(listener)
        receiver.unregister()
    }
}

private fun IntArray?.orEmpty(): IntArray = this ?: intArrayOf()


internal fun supportsDisplayFrameRate(sdk: Int, refreshRates: List<Float>): Boolean {
    if (sdk < 30) return false
    val valid = refreshRates.filter { it.isFinite() && it > 0 }
    val lowest = valid.minOrNull() ?: return false
    return valid.any { it - lowest > .01f }
}
