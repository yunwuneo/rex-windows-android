package com.rex.android.core.player

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper

internal class MpvAudioFocus(private val context: Context, private val pause: () -> Unit) {
    private val audio = context.getSystemService(AudioManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
        .setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener({ change ->
            if (shouldPauseMpvAudio(change, null)) pauseIfActive()
        }, handler)
        .build()
    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (shouldPauseMpvAudio(null, intent.action)) pauseIfActive()
        }
    }
    private var active = false

    @Synchronized
    fun acquire(): Boolean {
        if (active) return true
        if (audio.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false
        try {
            val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= 33) {
                context.registerReceiver(receiver, filter, null, handler, Context.RECEIVER_NOT_EXPORTED)
            } else {
                context.registerReceiver(receiver, filter, null, handler)
            }
            active = true
            return true
        } catch (_: RuntimeException) {
            audio.abandonAudioFocusRequest(request)
            return false
        }
    }

    @Synchronized
    fun release() {
        if (!active) return
        active = false
        try {
            context.unregisterReceiver(receiver)
        } finally {
            audio.abandonAudioFocusRequest(request)
        }
    }

    @Synchronized
    private fun pauseIfActive() {
        if (active) pause()
    }
}

internal fun shouldPauseMpvAudio(focusChange: Int?, action: String?): Boolean =
    focusChange == AudioManager.AUDIOFOCUS_LOSS ||
        focusChange == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT ||
        focusChange == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK ||
        action == AudioManager.ACTION_AUDIO_BECOMING_NOISY
